use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use engine_core::{CellCoord, CellError, CellValue, DateSystem};
use xlsx_io::{write_package, PackageKind, SheetModel, WorkbookPackage};

const CLI_BIN: &str = env!("CARGO_BIN_EXE_cleargrid-cli");
static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "cleargrid_cli_ci_{prefix}_{}_{id}",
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

fn run_cli(args: &[&str]) -> Output {
    Command::new(CLI_BIN)
        .args(args)
        .output()
        .expect("run cleargrid-cli")
}

fn write_xlsx(path: &Path, pkg: &WorkbookPackage) {
    let bytes = write_package(pkg).expect("write xlsx");
    fs::write(path, bytes).expect("save xlsx");
}

fn make_base_pkg() -> WorkbookPackage {
    let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
    let mut sh = SheetModel::new("Sheet1");
    sh.set_cell(CellCoord::new(1, 1).unwrap(), CellValue::number(10.0), None);
    sh.set_cell(CellCoord::new(2, 1).unwrap(), CellValue::number(20.0), None);
    sh.set_cell(
        CellCoord::new(3, 1).unwrap(),
        CellValue::number(30.0),
        Some("SUM(A1:A2)".to_owned()),
    );
    pkg.sheets.push(sh);
    pkg
}

#[test]
fn diff_identical_xlsx_exits_zero_and_reports_no_changes() {
    let dir = TempDir::new("identical");
    let f = dir.path("model.xlsx");
    write_xlsx(&f, &make_base_pkg());

    let out = run_cli(&[
        "diff",
        f.to_str().unwrap(),
        f.to_str().unwrap(),
        "--format",
        "markdown",
        "--fail-on-new-risk",
    ]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("## ClearGrid Diff Report"));
    assert!(stdout.contains("Sheets changed:** 0"));
    assert!(stdout.contains("Cells changed:** 0"));
    assert!(stdout.contains("No cell changes detected."));
    assert!(stdout.contains("No new Risk X-Ray findings."));
    assert!(!stdout.contains('\u{2014}'));
}

#[test]
fn diff_markdown_reports_formula_value_changes_and_determinism() {
    let dir = TempDir::new("md_diff");
    let before = dir.path("before.xlsx");
    let after = dir.path("after.xlsx");

    write_xlsx(&before, &make_base_pkg());

    let mut after_pkg = make_base_pkg();
    let sh = &mut after_pkg.sheets[0];
    sh.set_cell(CellCoord::new(2, 1).unwrap(), CellValue::number(50.0), None);
    sh.set_cell(
        CellCoord::new(3, 1).unwrap(),
        CellValue::number(60.0),
        Some("SUM(A1:A2)*1".to_owned()),
    );
    sh.set_cell(
        CellCoord::new(4, 1).unwrap(),
        CellValue::Error(CellError::Div0),
        Some("A1/0".to_owned()),
    );
    write_xlsx(&after, &after_pkg);

    let out1 = run_cli(&[
        "diff",
        before.to_str().unwrap(),
        after.to_str().unwrap(),
        "--format",
        "markdown",
    ]);
    let out2 = run_cli(&[
        "diff",
        before.to_str().unwrap(),
        after.to_str().unwrap(),
        "--format",
        "markdown",
    ]);
    assert_eq!(out1.status.code(), Some(0));
    assert_eq!(out1.stdout, out2.stdout, "markdown output must be deterministic");

    let md = String::from_utf8_lossy(&out1.stdout);
    assert!(md.contains("Sheets changed:** 1"));
    assert!(md.contains("Cells changed:** 3"));
    assert!(md.contains("Formulas changed:** 2"));
    assert!(md.contains("New errors:** 1"));
    assert!(md.contains("| `Sheet1!A2` | value | `20` | `50` |"));
    assert!(md.contains("| `Sheet1!A3` | formula+value | `=SUM(A1:A2)` (`30`) | `=SUM(A1:A2)*1` (`60`) |"));
    assert!(md.contains("`Sheet1!A4`"));
    assert!(md.contains("#DIV/0!"));
    assert!(md.contains("### Risk X-Ray (New Findings)"));
    assert!(!md.contains('\u{2014}'));

    let json1 = run_cli(&[
        "diff",
        before.to_str().unwrap(),
        after.to_str().unwrap(),
        "--format",
        "json",
    ]);
    let json2 = run_cli(&[
        "diff",
        before.to_str().unwrap(),
        after.to_str().unwrap(),
        "--format",
        "json",
    ]);
    assert_eq!(json1.status.code(), Some(0));
    assert_eq!(json1.stdout, json2.stdout, "json output must be deterministic");
}

#[test]
fn new_risk_fails_and_baseline_ack_allows_exit_zero() {
    let dir = TempDir::new("baseline");
    let clean = dir.path("clean.cgrid");
    let risky = dir.path("risky.cgrid");
    let risky2 = dir.path("risky2.cgrid");
    let baseline = dir.path("baseline.json");

    fs::write(
        &clean,
        "# ClearGrid .cgrid v1\nkind=xlsx\ndate_system=1900\n[sheet:Sheet1]\nA1 n 10\nA2 n 20\nA3 f SUM(A1:A2)\n",
    )
    .unwrap();
    fs::write(
        &risky,
        "# ClearGrid .cgrid v1\nkind=xlsx\ndate_system=1900\n[sheet:Sheet1]\nA1 n 10\nA2 n 0\nA3 f A1/A2\n",
    )
    .unwrap();
    fs::write(
        &risky2,
        "# ClearGrid .cgrid v1\nkind=xlsx\ndate_system=1900\n[sheet:Sheet1]\nA1 n 10\nA2 n 0\nA3 f A1/A2\nB1 f NOW()\n",
    )
    .unwrap();

    // 1. Without baseline, new evaluated #DIV/0! fails with exit code 2.
    let fail_out = run_cli(&[
        "diff",
        clean.to_str().unwrap(),
        risky.to_str().unwrap(),
        "--format",
        "markdown",
        "--fail-on-new-risk",
    ]);
    assert_eq!(fail_out.status.code(), Some(2));
    let fail_md = String::from_utf8_lossy(&fail_out.stdout);
    assert!(fail_md.contains("`formula_error`"));
    assert!(fail_md.contains("#DIV/0!"));

    // 2. Write baseline from `risky.cgrid` and confirm determinism.
    let wb1 = run_cli(&[
        "xray",
        risky.to_str().unwrap(),
        "--write-baseline",
        baseline.to_str().unwrap(),
    ]);
    assert_eq!(wb1.status.code(), Some(0));
    let b_json1 = fs::read_to_string(&baseline).unwrap();
    let wb2 = run_cli(&[
        "xray",
        risky.to_str().unwrap(),
        "--write-baseline",
        baseline.to_str().unwrap(),
    ]);
    assert_eq!(wb2.status.code(), Some(0));
    let b_json2 = fs::read_to_string(&baseline).unwrap();
    assert_eq!(b_json1, b_json2, "baseline JSON must be deterministic");
    assert!(b_json1.contains("\"location\":\"A3\""));
    assert!(b_json1.contains("\"kind\":\"formula_error\""));

    // 3. With baseline, the acknowledged risk passes with exit 0.
    let ack_out = run_cli(&[
        "diff",
        clean.to_str().unwrap(),
        risky.to_str().unwrap(),
        "--format",
        "markdown",
        "--baseline",
        baseline.to_str().unwrap(),
        "--fail-on-new-risk",
    ]);
    assert_eq!(ack_out.status.code(), Some(0));
    let ack_md = String::from_utf8_lossy(&ack_out.stdout);
    assert!(ack_md.contains("No new Risk X-Ray findings."));
    assert!(ack_md.contains("Acknowledged baseline findings suppressed: 1"));

    // 4. With --fail-on-error and baseline, acked error still passes exit 0.
    let ack_err_out = run_cli(&[
        "xray",
        risky.to_str().unwrap(),
        "--baseline",
        baseline.to_str().unwrap(),
        "--fail-on-error",
    ]);
    assert_eq!(ack_err_out.status.code(), Some(0));

    // 5. Adding a brand-new risk on top of the baseline fails again with exit 2.
    let reg_out = run_cli(&[
        "diff",
        clean.to_str().unwrap(),
        risky2.to_str().unwrap(),
        "--format",
        "markdown",
        "--baseline",
        baseline.to_str().unwrap(),
        "--fail-on-new-risk",
    ]);
    assert_eq!(reg_out.status.code(), Some(2));
    let reg_md = String::from_utf8_lossy(&reg_out.stdout);
    assert!(reg_md.contains("`volatile`"));
    assert!(reg_md.contains("`Sheet1!B1`"));
    assert!(!reg_md.contains("`formula_error`"));
    assert!(reg_md.contains("Acknowledged baseline findings suppressed: 1"));

    // 6. Unacked error with --fail-on-error exits 3.
    let err_out = run_cli(&["xray", risky.to_str().unwrap(), "--fail-on-error"]);
    assert_eq!(err_out.status.code(), Some(3));
}

#[test]
fn stdin_json_oracle_mode_remains_compatible() {
    let mut child = Command::new(CLI_BIN)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn cleargrid-cli");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(br#"{"op":"eval_fn","formula":"=SUM(1,2,3)"}"#)
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        r#"{"type":"number","value":6.0}"#
    );
}

#[test]
fn sql_subcommand_runs_join_formats_and_rejects_parquet() {
    let dir = TempDir::new("sql_cli");
    let cgrid = dir.path("book.cgrid");
    let content = "\
# ClearGrid .cgrid v1
kind=xlsx
date_system=1900
[sheet:Sales]
A1 s region
B1 s qty
A2 s North
B2 n 10
A3 s South
B3 n 4
A4 s West
B4 n 7
A5 s North
B5 n 5
[sheet:Regions]
A1 s region
B1 s manager
A2 s North
B2 s Alice
A3 s South
B3 s Bob
";
    fs::write(&cgrid, content).expect("write cgrid");

    let query = "SELECT s.region, r.manager, SUM(s.qty) AS total FROM Sales AS s LEFT JOIN Regions AS r ON s.region = r.region GROUP BY s.region, r.manager ORDER BY total DESC LIMIT 3";

    let tsv = run_cli(&["sql", cgrid.to_str().unwrap(), query, "--format", "tsv"]);
    assert_eq!(tsv.status.code(), Some(0));
    let tsv_out = String::from_utf8_lossy(&tsv.stdout);
    assert!(tsv_out.starts_with("region\tmanager\ttotal\nNorth\tAlice\t15\nWest\t\t7\nSouth\tBob\t4"));

    let json = run_cli(&["sql", cgrid.to_str().unwrap(), query, "--format", "json"]);
    assert_eq!(json.status.code(), Some(0));
    let json_out = String::from_utf8_lossy(&json.stdout);
    assert!(json_out.contains("\"columns\":[\"region\",\"manager\",\"total\"]"));
    assert!(json_out.contains("[\"West\",null,7]"));

    let md = run_cli(&["sql", cgrid.to_str().unwrap(), query, "--format", "markdown"]);
    assert_eq!(md.status.code(), Some(0));
    let md_out = String::from_utf8_lossy(&md.stdout);
    assert!(md_out.contains("| North | Alice | 15 |"));
    assert!(md_out.contains("| West |  | 7 |"));

    let pq = dir.path("sample.parquet");
    fs::write(&pq, b"PAR1\x00\xff").expect("write parquet");
    let pq_out = run_cli(&["sql", pq.to_str().unwrap(), "SELECT * FROM data"]);
    assert_eq!(pq_out.status.code(), Some(1));
    let pq_err = String::from_utf8_lossy(&pq_out.stderr);
    #[cfg(not(feature = "parquet"))]
    assert!(pq_err.contains("Parquet"), "unexpected stderr: {pq_err}");
    #[cfg(feature = "parquet")]
    assert!(
        pq_err.to_ascii_lowercase().contains("parquet"),
        "unexpected stderr: {pq_err}"
    );
}

#[cfg(feature = "parquet")]
#[test]
fn sql_subcommand_reads_real_snappy_parquet_and_joins_csv() {
    let dir = TempDir::new("sql_parquet_cli");
    let regions_csv = dir.path("regions.csv");
    fs::write(&regions_csv, "region,manager\nNorth,Alice\nSouth,Bob\n").expect("write csv");

    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("sales_snappy.parquet");
    let pq_copy = dir.path("data.parquet");
    fs::copy(&fixture, &pq_copy).expect("copy snappy parquet fixture");

    // GROUP BY + ORDER BY markdown
    let md = run_cli(&[
        "sql",
        pq_copy.to_str().unwrap(),
        "SELECT region, SUM(qty) AS total_qty FROM data GROUP BY region ORDER BY total_qty DESC",
        "--format",
        "markdown",
    ]);
    assert_eq!(md.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&md.stderr));
    let md_out = String::from_utf8_lossy(&md.stdout);
    assert!(md_out.contains("| North | 16 |"), "stdout: {md_out}");
    assert!(md_out.contains("| South | 4 |"), "stdout: {md_out}");

    // JOIN parquet with CSV in temp dir
    let join_out = run_cli(&[
        "sql",
        pq_copy.to_str().unwrap(),
        "SELECT d.region, r.manager, d.category, d.qty FROM data AS d INNER JOIN 'regions.csv' AS r ON d.region = r.region WHERE d.active = TRUE ORDER BY d.qty DESC",
        "--format",
        "tsv",
    ]);
    assert_eq!(join_out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&join_out.stderr));
    let tsv = String::from_utf8_lossy(&join_out.stdout);
    assert!(tsv.contains("North\tAlice\talpha\t10"), "stdout: {tsv}");
    assert!(tsv.contains("North\tAlice\talpha\t6"), "stdout: {tsv}");
}
