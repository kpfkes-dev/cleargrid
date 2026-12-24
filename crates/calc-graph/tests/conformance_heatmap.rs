use calc_graph::{heatmap_to_json, CalcConfig, CalcEngine, CellKey};
use engine_core::{CellCoord, CellValue};

#[test]
fn recalc_heatmap_tracks_metrics_depth_dependents_and_volatile() {
    let mut engine = CalcEngine::new(CalcConfig::default());
    let sh = engine.add_sheet("Sheet1").unwrap();
    let k = |r, c| CellKey::new(sh, CellCoord::new(r, c).unwrap());

    engine.set_value(k(1, 1), CellValue::number(10.0)); // A1
    engine.set_formula(k(2, 1), "=A1*2").unwrap(); // A2 -> depth 1, 2 dependents (A3, A4)
    engine.set_formula(k(3, 1), "=A2+5").unwrap(); // A3 -> depth 2, 1 dependent (A4)
    engine.set_formula(k(4, 1), "=A3+NOW()").unwrap(); // A4 -> depth 3, volatile = true

    let report = engine.recalculate();
    assert_eq!(report.evaluated, 3);

    let m_a2 = engine.cell_metrics(k(2, 1));
    assert_eq!(m_a2.cell_ref, "A2");
    assert_eq!(m_a2.eval_count, 1);
    assert_eq!(m_a2.dependent_count, 2);
    assert_eq!(m_a2.depth, 1);
    assert!(!m_a2.is_volatile);

    let m_a4 = engine.cell_metrics(k(4, 1));
    assert_eq!(m_a4.cell_ref, "A4");
    assert_eq!(m_a4.dependent_count, 0);
    assert_eq!(m_a4.depth, 3);
    assert!(m_a4.is_volatile);

    let top2 = engine.recalc_heatmap(2);
    assert_eq!(top2.len(), 2);
    let json = heatmap_to_json(&top2);
    assert!(json.contains("\"duration_us\":") && json.contains("\"dependent_count\":") && json.contains("\"volatile\":"));
}
