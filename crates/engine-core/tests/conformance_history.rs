use engine_core::{CellCoord, CellValue, Command, CommandHistory, DateSystem, Workbook};

fn set(sheet: usize, r: u32, c: u32, val: f64) -> Command {
    Command::SetCell {
        sheet,
        coord: CellCoord::new(r, c).unwrap(),
        value: CellValue::number(val),
    }
}

#[test]
fn non_linear_branching_preserves_redo_and_lca_checkout() {
    let mut wb = Workbook::new(DateSystem::Date1900);
    let sh = wb.add_sheet("Sheet1").unwrap();
    let a1 = CellCoord::new(1, 1).unwrap();
    let b1 = CellCoord::new(1, 2).unwrap();

    let mut hist = CommandHistory::new();
    let n1 = hist.commit(&mut wb, set(sh, 1, 1, 10.0), "base A1", "user").unwrap();
    let n2 = hist.commit(&mut wb, set(sh, 1, 2, 20.0), "branch A B1=20", "user").unwrap();

    // Undo back to n1, then make a DIFFERENT edit -> creates sibling branch n3 WITHOUT losing n2!
    assert_eq!(hist.undo(&mut wb).unwrap(), Some(n1));
    assert_eq!(wb.sheet(sh).unwrap().get(b1), CellValue::Empty);

    let n3 = hist.commit(&mut wb, set(sh, 1, 2, 99.0), "branch B B1=99", "agent").unwrap();
    assert_eq!(hist.node_count(), 4); // root, n1, n2, n3
    assert_eq!(hist.node(n1).unwrap().children, vec![n2, n3]);
    assert_eq!(wb.sheet(sh).unwrap().get(b1), CellValue::Number(99.0));

    // Jump directly across sibling branches (n3 -> n2) via LCA (n1)
    let steps = hist.checkout(&mut wb, n2).unwrap();
    assert_eq!(steps, 2); // undo n3, apply n2
    assert_eq!(hist.head(), n2);
    assert_eq!(wb.sheet(sh).unwrap().get(a1), CellValue::Number(10.0));
    assert_eq!(wb.sheet(sh).unwrap().get(b1), CellValue::Number(20.0));

    // Jump back to n3
    assert_eq!(hist.checkout(&mut wb, n3).unwrap(), 2);
    assert_eq!(wb.sheet(sh).unwrap().get(b1), CellValue::Number(99.0));

    // Redo index selector works from branch point n1
    assert_eq!(hist.checkout(&mut wb, n1).unwrap(), 1);
    assert_eq!(hist.redo(&mut wb, 0).unwrap(), Some(n2));
    assert_eq!(wb.sheet(sh).unwrap().get(b1), CellValue::Number(20.0));
}

#[test]
fn snapshots_batch_blame_and_json_export() {
    let mut wb = Workbook::new(DateSystem::Date1900);
    let sh = wb.add_sheet("Model").unwrap();
    let a1 = CellCoord::new(1, 1).unwrap();
    let a2 = CellCoord::new(2, 1).unwrap();

    let mut hist = CommandHistory::new();
    let n1 = hist.commit(&mut wb, set(sh, 1, 1, 5.0), "init A1", "user").unwrap();
    hist.tag_snapshot("v1", n1).unwrap();

    let n2 = hist
        .commit(
            &mut wb,
            Command::Batch(vec![set(sh, 1, 1, 15.0), set(sh, 2, 1, 30.0)]),
            "batch update",
            "agent",
        )
        .unwrap();
    hist.tag_snapshot("v2", n2).unwrap();

    // Cell blame finds both n2 (inside Batch) and n1 for A1, only n2 for A2.
    assert_eq!(hist.blame_cell(sh, a1), vec![n2, n1]);
    assert_eq!(hist.blame_cell(sh, a2), vec![n2]);

    // Checkout named snapshot v1 reverts whole batch cleanly.
    hist.checkout_snapshot(&mut wb, "v1").unwrap();
    assert_eq!(wb.sheet(sh).unwrap().get(a1), CellValue::Number(5.0));
    assert_eq!(wb.sheet(sh).unwrap().get(a2), CellValue::Empty);

    // Checkout v2 restores whole batch.
    hist.checkout_snapshot(&mut wb, "v2").unwrap();
    assert_eq!(wb.sheet(sh).unwrap().get(a1), CellValue::Number(15.0));
    assert_eq!(wb.sheet(sh).unwrap().get(a2), CellValue::Number(30.0));

    let json = hist.export_log_json();
    assert!(json.contains("\"head\":2"));
    assert!(json.contains("\"v1\":1") && json.contains("\"v2\":2"));
    assert!(json.contains("\"author\":\"agent\""));
}
