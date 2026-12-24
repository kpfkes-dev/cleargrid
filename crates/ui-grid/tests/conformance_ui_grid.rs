use ui_grid::{
    autofill_numeric, autofill_text_num, cycle_ref_abs, flash_fill_infer_apply, toggle_checkbox,
    AxisLayout, CommandRegistry, FormulaBar, FormulaBarMode, Selection,
};

#[test]
fn virtual_viewport_and_selection() {
    let rows = AxisLayout::new(1_048_576, 20);
    assert_eq!(rows.visible_range(0, 100), Some((1, 5)));
    assert_eq!(rows.visible_range(100, 50), Some((6, 8)));
    assert_eq!(rows.visible_range(20_000_000, 60), Some((1_000_001, 1_000_003)));
    assert_eq!(rows.hit_test(0), Some(1));
    assert_eq!(rows.hit_test(19), Some(1));
    assert_eq!(rows.hit_test(20), Some(2));

    let mut hidden = AxisLayout::new(10, 20);
    hidden.set_size(2, 0);
    assert_eq!(hidden.hit_test(25), Some(3));
    assert_eq!(hidden.offset_of(3), 20);

    let cols = AxisLayout::new(16_384, 80);
    assert_eq!(cols.visible_range(0, 250), Some((1, 4)));

    let sel = Selection::range(5, 4, 2, 1);
    assert_eq!(sel.bounds(), (2, 1, 5, 4));
    assert_eq!(Selection::entire_row(7).bounds(), (7, 1, 7, 16_384));
    assert_eq!(Selection::entire_col(3).bounds(), (1, 3, 1_048_576, 3));
}

#[test]
fn formula_bar_and_f4_cycle() {
    let mut fb = FormulaBar::new();
    assert_eq!(fb.mode(), FormulaBarMode::Ready);
    fb.begin_edit("=A1+1");
    assert_eq!(fb.mode(), FormulaBarMode::Edit);
    assert_eq!(fb.commit(), "=A1+1");
    assert_eq!(fb.mode(), FormulaBarMode::Ready);

    assert_eq!(cycle_ref_abs("A1"), "$A$1");
    assert_eq!(cycle_ref_abs("$A$1"), "A$1");
    assert_eq!(cycle_ref_abs("A$1"), "$A1");
    assert_eq!(cycle_ref_abs("$A1"), "A1");
    assert_eq!(cycle_ref_abs("BC42"), "$BC$42");
    assert_eq!(cycle_ref_abs("SUM"), "SUM");
}

#[test]
fn autofill_flash_fill_palette_and_checkbox() {
    assert_eq!(autofill_numeric(&[1.0, 2.0], 3), vec![3.0, 4.0, 5.0]);
    assert_eq!(autofill_numeric(&[10.0, 20.0], 3), vec![30.0, 40.0, 50.0]);
    assert_eq!(autofill_numeric(&[7.0], 3), vec![7.0, 7.0, 7.0]);
    assert_eq!(
        autofill_text_num("Item 1", "Item 2", 2),
        vec!["Item 3".to_owned(), "Item 4".to_owned()]
    );
    assert_eq!(
        autofill_text_num("Q1", "Q2", 2),
        vec!["Q3".to_owned(), "Q4".to_owned()]
    );

    assert_eq!(flash_fill_infer_apply("john", "JOHN", "mary"), Some("MARY".into()));
    assert_eq!(flash_fill_infer_apply("JOHN", "john", "MARY"), Some("mary".into()));
    assert_eq!(flash_fill_infer_apply("John Doe", "John", "Jane Smith"), Some("Jane".into()));
    assert_eq!(flash_fill_infer_apply("John Doe", "Doe", "Jane Smith"), Some("Smith".into()));
    assert_eq!(flash_fill_infer_apply("abc", "xyz", "123"), None);

    let reg = CommandRegistry::default_ribbon();
    assert_eq!(reg.search("sort").first().map(|c| c.id), Some("sort_asc"));
    assert_eq!(reg.search("pivot").first().map(|c| c.id), Some("insert_pivot"));
    assert!(reg.search("zzzz").is_empty());

    assert!(toggle_checkbox(false));
    assert!(!toggle_checkbox(true));
}
