use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use engine_core::{CellCoord, CellValue, DateSystem};
use xlsx_io::{write_package, PackageKind, SheetModel, WorkbookPackage};

const CLI_BIN: &str = env!("CARGO_BIN_EXE_cleargrid-cli");
static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "cleargrid_cli_mcp_{prefix}_{}_{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn make_sample_xlsx(path: &PathBuf) {
    let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
    let mut sh = SheetModel::new("Sheet1");
    sh.set_cell(CellCoord::new(1, 1).unwrap(), CellValue::Text("Item".to_owned()), None);
    sh.set_cell(CellCoord::new(1, 2).unwrap(), CellValue::Text("Units".to_owned()), None);
    sh.set_cell(CellCoord::new(1, 3).unwrap(), CellValue::Text("Price".to_owned()), None);
    sh.set_cell(CellCoord::new(1, 4).unwrap(), CellValue::Text("Margin".to_owned()), None);

    sh.set_cell(CellCoord::new(2, 1).unwrap(), CellValue::Text("Widget".to_owned()), None);
    sh.set_cell(CellCoord::new(2, 2).unwrap(), CellValue::number(10.0), None);
    sh.set_cell(CellCoord::new(2, 3).unwrap(), CellValue::number(50.0), None);
    sh.set_cell(
        CellCoord::new(2, 4).unwrap(),
        CellValue::number(5.0),
        Some("C2/B2".to_owned()),
    );
    pkg.sheets.push(sh);
    let bytes = write_package(&pkg).expect("write xlsx");
    fs::write(path, bytes).expect("save xlsx");
}

#[test]
fn mcp_stdio_handshake_tools_malformed_recovery_and_readonly_guard() {
    let dir = TempDir::new("stdio");
    let xlsx = dir.path("model.xlsx");
    make_sample_xlsx(&xlsx);

    let mut child = Command::new(CLI_BIN)
        .args(["mcp", xlsx.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn cleargrid-cli mcp");

    let mut stdin = child.stdin.take().expect("stdin");
    let stdout = child.stdout.take().expect("stdout");
    let mut reader = BufReader::new(stdout);

    let mut send = |line: &str| {
        stdin.write_all(line.as_bytes()).expect("write stdin");
        stdin.flush().expect("flush stdin");
    };
    let mut recv = || -> String {
        let mut buf = String::new();
        let n = reader.read_line(&mut buf).expect("read stdout");
        assert!(n > 0, "expected JSON-RPC response line, got EOF");
        buf.trim_end_matches(&['\r', '\n'][..]).to_owned()
    };

    // 1. initialize with UTF-8 BOM and Windows CRLF
    send("\u{feff}{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2024-11-05\"}}\r\n");
    let init = recv();
    assert!(init.contains("\"id\":1"), "init={init}");
    assert!(init.contains("\"protocolVersion\":\"2024-11-05\""), "init={init}");
    assert!(init.contains("\"capabilities\":{\"tools\":{}}"), "init={init}");
    assert!(init.contains("\"serverInfo\""), "init={init}");

    // 2. notifications/initialized -> MUST emit NO response!
    send("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\r\n");

    // 3. ping -> immediate next response proves no response leaked for notification
    send("{\"jsonrpc\":\"2.0\",\"id\":\"ping-1\",\"method\":\"ping\"}\r\n");
    let ping = recv();
    assert!(ping.contains("\"id\":\"ping-1\"") && ping.contains("\"result\":{}"), "ping={ping}");

    // 4. tools/list
    send("{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n");
    let list = recv();
    assert!(
        list.contains("get_outline")
            && list.contains("read_range_compact")
            && list.contains("patch_cells")
            && list.contains("open_workbook"),
        "list={list}"
    );

    // 5. tools/call -> get_outline
    send("{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"get_outline\",\"arguments\":{}}}\n");
    let outline = recv();
    assert!(outline.contains("\"id\":3") && outline.contains("\"isError\":false"), "outline={outline}");
    assert!(outline.contains("A1:D2"), "outline={outline}");

    // 6. tools/call -> patch_cells (dry_run: true) previews #DIV/0! risk without mutating
    send("{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"tools/call\",\"params\":{\"name\":\"patch_cells\",\"arguments\":{\"dry_run\":true,\"edits\":[{\"ref\":\"B2\",\"value\":\"0\"}]}}}\n");
    let patch_dry = recv();
    assert!(patch_dry.contains("\"id\":4") && patch_dry.contains("\"isError\":false"), "patch_dry={patch_dry}");
    assert!(patch_dry.contains("#DIV/0!") && patch_dry.contains("applied\\\":false"), "patch_dry={patch_dry}");

    // 7. tools/call -> patch_cells (dry_run: false) blocked in default read_only mode
    send("{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"tools/call\",\"params\":{\"name\":\"patch_cells\",\"arguments\":{\"dry_run\":false,\"edits\":[{\"ref\":\"B2\",\"value\":\"0\"}]}}}\n");
    let denied = recv();
    assert!(denied.contains("\"isError\":true") && denied.contains("READ_ONLY_MODE"), "denied={denied}");

    // 8. malformed JSON -> -32700 parse error, loop MUST stay alive
    send("{broken json!!!\r\n");
    let parse_err = recv();
    assert!(parse_err.contains("-32700"), "parse_err={parse_err}");

    // 9. follow-up request still works cleanly after malformed JSON
    send("{\"jsonrpc\":\"2.0\",\"id\":6,\"method\":\"tools/call\",\"params\":{\"name\":\"read_range_compact\",\"arguments\":{\"range\":\"A1:D2\",\"compress_r1c1\":true}}}\n");
    let range = recv();
    assert!(range.contains("\"id\":6") && range.contains("\"isError\":false") && range.contains("Widget"), "range={range}");

    // Close stdin and ensure clean exit.
    drop(stdin);
    let status = child.wait().expect("wait child");
    assert!(status.success(), "expected exit 0, got {status:?}");
}

#[test]
fn mcp_help_and_empty_start_with_open_workbook() {
    let help = Command::new(CLI_BIN)
        .args(["mcp", "--help"])
        .output()
        .expect("mcp --help");
    assert!(help.status.success());
    let help_out = String::from_utf8_lossy(&help.stdout);
    assert!(help_out.contains("mcpServers") && help_out.contains("OpenCode"));

    let dir = TempDir::new("open_later");
    let xlsx = dir.path("late.xlsx");
    make_sample_xlsx(&xlsx);

    let mut child = Command::new(CLI_BIN)
        .args(["mcp", "--read-write", "--allow-root", dir.0.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn empty mcp --read-write");

    let mut stdin = child.stdin.take().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());

    let path_escaped = xlsx.to_str().unwrap().replace('\\', "\\\\");
    let open_req = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{{\"name\":\"open_workbook\",\"arguments\":{{\"path\":\"{path_escaped}\"}}}}}}\n"
    );
    stdin.write_all(open_req.as_bytes()).unwrap();
    stdin.flush().unwrap();
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert!(line.contains("\"isError\":false") && line.contains("A1:D2"), "open={line}");

    // With --read-write, dry_run: false succeeds.
    let write_req = "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"patch_cells\",\"arguments\":{\"dry_run\":false,\"edits\":[{\"ref\":\"B2\",\"value\":\"20\"}]}}}\n";
    stdin.write_all(write_req.as_bytes()).unwrap();
    stdin.flush().unwrap();
    line.clear();
    reader.read_line(&mut line).unwrap();
    assert!(line.contains("\"isError\":false") && line.contains("applied\\\":true"), "write={line}");

    // H-4: Reject UNC path, parent traversal, and paths outside --allow-root.
    let outside = TempDir::new("outside_mcp");
    let outside_xlsx = outside.path("secret.xlsx");
    make_sample_xlsx(&outside_xlsx);
    let outside_esc = outside_xlsx.to_str().unwrap().replace('\\', "\\\\");
    for (req_id, bad_path) in [
        (3, r"\\\\evil-host\\share\\x.xlsx".to_owned()),
        (4, "../secret.xlsx".to_owned()),
        (5, outside_esc),
    ] {
        let bad_req = format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{req_id},\"method\":\"tools/call\",\"params\":{{\"name\":\"open_workbook\",\"arguments\":{{\"path\":\"{bad_path}\"}}}}}}\n"
        );
        stdin.write_all(bad_req.as_bytes()).unwrap();
        stdin.flush().unwrap();
        line.clear();
        reader.read_line(&mut line).unwrap();
        assert!(line.contains("\"isError\":true") && line.contains("PATH_DENIED"), "req={req_id} resp={line}");
    }

    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
fn mcp_read_write_custom_sheet_s_defaults_rejects_missing_and_persists_to_disk() {
    let dir = TempDir::new("sheet_s");
    let xlsx = dir.path("custom_s.xlsx");

    let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
    let mut sh = SheetModel::new("S");
    sh.set_cell(CellCoord::new(1, 1).unwrap(), CellValue::number(10.0), None);
    sh.set_cell(
        CellCoord::new(1, 2).unwrap(),
        CellValue::number(20.0),
        Some("A1*2".to_owned()),
    );
    pkg.sheets.push(sh);
    fs::write(&xlsx, write_package(&pkg).unwrap()).unwrap();

    let mut child = Command::new(CLI_BIN)
        .args(["mcp", xlsx.to_str().unwrap(), "--read-write"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn cleargrid-cli mcp --read-write");

    let mut stdin = child.stdin.take().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut send_recv = |req: &str| -> String {
        stdin.write_all(req.as_bytes()).unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
        let mut buf = String::new();
        reader.read_line(&mut buf).unwrap();
        buf
    };

    // Read without `sheet` reads from sheet `S`.
    let read_res = send_recv(
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"read_range_compact","arguments":{"range":"A1:B1"}}}"#,
    );
    assert!(
        read_res.contains("\"isError\":false") && read_res.contains("S!A1:B1") && read_res.contains("10"),
        "read_res={read_res}"
    );

    // Nonexistent sheet must return an error, NOT applied:true.
    let bad_patch = send_recv(
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"patch_cells","arguments":{"sheet":"DoesNotExist","dry_run":false,"edits":[{"ref":"A1","value":"99"}]}}}"#,
    );
    assert!(
        bad_patch.contains("\"isError\":true") && bad_patch.contains("SHEET_NOT_FOUND"),
        "bad_patch={bad_patch}"
    );

    // Patch without `sheet` in --read-write mode updates `S` and persists atomically to disk.
    let ok_patch = send_recv(
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"patch_cells","arguments":{"dry_run":false,"edits":[{"ref":"A1","value":"42"}]}}}"#,
    );
    assert!(
        ok_patch.contains("\"isError\":false") && ok_patch.contains("applied\\\":true"),
        "ok_patch={ok_patch}"
    );

    drop(stdin);
    assert!(child.wait().unwrap().success());

    // Reload from disk and verify persisted value and recalculated formula.
    let saved_bytes = fs::read(&xlsx).expect("read saved xlsx");
    let reloaded = xlsx_io::read_package(&saved_bytes, &xlsx_io::ZipLimits::default())
        .expect("parse saved xlsx");
    assert_eq!(reloaded.sheets.len(), 1);
    assert_eq!(reloaded.sheets[0].name, "S");
    let a1 = reloaded.sheets[0].cells.get(&CellCoord::new(1, 1).unwrap()).unwrap();
    let b1 = reloaded.sheets[0].cells.get(&CellCoord::new(1, 2).unwrap()).unwrap();
    assert_eq!(a1.value, CellValue::Number(42.0));
    assert_eq!(b1.value, CellValue::Number(84.0));
}

#[test]
fn mcp_rejects_invalid_formula_and_skips_rewrite_on_empty_or_noop_edits() {
    let dir = TempDir::new("audit_3_12");
    let xlsx = dir.path("guard.xlsx");
    make_sample_xlsx(&xlsx);
    let orig_bytes = fs::read(&xlsx).unwrap();
    let sentinel_bytes = b"SENTINEL_UNMODIFIED_MARKER".to_vec();

    let mut child = Command::new(CLI_BIN)
        .args(["mcp", xlsx.to_str().unwrap(), "--read-write"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn cleargrid-cli mcp --read-write");

    // Overwrite on-disk bytes after load to detect any spurious rewrite on empty/no-op/error patch.
    std::thread::sleep(std::time::Duration::from_millis(200));
    // Wait until server announces ready on stderr before replacing sentinel.
    let mut stderr_reader = BufReader::new(child.stderr.take().unwrap());
    let mut ready_line = String::new();
    stderr_reader.read_line(&mut ready_line).unwrap();
    fs::write(&xlsx, &sentinel_bytes).unwrap();

    let mut stdin = child.stdin.take().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut send_recv = |req: &str| -> String {
        stdin.write_all(req.as_bytes()).unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
        let mut buf = String::new();
        reader.read_line(&mut buf).unwrap();
        buf
    };

    // Regression #3: invalid formula syntax rejected without saving or applied:true.
    let bad_f = send_recv(
        r#"{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"patch_cells","arguments":{"dry_run":false,"edits":[{"ref":"B2","value":"=SUM("}]}}}"#,
    );
    assert!(
        bad_f.contains("\"isError\":true") && !bad_f.contains("applied\\\":true"),
        "bad_f={bad_f}"
    );
    assert_eq!(fs::read(&xlsx).unwrap(), sentinel_bytes, "must not rewrite file on invalid formula");

    // Regression #12: empty edits list must not rewrite the file.
    let empty = send_recv(
        r#"{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"patch_cells","arguments":{"dry_run":false,"edits":[]}}}"#,
    );
    assert!(empty.contains("\"isError\":false"), "empty={empty}");
    assert_eq!(fs::read(&xlsx).unwrap(), sentinel_bytes, "must not rewrite file on empty edits");

    // Regression #12: no-op edit (same value) must not rewrite the file.
    let noop = send_recv(
        r#"{"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"patch_cells","arguments":{"dry_run":false,"edits":[{"ref":"B2","value":"10"}]}}}"#,
    );
    assert!(noop.contains("\"isError\":false"), "noop={noop}");
    assert_eq!(fs::read(&xlsx).unwrap(), sentinel_bytes, "must not rewrite file on no-op edits");

    // Restore valid bytes and exit cleanly.
    fs::write(&xlsx, &orig_bytes).unwrap();
    drop(stdin);
    assert!(child.wait().unwrap().success());
}
