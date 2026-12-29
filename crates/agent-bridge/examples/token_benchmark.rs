//! Reproducible token-savings benchmark for `agent-bridge` low-token MCP tools.
//!
//! Run:
//!   cargo run -p agent-bridge --example token_benchmark --release --offline

use agent_bridge::{BridgeSession, NamedRangeMeta, PermissionMode, TableMeta};

struct Metrics {
    label: &'static str,
    bytes: usize,
    chars: usize,
    words: usize,
    est_tokens_div4: usize,
}

impl Metrics {
    fn measure(label: &'static str, payload: &str) -> Self {
        let bytes = payload.len();
        let chars = payload.chars().count();
        let words = payload
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|w| !w.is_empty())
            .count();
        let est_tokens_div4 = bytes.div_ceil(4);
        Self {
            label,
            bytes,
            chars,
            words,
            est_tokens_div4,
        }
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

fn build_pnl_200_rows() -> BridgeSession {
    let mut s = BridgeSession::new();
    s.set_mode(PermissionMode::ReadWrite);

    // Assumptions sheet.
    s.set_cell("Assumptions!A1", "Parameter").unwrap();
    s.set_cell("Assumptions!B1", "Value").unwrap();
    s.set_cell("Assumptions!A2", "CogsRatio").unwrap();
    s.set_cell("Assumptions!B2", "0.58").unwrap();
    s.set_cell("Assumptions!A3", "TaxRate").unwrap();
    s.set_cell("Assumptions!B3", "0.21").unwrap();

    // P&L sheet: header + 200 line items + totals row (202 rows x 9 cols).
    let headers = [
        "Item",
        "Dept",
        "Units",
        "Price",
        "Revenue",
        "COGS",
        "OpEx",
        "NetProfit",
        "Margin",
    ];
    let depts = ["Sales", "Cloud", "Support", "Enterprise"];
    for (idx, h) in headers.iter().enumerate() {
        let col = (b'A' + idx as u8) as char;
        s.set_cell(&format!("{col}1"), h).unwrap();
    }

    for i in 1..=200 {
        let r = i + 1;
        let units = 50 + (i * 17) % 400;
        let price = 120 + (i * 23) % 300;
        let opex = 1500 + (i * 97) % 4500;
        s.set_cell(&format!("A{r}"), &format!("Line-{i:03}")).unwrap();
        s.set_cell(&format!("B{r}"), depts[i % depts.len()]).unwrap();
        s.set_cell(&format!("C{r}"), &units.to_string()).unwrap();
        s.set_cell(&format!("D{r}"), &price.to_string()).unwrap();
        s.set_cell(&format!("E{r}"), &format!("=C{r}*D{r}")).unwrap();
        s.set_cell(&format!("F{r}"), &format!("=E{r}*Assumptions!$B$2"))
            .unwrap();
        s.set_cell(&format!("G{r}"), &opex.to_string()).unwrap();
        s.set_cell(&format!("H{r}"), &format!("=E{r}-F{r}-G{r}"))
            .unwrap();
        s.set_cell(&format!("I{r}"), &format!("=H{r}/E{r}")).unwrap();
    }

    // Totals row (row 202).
    s.set_cell("A202", "TOTAL").unwrap();
    s.set_cell("E202", "=SUM(E2:E201)").unwrap();
    s.set_cell("F202", "=SUM(F2:F201)").unwrap();
    s.set_cell("G202", "=SUM(G2:G201)").unwrap();
    s.set_cell("H202", "=SUM(H2:H201)").unwrap();
    s.set_cell("I202", "=H202/E202").unwrap();

    s.register_table(TableMeta {
        name: "PnL200".to_owned(),
        sheet: "Sheet1".to_owned(),
        range: "A1:I202".to_owned(),
        columns: headers.iter().map(|h| (*h).to_owned()).collect(),
        header_row_count: 1,
        totals_row_count: 1,
    })
    .unwrap();
    s.define_name(NamedRangeMeta {
        name: "CogsRatio".to_owned(),
        scope_sheet: None,
        refers_to: "=Assumptions!$B$2".to_owned(),
    })
    .unwrap();
    s.define_name(NamedRangeMeta {
        name: "TaxRate".to_owned(),
        scope_sheet: None,
        refers_to: "=Assumptions!$B$3".to_owned(),
    })
    .unwrap();

    s.set_mode(PermissionMode::ReadOnly);
    s
}

fn naive_sheet_json_dump(s: &BridgeSession, sheet_prefix: Option<&str>) -> String {
    let items: Vec<String> = s
        .list_cells()
        .into_iter()
        .filter(|(k, _)| match sheet_prefix {
            None => true,
            Some(prefix) => {
                if prefix == "Sheet1" {
                    !k.contains('!') || k.starts_with("Sheet1!")
                } else {
                    k.starts_with(&format!("{prefix}!"))
                }
            }
        })
        .map(|(k, v)| {
            format!(
                "{{\"ref\":\"{}\",\"value\":\"{}\"}}",
                json_escape(&k),
                json_escape(&v)
            )
        })
        .collect();
    format!("{{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":[{}]}}", items.join(","))
}

fn main() {
    let mut s = build_pnl_200_rows();

    let naive_payload = naive_sheet_json_dump(&s, None);
    let naive_sheet1_payload = naive_sheet_json_dump(&s, Some("Sheet1"));
    let outline_payload = s.handle_jsonrpc(r#"{"jsonrpc":"2.0","id":2,"method":"get_outline"}"#);
    let tsv_plain_payload = s.handle_jsonrpc(
        r#"{"jsonrpc":"2.0","id":3,"method":"read_range_compact","params":{"range":"A1:I202","compress_r1c1":false}}"#,
    );
    let tsv_r1c1_payload = s.handle_jsonrpc(
        r#"{"jsonrpc":"2.0","id":4,"method":"read_range_compact","params":{"range":"A1:I202","compress_r1c1":true}}"#,
    );
    let outline_plus_r1c1 = format!("{outline_payload}\n{tsv_r1c1_payload}");
    let formula_cols_r1c1 = s.handle_jsonrpc(
        r#"{"jsonrpc":"2.0","id":5,"method":"read_range_compact","params":{"range":"E2:F201","compress_r1c1":true}}"#,
    );
    let patch_dry_payload = s.handle_jsonrpc(
        r#"{"jsonrpc":"2.0","id":6,"method":"patch_cells","params":{"edits":[{"ref":"C2","value":"0"},{"ref":"D3","value":"250"}],"dry_run":true}}"#,
    );

    // Sanity check lossless round-trip on the 200-row P&L!
    let roundtrip = s
        .read_range_compact(Some("Sheet1"), Some("A1:I202"), true)
        .unwrap()
        .decode_to_cells()
        .unwrap();
    assert_eq!(roundtrip.len(), 202 * 9 - 3); // totals row leaves B202, C202, D202 blank

    let naive_m = Metrics::measure("Naive full JSON dump (all sheets)", &naive_payload);
    let naive_sh1_m = Metrics::measure("Naive Sheet1 JSON re-dump", &naive_sheet1_payload);
    let tsv_plain_m = Metrics::measure("read_range_compact (TSV, plain)", &tsv_plain_payload);
    let patch_m = Metrics::measure("patch_cells dry_run (2 edits)", &patch_dry_payload);
    let rows = [
        &naive_m,
        &naive_sh1_m,
        &Metrics::measure("get_outline", &outline_payload),
        &tsv_plain_m,
        &Metrics::measure("read_range_compact (TSV + R1C1)", &tsv_r1c1_payload),
        &Metrics::measure("get_outline + TSV + R1C1", &outline_plus_r1c1),
        &Metrics::measure("read_range_compact E2:F201 (R1C1)", &formula_cols_r1c1),
        &patch_m,
    ];

    println!("=== ClearGrid agent-bridge Low-Token Benchmark (200-row P&L, 2 sheets, {} cells) ===", s.list_cells().len());
    println!();
    println!("| Payload | Bytes | Chars | Words* | Est. Tokens (bytes/4) | vs Naive Full Dump |");
    println!("| --- | ---: | ---: | ---: | ---: | ---: |");
    for m in rows {
        let ratio = if m.bytes == naive_m.bytes {
            "baseline".to_owned()
        } else {
            let pct = (1.0 - (m.bytes as f64 / naive_m.bytes as f64)) * 100.0;
            let mult = naive_m.bytes as f64 / m.bytes as f64;
            format!("-{pct:.1}% ({mult:.1}x)")
        };
        println!(
            "| {} | {} | {} | {} | {} | {} |",
            m.label, m.bytes, m.chars, m.words, m.est_tokens_div4, ratio
        );
    }
    println!();
    println!("*Words = count of contiguous alphanumeric/`_` segments.");
    println!();
    let patch_vs_sh1_pct = (1.0 - (patch_m.bytes as f64 / naive_sh1_m.bytes as f64)) * 100.0;
    let patch_vs_sh1_mult = naive_sh1_m.bytes as f64 / patch_m.bytes as f64;
    let patch_vs_tsv_pct = (1.0 - (patch_m.bytes as f64 / tsv_plain_m.bytes as f64)) * 100.0;
    let patch_vs_tsv_mult = tsv_plain_m.bytes as f64 / patch_m.bytes as f64;
    println!(
        "patch_cells (dry_run, 2 edits): {} bytes vs Sheet1 JSON re-dump {} bytes (-{patch_vs_sh1_pct:.1}%, {patch_vs_sh1_mult:.1}x) and vs Sheet1 TSV re-dump {} bytes (-{patch_vs_tsv_pct:.1}%, {patch_vs_tsv_mult:.1}x).",
        patch_m.bytes, naive_sh1_m.bytes, tsv_plain_m.bytes
    );

    println!();
    println!("--- Sample: get_outline ---");
    println!("{outline_payload}");
    println!();
    println!("--- Sample: read_range_compact (A1:I5, compress_r1c1: true) ---");
    let sample_range = s.handle_jsonrpc(
        r#"{"jsonrpc":"2.0","id":7,"method":"read_range_compact","params":{"range":"A1:I5","compress_r1c1":true}}"#,
    );
    println!("{sample_range}");
    println!();
    println!("--- Sample: patch_cells (dry_run: true) ---");
    println!("{patch_dry_payload}");
}
