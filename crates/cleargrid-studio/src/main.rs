#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands_list;
mod dto;
mod fn_docs;
mod studio_helpers;
mod studio_state;

use dto::{CommandInfoDto, CommandResultDto, FindMatchDto, FnEntryDto, WorkbookSnapshotDto, XRayReportDto};
use serde_json::Value;
use std::sync::Mutex;
use studio_state::StudioState;
use tauri::State;

struct AppHandleState(Mutex<StudioState>);

#[tauri::command]
fn get_snapshot(state: State<'_, AppHandleState>) -> Result<WorkbookSnapshotDto, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(guard.snapshot())
}

#[tauri::command]
fn dispatch_command(
    state: State<'_, AppHandleState>,
    cmd: String,
    payload: Option<Value>,
) -> Result<CommandResultDto, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    guard.dispatch(&cmd, payload.unwrap_or_else(|| serde_json::json!({})))
}

#[tauri::command]
fn list_commands() -> Vec<CommandInfoDto> {
    commands_list::command_catalog()
}

#[tauri::command]
fn search_functions(query: String, category: String, limit: Option<usize>) -> Vec<FnEntryDto> {
    fn_docs::search_functions(&query, &category, limit.unwrap_or(120))
}

#[tauri::command]
fn get_xray_report(state: State<'_, AppHandleState>) -> Result<XRayReportDto, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(guard.build_xray_report())
}

#[tauri::command]
fn find_in_workbook(
    state: State<'_, AppHandleState>,
    query: String,
    case_sensitive: Option<bool>,
) -> Result<Vec<FindMatchDto>, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(guard.search_cells(&query, case_sensitive.unwrap_or(false)))
}

#[tauri::command]
fn replace_in_workbook(
    state: State<'_, AppHandleState>,
    find: String,
    replace: String,
    all: Option<bool>,
    case_sensitive: Option<bool>,
) -> Result<CommandResultDto, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let cnt = guard.replace_cells(&find, &replace, all.unwrap_or(false), case_sensitive.unwrap_or(false));
    let msg = format!("Replaced {} occurrence(s)", cnt);
    guard.status_message = msg.clone();
    Ok(CommandResultDto {
        ok: true,
        message: msg,
        snapshot: guard.snapshot(),
        data: Some(serde_json::json!({ "count": cnt })),
    })
}

#[tauri::command]
fn set_window_title(window: tauri::Window, title: String) -> Result<(), String> {
    window.set_title(&title).map_err(|e| e.to_string())
}

fn main() {
    let state = AppHandleState(Mutex::new(StudioState::new_demo()));
    tauri::Builder::default()
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            dispatch_command,
            list_commands,
            search_functions,
            get_xray_report,
            find_in_workbook,
            replace_in_workbook,
            set_window_title,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ClearGrid Studio");
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unknown_command_errors_strictly() {
        let mut st = StudioState::new_demo();
        let err = st.dispatch("nonexistent.stub", json!({})).unwrap_err();
        assert!(err.contains("Unknown command"), "got: {err}");
    }

    #[test]
    fn demo_workbook_evaluates_formulas_and_cond_formats() {
        let st = StudioState::new_demo();
        let snap = st.snapshot();
        assert_eq!(snap.active_sheet, "Sales");
        assert_eq!(snap.active_addr, "C4");
        assert_eq!(snap.active_formula, "=SUM(C2:C3)");
        assert_eq!(snap.active_display, "$230.00");
        assert!(snap.fn_count >= 502, "expected 502+ functions, got {}", snap.fn_count);
        assert_eq!(snap.locales.len(), 9, "expected 9 i18n locales");
        assert!(snap.cells.iter().any(|c| c.data_bar_pct.is_some()));
        assert!(snap.cells.iter().any(|c| c.icon_tier.is_some()));
        assert!(snap.charts.len() == 1);
        assert!(snap.pr_branch.is_some());
    }

    #[test]
    fn copy_shifts_refs_and_cut_preserves_refs() {
        let mut st = StudioState::new_demo();
        st.dispatch("cell.set", json!({ "row": 1, "col": 6, "value": "=B2+$C$2" })).unwrap();
        st.dispatch("cell.select", json!({ "row": 1, "col": 6 })).unwrap();
        st.dispatch("home.copy", json!({})).unwrap();
        st.dispatch("cell.select", json!({ "row": 2, "col": 6 })).unwrap();
        st.dispatch("home.paste", json!({})).unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(2, 6)).map(String::as_str), Some("=B3+$C$2"));

        st.dispatch("cell.select", json!({ "row": 1, "col": 6 })).unwrap();
        st.dispatch("home.cut", json!({})).unwrap();
        st.dispatch("cell.select", json!({ "row": 4, "col": 6 })).unwrap();
        st.dispatch("home.paste", json!({})).unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(4, 6)).map(String::as_str), Some("=B2+$C$2"));
    }

    #[test]
    fn undo_redo_restores_cleared_cells() {
        let mut st = StudioState::new_demo();
        st.dispatch("cell.select", json!({ "row": 1, "col": 1, "rowEnd": 2, "colEnd": 2 })).unwrap();
        st.dispatch("home.clear_contents", json!({})).unwrap();
        assert!(st.active_extra().raw_cells.get(&(1, 1)).is_none());
        st.dispatch("home.undo", json!({})).unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(1, 1)).map(String::as_str), Some("100"));
        st.dispatch("home.redo", json!({})).unwrap();
        assert!(st.active_extra().raw_cells.get(&(1, 1)).is_none());
    }

    #[test]
    fn pivot_table_and_pr_diff_and_xray_work() {
        let mut st = StudioState::new_demo();
        let xray = st.build_xray_report();
        assert_eq!(xray.target, "Sales!C4");
        assert!(!xray.steps.is_empty());
        assert!(!xray.findings.is_empty());
        assert!(!xray.heatmap.is_empty());

        st.dispatch("review.pr_accept_cell", json!({ "sheet": "Sales", "addr": "B5" })).unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(4, 1)).map(String::as_str), Some("68"));
        st.dispatch("review.pr_reject_cell", json!({ "sheet": "Sales", "addr": "C5" })).unwrap();

        st.dispatch("insert.pivot", json!({ "rowField": "Segment", "valueFields": ["Actual ($K)", "Plan ($K)"], "aggregation": "sum" })).unwrap();
        assert_eq!(st.active_sheet, "Pivot Summary");
        assert!(st.pivot.total_primary > 300.0);
    }

    #[test]
    fn all_9_locales_including_arabic_rtl_work() {
        let mut st = StudioState::new_demo();
        for code in ["en", "ru", "uk", "de", "fr", "es", "ar", "ja", "zh"] {
            let res = st.dispatch("settings.language", json!({ "code": code })).unwrap();
            assert_eq!(res.snapshot.locale.code, code);
            if code == "ar" {
                assert_eq!(res.snapshot.locale.direction, "rtl");
            }
        }
    }

    #[test]
    fn all_catalog_commands_are_wired_with_zero_unknowns() {
        let mut st = StudioState::new_demo();
        let catalog = commands_list::command_catalog();
        assert!(catalog.len() >= 100, "expected 100+ commands");
        let temp_dir = std::env::temp_dir();
        let xlsx_path = temp_dir.join("cleargrid_studio_cmd_test.xlsx").to_string_lossy().to_string();
        let csv_path = temp_dir.join("cleargrid_studio_cmd_test.csv").to_string_lossy().to_string();
        let cgrid_path = temp_dir.join("cleargrid_studio_cmd_test.cgrid").to_string_lossy().to_string();
        let tsv_path = temp_dir.join("cleargrid_studio_cmd_test.tsv").to_string_lossy().to_string();
        // Seed files before file.open / data.import_csv run
        st.save_path(&xlsx_path).unwrap();
        st.save_path(&csv_path).unwrap();

        for cmd in &catalog {
            let payload = match cmd.id.as_str() {
                "file.open" => json!({ "path": xlsx_path }),
                "file.save" | "file.save_as" | "file.export_xlsx" => json!({ "path": xlsx_path }),
                "file.export_cgrid" => json!({ "path": cgrid_path }),
                "file.export_csv" => json!({ "path": csv_path }),
                "file.export_tsv" => json!({ "path": tsv_path }),
                "file.pin_recent" => json!({ "path": xlsx_path }),
                "data.import_csv" => json!({ "path": csv_path }),
                "insert.link" => json!({ "url": "https://cleargrid.dev", "text": "Docs" }),
                "formulas.define_name" => json!({ "name": "TestRange", "refersTo": "Sales!$B$2:$B$5" }),
                "formulas.delete_name" => json!({ "name": "TestRange" }),
                "sheet.select" => json!({ "name": st.sheets_order[0] }),
                "sheet.rename" => json!({ "oldName": "Sheet2", "newName": "Renamed2" }),
                "sheet.delete" => json!({ "name": "Renamed2" }),
                "review.pr_accept_cell" | "review.pr_reject_cell" => {
                    st.dispatch("review.pr_create_demo", json!({})).ok();
                    json!({ "sheet": "Sales", "addr": "B5" })
                }
                "data.goal_seek" => {
                    let mut gs = StudioState::new_demo();
                    let r = gs.dispatch("data.goal_seek", json!({ "targetCell": "C4", "targetValue": 250.0, "changingCell": "C2" }));
                    assert!(r.is_ok(), "data.goal_seek failed: {:?}", r.err());
                    continue;
                }
                "review.protect_toggle" => {
                    // Skip locking permanently in the middle of sweep; test explicitly below
                    continue;
                }
                _ => json!({}),
            };
            let res = st.dispatch(&cmd.id, payload);
            assert!(res.is_ok(), "command {} failed: {:?}", cmd.id, res.err());
        }
        // Explicitly test protect toggle on & off
        st.dispatch("review.protect_toggle", json!({})).unwrap();
        assert!(st.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "X" })).is_err());
        st.dispatch("review.protect_toggle", json!({})).unwrap();

        let _ = std::fs::remove_file(&xlsx_path);
        let _ = std::fs::remove_file(&csv_path);
        let _ = std::fs::remove_file(&cgrid_path);
        let _ = std::fs::remove_file(&tsv_path);
    }

    #[test]
    fn xlsx_round_trip_preserves_formulas_comments_cf_charts_and_freeze() {
        let mut st = StudioState::new_demo();
        st.dispatch("view.freeze_top_row", json!({})).unwrap();
        st.dispatch("data.filter_toggle", json!({})).unwrap();
        let path = std::env::temp_dir()
            .join("cleargrid_studio_rt.xlsx")
            .to_string_lossy()
            .to_string();
        st.save_path(&path).unwrap();

        let mut st2 = StudioState::new_demo();
        st2.open_path(&path).unwrap();
        let snap = st2.snapshot();
        assert!(snap.sheets.iter().any(|s| s.name == "Sales"));
        assert_eq!(snap.freeze_rows, 1);
        assert!(snap.filter_range.is_some());
        assert!(!snap.comments.is_empty());
        assert!(!snap.cond_rules.is_empty());
        assert!(!snap.charts.is_empty());
        let c4 = snap.cells.iter().find(|c| c.addr == "C4").unwrap();
        assert_eq!(c4.raw, "=SUM(C2:C3)");
        assert_eq!(c4.display, "$230.00");
        assert!(c4.bold, "C4 bold should survive .xlsx round-trip");
        assert_eq!(c4.h_align, "right");
        assert_eq!(c4.num_fmt, "currency");

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn export_studio_xlsx_for_excel_com_check() {
        let mut st = StudioState::new_demo();
        st.dispatch("view.freeze_top_row", json!({})).unwrap();
        st.dispatch("data.filter_toggle", json!({})).unwrap();
        let out = std::env::temp_dir().join("cleargrid_studio_excel_verify.xlsx");
        st.save_path(&out.to_string_lossy()).unwrap();
        assert!(out.exists());
    }

    #[test]
    fn structural_row_insert_delete_rewrites_formulas_and_subtotal_respects_hidden() {
        let mut st = StudioState::new_demo();
        st.dispatch("file.new_blank", json!({})).unwrap();
        st.dispatch("cell.set", json!({ "row": 1, "col": 2, "value": "10" })).unwrap(); // C2
        st.dispatch("cell.set", json!({ "row": 2, "col": 2, "value": "20" })).unwrap(); // C3
        st.dispatch("cell.set", json!({ "row": 3, "col": 2, "value": "30" })).unwrap(); // C4
        st.dispatch("cell.set", json!({ "row": 4, "col": 2, "value": "40" })).unwrap(); // C5
        st.dispatch("cell.set", json!({ "row": 5, "col": 2, "value": "=SUM(C2:C5)" })).unwrap(); // C6
        st.dispatch("cell.select", json!({ "row": 3, "col": 2 })).unwrap(); // row 4
        st.dispatch("home.insert_row", json!({})).unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(6, 2)).map(String::as_str), Some("=SUM(C2:C6)"));

        st.dispatch("cell.select", json!({ "row": 3, "col": 2 })).unwrap();
        st.dispatch("home.delete_row", json!({})).unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(5, 2)).map(String::as_str), Some("=SUM(C2:C5)"));

        // SUBTOTAL(109, ...) skips manually hidden rows while SUM includes all
        st.active_extra_mut().hidden_rows.insert(2); // hide C3 (20)
        st.dispatch("cell.set", json!({ "row": 6, "col": 2, "value": "=SUBTOTAL(109,C2:C5)" })).unwrap();
        let snap = st.snapshot();
        let sum_c6 = snap.cells.iter().find(|c| c.addr == "C6").unwrap();
        let sub_c7 = snap.cells.iter().find(|c| c.addr == "C7").unwrap();
        assert_eq!(sum_c6.display, "100");
        assert_eq!(sub_c7.display, "80");
    }

    #[test]
    fn xlsx_round_trip_preserves_borders_underline_and_strikethrough() {
        let mut st = StudioState::new_demo();
        st.dispatch("cell.select", json!({ "row": 1, "col": 1 })).unwrap();
        st.dispatch("home.underline", json!({})).unwrap();
        st.dispatch("home.strike", json!({})).unwrap();
        st.dispatch("home.border", json!({ "style": "all" })).unwrap();
        let path = std::env::temp_dir()
            .join("cleargrid_studio_borders_rt.xlsx")
            .to_string_lossy()
            .to_string();
        st.save_path(&path).unwrap();

        let mut st2 = StudioState::new_demo();
        st2.open_path(&path).unwrap();
        let b2 = st2.snapshot().cells.into_iter().find(|c| c.addr == "B2").unwrap();
        assert!(b2.underline, "underline should survive .xlsx round-trip");
        assert!(b2.strikethrough, "strikethrough should survive .xlsx round-trip");
        assert_eq!(b2.border, "all", "border should survive .xlsx round-trip");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn outside_border_sets_all_four_outer_edges_and_round_trips() {
        let mut st = StudioState::new_demo();
        // Put non-empty values in B2:D4 via clear border first
        st.dispatch("cell.select", json!({ "row": 1, "col": 1, "rowEnd": 3, "colEnd": 3 })).unwrap();
        st.dispatch("home.border", json!({ "style": "none" })).unwrap();
        st.dispatch("home.border", json!({ "style": "outside" })).unwrap();

        let snap = st.snapshot();
        let border_of = |addr: &str| {
            snap.cells
                .iter()
                .find(|c| c.addr == addr)
                .map(|c| c.border.clone())
                .unwrap_or_else(|| "none".to_owned())
        };
        assert_eq!(border_of("B2"), "e:tl", "top-left corner needs top+left");
        assert_eq!(border_of("C2"), "top", "top middle needs top");
        assert_eq!(border_of("D2"), "e:tr", "top-right corner needs top+right");
        assert_eq!(border_of("B3"), "left", "middle-left needs left");
        assert_eq!(border_of("C3"), "none", "interior cell must stay borderless");
        assert_eq!(border_of("D3"), "right", "middle-right needs right");
        assert_eq!(border_of("B4"), "e:bl", "bottom-left corner needs bottom+left");
        assert_eq!(border_of("C4"), "bottom", "bottom middle needs bottom");
        assert_eq!(border_of("D4"), "e:rb", "bottom-right corner needs bottom+right");

        let path = std::env::temp_dir()
            .join("cleargrid_studio_outside_border_rt.xlsx")
            .to_string_lossy()
            .to_string();
        st.save_path(&path).unwrap();
        let mut st2 = StudioState::new_demo();
        st2.open_path(&path).unwrap();
        let snap2 = st2.snapshot();
        let border2 = |addr: &str| {
            snap2.cells
                .iter()
                .find(|c| c.addr == addr)
                .map(|c| c.border.clone())
                .unwrap_or_else(|| "none".to_owned())
        };
        assert_eq!(border2("B2"), "e:tl");
        assert_eq!(border2("D4"), "e:rb");
        assert_eq!(border2("C3"), "none");
        let _ = std::fs::remove_file(&path);
    }
}
