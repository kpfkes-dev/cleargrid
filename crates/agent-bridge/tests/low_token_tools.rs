use std::collections::BTreeMap;

use agent_bridge::{
    formula_a1_to_r1c1, formula_r1c1_to_a1, BridgeError, BridgeSession, NamedRangeMeta,
    PatchEdit, PermissionMode, TableMeta,
};
use engine_core::CellCoord;

fn build_sample_pnl() -> BridgeSession {
    let mut s = BridgeSession::new();
    s.set_mode(PermissionMode::ReadWrite);

    // Assumptions sheet with tax rate named range.
    s.set_cell("Assumptions!A1", "Metric").unwrap();
    s.set_cell("Assumptions!B1", "Value").unwrap();
    s.set_cell("Assumptions!A2", "TaxRate").unwrap();
    s.set_cell("Assumptions!B2", "0.21").unwrap();
    s.set_cell("Assumptions!A3", "CogsRatio").unwrap();
    s.set_cell("Assumptions!B3", "0.60").unwrap();

    // Hidden scratch sheet.
    s.set_cell("Scratch!A1", "note").unwrap();
    s.set_sheet_hidden("Scratch", true).unwrap();

    // Main Sheet1 P&L (headers + 5 data rows + totals row).
    let headers = ["Item", "Units", "Price", "Revenue", "COGS", "GrossProfit", "Margin"];
    for (idx, h) in headers.iter().enumerate() {
        let col = (b'A' + idx as u8) as char;
        s.set_cell(&format!("{col}1"), h).unwrap();
    }
    for r in 2..=6 {
        s.set_cell(&format!("A{r}"), &format!("SKU-{r}")).unwrap();
        s.set_cell(&format!("B{r}"), &format!("{}", 10 * r)).unwrap();
        s.set_cell(&format!("C{r}"), "50").unwrap();
        s.set_cell(&format!("D{r}"), &format!("=B{r}*C{r}")).unwrap();
        s.set_cell(&format!("E{r}"), &format!("=D{r}*Assumptions!$B$3")).unwrap();
        s.set_cell(&format!("F{r}"), &format!("=D{r}-E{r}")).unwrap();
        s.set_cell(&format!("G{r}"), &format!("=F{r}/D{r}")).unwrap();
    }
    s.set_cell("A7", "TOTAL").unwrap();
    s.set_cell("D7", "=SUM(D2:D6)").unwrap();
    s.set_cell("E7", "=SUM(E2:E6)").unwrap();
    s.set_cell("F7", "=SUM(F2:F6)").unwrap();
    s.set_cell("G7", "=F7/D7").unwrap();

    s.register_table(TableMeta {
        name: "PnLTable".to_owned(),
        sheet: "Sheet1".to_owned(),
        range: "A1:G7".to_owned(),
        columns: headers.iter().map(|h| (*h).to_owned()).collect(),
        header_row_count: 1,
        totals_row_count: 1,
    })
    .unwrap();
    s.define_name(NamedRangeMeta {
        name: "TaxRate".to_owned(),
        scope_sheet: None,
        refers_to: "=Assumptions!$B$2".to_owned(),
    })
    .unwrap();

    s
}

#[test]
fn get_outline_reports_schema_bounds_tables_names_and_counts_without_cell_dump() {
    let mut s = build_sample_pnl();
    s.set_cell("Sheet1!H2", "#REF!").unwrap();

    let outline = s.get_outline();
    assert_eq!(outline.sheets.len(), 3);
    assert_eq!(outline.tables.len(), 1);
    assert_eq!(outline.tables[0].name, "PnLTable");
    assert_eq!(outline.named_ranges.len(), 1);
    assert_eq!(outline.named_ranges[0].name, "TaxRate");

    let sh1 = outline.sheets.iter().find(|sh| sh.name == "Sheet1").unwrap();
    assert!(!sh1.hidden);
    assert_eq!(sh1.bounds.as_deref(), Some("A1:H7"));
    assert_eq!(sh1.rows, 7);
    assert_eq!(sh1.cols, 8);
    assert_eq!(sh1.formula_count, 24); // 5*4 + 4 totals
    assert_eq!(sh1.error_count, 1);
    assert_eq!(&sh1.header_preview[..3], &["Item", "Units", "Price"]);

    let scratch = outline.sheets.iter().find(|sh| sh.name == "Scratch").unwrap();
    assert!(scratch.hidden);

    let json = outline.to_json();
    assert!(json.contains("\"PnLTable\"") && json.contains("\"TaxRate\""));
    // Must not dump individual row payloads.
    assert!(!json.contains("SKU-2") && !json.contains("SKU-6"));

    // JSON-RPC works in ReadOnly mode.
    s.set_mode(PermissionMode::ReadOnly);
    let rpc = s.handle_jsonrpc(r#"{"jsonrpc":"2.0","id":1,"method":"get_outline"}"#);
    assert!(rpc.contains("\"A1:H7\"") && rpc.contains("\"errors\":1"));
}

#[test]
fn r1c1_conversion_roundtrips_unambiguously() {
    let cases = [
        ("D2", "=B2-C2", "=RC[-2]-RC[-1]"),
        ("E5", "=$B$1*D5", "=R1C2*RC[-1]"),
        ("E5", "=$B5*D$1", "=RC2*R1C[-1]"),
        ("F10", "=SUM(B2:E10)", "=SUM(R[-8]C[-4]:RC[-1])"),
        ("G2", "=IF(D2=0,0,F2/D2)", "=IF(RC[-3]=0,0,RC[-1]/RC[-3])"),
        (
            "E2",
            "=D2*Assumptions!$B$3",
            "=RC[-1]*Assumptions!R3C2",
        ),
        (
            "E2",
            "=SUM('My ''Sheet'''!A1:B2)+LOG10(D2)",
            "=SUM('My ''Sheet'''!R[-1]C[-4]:RC[-3])+LOG10(RC[-1])",
        ),
        (
            "D2",
            r#"=IF(B2>0,"A1:$B$2",#DIV/0!)"#,
            r#"=IF(RC[-2]>0,"A1:$B$2",#DIV/0!)"#,
        ),
        ("B2", "=Q1!A1+FY25!$C$3", "=Q1!R[-1]C[-1]+FY25!R3C3"),
    ];

    for (origin_a1, a1, expected_r1c1) in cases {
        let parsed = engine_core::parse_a1_ref(origin_a1).unwrap();
        let got_r1c1 = formula_a1_to_r1c1(a1, parsed.coord);
        assert_eq!(got_r1c1, expected_r1c1, "A1->R1C1 mismatch at {origin_a1}: {a1}");
        let back_a1 = formula_r1c1_to_a1(&got_r1c1, parsed.coord);
        assert_eq!(back_a1, a1, "R1C1->A1 roundtrip mismatch at {origin_a1}: {got_r1c1}");
    }

    // Double-check absolute/mixed coords at a completely different cell origin.
    let origin = CellCoord::new(100, 10).unwrap();
    let formula = "=A100+$A100+A$100+$A$100";
    let r1c1 = formula_a1_to_r1c1(formula, origin);
    assert_eq!(formula_r1c1_to_a1(&r1c1, origin), formula);
}

#[test]
fn read_range_compact_tsv_and_r1c1_compression_decode_losslessly() {
    let mut s = build_sample_pnl();
    // Add edge-case literal cells: exact "^", tab, newline, backslash.
    s.set_cell("A8", "^").unwrap();
    s.set_cell("B8", "hello\tworld").unwrap();
    s.set_cell("C8", "line1\nline2").unwrap();
    s.set_cell("D8", r#"path\to\file"#).unwrap();

    // Expected original cells in A1:G8.
    let mut expected = BTreeMap::new();
    for r in 1..=8 {
        for c in 0..7u8 {
            let rf = format!("{}{r}", (b'A' + c) as char);
            let v = s.get_cell(&rf);
            if !v.is_empty() {
                expected.insert(rf, v.to_owned());
            }
        }
    }

    // Uncompressed TSV round-trip.
    let plain = s.read_range_compact(Some("Sheet1"), Some("A1:G8"), false).unwrap();
    assert!(plain.r1c1_blocks.is_empty());
    assert_eq!(plain.decode_to_cells().unwrap(), expected);

    // Compressed TSV + R1C1 round-trip.
    let comp = s.read_range_compact(Some("Sheet1"), Some("A1:G8"), true).unwrap();
    // 4 vertical blocks (D2:D6, E2:E6, F2:F6, G2:G6) + 1 horizontal totals block (D7:F7).
    assert_eq!(comp.r1c1_blocks.len(), 5);
    assert!(comp.r1c1_blocks.iter().any(|b| b.range == "D7:F7" && b.r1c1 == "=SUM(R[-5]C:R[-1]C)"));
    assert!(comp.tsv.contains('^'));
    assert!(comp.tsv.contains("\\^"));
    assert_eq!(comp.decode_to_cells().unwrap(), expected);

    // Formula-only range compresses to empty TSV + 4 R1C1 blocks.
    let formulas_only = s.read_range_compact(Some("Sheet1"), Some("D2:G6"), true).unwrap();
    assert_eq!(formulas_only.r1c1_blocks.len(), 4);
    assert!(formulas_only.tsv.is_empty());
    let mut expected_f = BTreeMap::new();
    for r in 2..=6 {
        for c in 3..7u8 {
            let rf = format!("{}{r}", (b'A' + c) as char);
            expected_f.insert(rf.clone(), s.get_cell(&rf).to_owned());
        }
    }
    assert_eq!(formulas_only.decode_to_cells().unwrap(), expected_f);

    // JSON-RPC call with compress_r1c1: true.
    let rpc = s.handle_jsonrpc(
        r#"{"jsonrpc":"2.0","id":2,"method":"read_range_compact","params":{"range":"D2:G6","compress_r1c1":true}}"#,
    );
    assert!(rpc.contains("\"r1c1\":[") && rpc.contains("\"tsv\":\"\""));
}

#[test]
fn patch_cells_dry_run_previews_deltas_dependents_and_new_risks_without_mutating() {
    let mut s = build_sample_pnl();
    // ReadOnly mode still allows dry_run preview!
    s.set_mode(PermissionMode::ReadOnly);

    let edits = vec![
        PatchEdit {
            cell_ref: "B2".to_owned(),
            value: Some("0".to_owned()), // makes D2=0 -> G2 becomes #DIV/0! and G7 changes!
        },
        PatchEdit {
            cell_ref: "C3".to_owned(),
            value: Some("100".to_owned()), // doubles row 3 revenue & totals
        },
    ];

    let before_cells = s.list_cells();
    let preview = s.patch_cells(None, &edits, true).unwrap();
    assert!(preview.dry_run);
    assert!(!preview.applied);
    // Workbook MUST be untouched after dry_run.
    assert_eq!(s.list_cells(), before_cells);
    assert_eq!(s.get_cell("B2"), "20");
    assert_eq!(s.get_cell("C3"), "50");

    assert_eq!(preview.changes.len(), 2);
    assert!(preview
        .recalculated_dependents
        .iter()
        .any(|d| d.cell_ref == "D2" && d.before == "1000" && d.after == "0"));
    assert!(preview
        .recalculated_dependents
        .iter()
        .any(|d| d.cell_ref == "G2" && d.after == "#DIV/0!"));
    assert!(preview
        .recalculated_dependents
        .iter()
        .any(|d| d.cell_ref == "D7"));
    // New Risk X-Ray problem detected!
    assert!(preview
        .new_risks
        .iter()
        .any(|f| f.category == "formula_error" && f.location == "Sheet1!G2" && f.message.contains("#DIV/0!")));
    assert!(preview.risk_score_after > preview.risk_score_before);
}

#[test]
fn patch_cells_respects_read_only_and_commits_atomically_with_single_undo() {
    let mut s = build_sample_pnl();
    s.set_mode(PermissionMode::ReadOnly);

    let edits = vec![
        PatchEdit {
            cell_ref: "B2".to_owned(),
            value: Some("0".to_owned()),
        },
        PatchEdit {
            cell_ref: "C3".to_owned(),
            value: Some("100".to_owned()),
        },
    ];

    // Write blocked in ReadOnly mode via Rust API and JSON-RPC.
    assert_eq!(
        s.patch_cells(None, &edits, false),
        Err(BridgeError::ReadOnlyMode)
    );
    let denied = s.handle_jsonrpc(
        r#"{"jsonrpc":"2.0","id":3,"method":"patch_cells","params":{"edits":[{"ref":"B2","value":"0"}],"dry_run":false}}"#,
    );
    assert!(denied.contains("-32001") && denied.contains("READ_ONLY_MODE"));
    assert_eq!(s.get_cell("B2"), "20");

    // Omitting dry_run defaults to safe preview (dry_run: true).
    let default_dry = s.handle_jsonrpc(
        r#"{"jsonrpc":"2.0","id":4,"method":"patch_cells","params":{"edits":[{"ref":"B2","value":"0"}]}}"#,
    );
    assert!(default_dry.contains("\"dry_run\":true") && default_dry.contains("\"applied\":false"));
    assert_eq!(s.get_cell("B2"), "20");

    // Authorize ReadWrite and commit.
    s.set_mode(PermissionMode::ReadWrite);
    let applied = s.patch_cells(None, &edits, false).unwrap();
    assert!(!applied.dry_run);
    assert!(applied.applied);
    assert_eq!(s.get_cell("B2"), "0");
    assert_eq!(s.get_cell("C3"), "100");
    assert!(applied
        .new_risks
        .iter()
        .any(|f| f.location == "Sheet1!G2" && f.message.contains("#DIV/0!")));

    // One single undo reverts ALL patched cells atomically.
    assert_eq!(s.undo(), Ok(true));
    assert_eq!(s.get_cell("B2"), "20");
    assert_eq!(s.get_cell("C3"), "50");

    // One single redo reapplies ALL patched cells.
    assert_eq!(s.redo(), Ok(true));
    assert_eq!(s.get_cell("B2"), "0");
    assert_eq!(s.get_cell("C3"), "100");

    // JSON-RPC null clears cell.
    let cleared = s.handle_jsonrpc(
        r#"{"jsonrpc":"2.0","id":5,"method":"patch_cells","params":{"edits":[{"ref":"A6","value":null}],"dry_run":false}}"#,
    );
    assert!(cleared.contains("\"applied\":true") && cleared.contains("\"to\":null"));
    assert_eq!(s.get_cell("A6"), "");
}

#[test]
fn non_default_sheet_s_defaults_and_rejects_missing_sheet() {
    let mut s = BridgeSession::new();
    s.set_mode(PermissionMode::ReadWrite);
    s.register_sheet("S");
    s.set_active_sheet("S");
    s.set_cell("S!A1", "10").unwrap();
    s.set_cell("S!B1", "=A1*2").unwrap();

    // Reading without `sheet` targets active/first sheet `S`.
    let range = s.read_range_compact(None, Some("A1:B1"), false).unwrap();
    assert_eq!(range.sheet, "S");
    assert_eq!(range.tsv, "10\t=A1*2");

    // Patching without `sheet` updates sheet `S` (not a phantom `Sheet1`).
    let patched = s
        .patch_cells(
            None,
            &[PatchEdit {
                cell_ref: "A1".to_owned(),
                value: Some("25".to_owned()),
            }],
            false,
        )
        .unwrap();
    assert!(patched.applied);
    assert_eq!(s.get_cell("S!A1"), "25");
    assert_eq!(s.get_cell("A1"), "");
    assert!(patched
        .recalculated_dependents
        .iter()
        .any(|d| d.cell_ref == "S!B1" && d.after == "50"));

    // Nonexistent sheet must return explicit SheetNotFound error.
    assert_eq!(
        s.read_range_compact(Some("Missing"), Some("A1:B1"), false),
        Err(BridgeError::SheetNotFound)
    );
    assert_eq!(
        s.patch_cells(
            Some("Missing"),
            &[PatchEdit {
                cell_ref: "A1".to_owned(),
                value: Some("99".to_owned()),
            }],
            false,
        ),
        Err(BridgeError::SheetNotFound)
    );
    assert_eq!(
        s.patch_cells(
            None,
            &[PatchEdit {
                cell_ref: "Missing!A1".to_owned(),
                value: Some("99".to_owned()),
            }],
            false,
        ),
        Err(BridgeError::SheetNotFound)
    );
}

#[test]
fn patch_cells_rejects_invalid_formula_syntax_without_mutating() {
    let mut s = build_sample_pnl();
    s.set_mode(PermissionMode::ReadWrite);
    let before = s.list_cells();

    let res = s.patch_cells(
        None,
        &[PatchEdit {
            cell_ref: "B2".to_owned(),
            value: Some("=SUM(".to_owned()),
        }],
        false,
    );
    assert_eq!(res, Err(BridgeError::InvalidParams));
    assert_eq!(s.list_cells(), before);

    // Direct JSON-RPC must also return an error and never emit applied:true.
    let rpc = s.handle_jsonrpc(
        r#"{"jsonrpc":"2.0","id":77,"method":"patch_cells","params":{"dry_run":false,"edits":[{"ref":"B2","value":"=SUM("}]}}"#,
    );
    assert!(rpc.contains("\"error\"") && !rpc.contains("\"applied\":true"), "rpc={rpc}");
    assert_eq!(s.list_cells(), before);
}
