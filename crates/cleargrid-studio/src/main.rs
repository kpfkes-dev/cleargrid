#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands_list;
mod dto;
mod fn_docs;
mod studio_helpers;
mod studio_state;

use dto::{
    CommandInfoDto, CommandResultDto, FindMatchDto, FnEntryDto, I18nBundleDto,
    SelectionDeltaDto, ViewportPatchDto, WorkbookSnapshotDto, XRayReportDto,
};
use serde_json::Value;
use std::sync::Mutex;
use studio_state::StudioState;
use tauri::{Manager, State, WindowEvent};

struct AppHandleState(Mutex<StudioState>);

#[tauri::command]
fn get_snapshot(state: State<'_, AppHandleState>) -> Result<WorkbookSnapshotDto, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(guard.snapshot())
}

#[tauri::command]
fn get_i18n(state: State<'_, AppHandleState>) -> Result<I18nBundleDto, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(guard.i18n_bundle())
}

#[tauri::command]
fn select_cell(state: State<'_, AppHandleState>, payload: Option<Value>) -> Result<SelectionDeltaDto, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    guard.dispatch_select_delta(&payload.unwrap_or_else(|| serde_json::json!({})))
}

#[tauri::command]
fn get_viewport(
    state: State<'_, AppHandleState>,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<ViewportPatchDto, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(guard.viewport_patch(r0, c0, r1, c1))
}

#[tauri::command]
fn dispatch_command(
    state: State<'_, AppHandleState>,
    cmd: String,
    payload: Option<Value>,
) -> Result<CommandResultDto, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    guard.dispatch_ipc(&cmd, payload.unwrap_or_else(|| serde_json::json!({})))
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
    search_in: Option<String>,
) -> Result<Vec<FindMatchDto>, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(guard.search_cells_in(
        &query,
        case_sensitive.unwrap_or(false),
        search_in.as_deref().unwrap_or("both"),
    ))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn replace_in_workbook(
    state: State<'_, AppHandleState>,
    find: String,
    replace: String,
    all: Option<bool>,
    case_sensitive: Option<bool>,
    search_in: Option<String>,
    target_sheet: Option<String>,
    target_addr: Option<String>,
) -> Result<CommandResultDto, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let cnt = guard.replace_cells_checked_in(
        &find,
        &replace,
        all.unwrap_or(false),
        case_sensitive.unwrap_or(false),
        search_in.as_deref().unwrap_or("both"),
        target_sheet.as_deref(),
        target_addr.as_deref(),
    )?;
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

fn unsaved_close_copy(locale: &str, file_name: &str) -> (&'static str, String) {
    match locale {
        "ru" => (
            "Несохранённые изменения",
            format!("В файле «{file_name}» есть несохранённые изменения. Закрыть без сохранения?"),
        ),
        "uk" => (
            "Незбережені зміни",
            format!("У файлі «{file_name}» є незбережені зміни. Закрити без збереження?"),
        ),
        "de" => (
            "Ungespeicherte Änderungen",
            format!("„{file_name}“ enthält ungespeicherte Änderungen. Ohne Speichern schließen?"),
        ),
        "fr" => (
            "Modifications non enregistrées",
            format!("« {file_name} » contient des modifications non enregistrées. Fermer sans enregistrer ?"),
        ),
        "es" => (
            "Cambios sin guardar",
            format!("«{file_name}» tiene cambios sin guardar. ¿Cerrar sin guardar?"),
        ),
        "ar" => (
            "تغييرات غير محفوظة",
            format!("يحتوي \"{file_name}\" على تغييرات غير محفوظة. هل تريد الإغلاق بدون حفظ؟"),
        ),
        "ja" => (
            "未保存の変更",
            format!("「{file_name}」に未保存の変更があります。保存せずに閉じますか？"),
        ),
        "zh" => (
            "未保存的更改",
            format!("“{file_name}”有未保存的更改。不保存并关闭吗？"),
        ),
        _ => (
            "Unsaved Changes",
            format!("\"{file_name}\" has unsaved changes. Close without saving?"),
        ),
    }
}

fn should_prevent_window_close(dirty: bool, confirmed_discard: bool) -> bool {
    dirty && !confirmed_discard
}

fn main() {
    let state = AppHandleState(Mutex::new(StudioState::new_demo()));
    tauri::Builder::default()
        .manage(state)
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppHandleState>();
                let info = state
                    .0
                    .lock()
                    .ok()
                    .map(|g| (g.dirty, g.settings.language.clone(), g.file_name.clone()));
                if let Some((true, locale, file_name)) = info {
                    let (title, description) = unsaved_close_copy(&locale, &file_name);
                    let res = rfd::MessageDialog::new()
                        .set_level(rfd::MessageLevel::Warning)
                        .set_title(title)
                        .set_description(&description)
                        .set_buttons(rfd::MessageButtons::YesNo)
                        .show();
                    let confirmed = res == rfd::MessageDialogResult::Yes;
                    if should_prevent_window_close(true, confirmed) {
                        api.prevent_close();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            get_i18n,
            select_cell,
            get_viewport,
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
        assert_eq!(snap.file_name, "Monthly_Budget.xlsx");
        assert_eq!(snap.active_sheet, "Budget");
        assert_eq!(snap.active_addr, "A1");
        let cell_of = |addr: &str| snap.cells.iter().find(|c| c.addr == addr).unwrap();
        assert_eq!(cell_of("A5").raw, "=C13");
        assert_eq!(cell_of("A5").display, "$6,395.00");
        assert_eq!(cell_of("B5").display, "$4,427.00");
        assert_eq!(cell_of("C5").display, "$1,968.00");
        assert_eq!(cell_of("D5").display, "30.8%");
        assert_eq!(cell_of("C13").raw, "=SUM(C9:C12)");
        assert_eq!(cell_of("C13").display, "$6,395.00");
        assert!(snap.fn_count >= 502, "expected 502+ functions, got {}", snap.fn_count);
        assert_eq!(snap.locales.len(), 9, "expected 9 i18n locales");
        assert!(snap.cond_rules.len() >= 4);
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
    fn dynamic_array_spills_and_blocks_with_spill_error() {
        let mut st = StudioState::new_demo();
        st.dispatch("cell.set", json!({ "row": 30, "col": 0, "value": "=SEQUENCE(3,2)" })).unwrap();
        let snap = st.snapshot();
        let find_cell = |r: u32, c: u32| snap.cells.iter().find(|x| x.row == r && x.col == c).unwrap();
        assert_eq!(find_cell(30, 0).display, "1");
        assert_eq!(find_cell(30, 0).spill_origin, None);
        assert_eq!(find_cell(30, 1).display, "2");
        assert_eq!(find_cell(30, 1).spill_origin.as_deref(), Some("A31"));
        assert_eq!(find_cell(31, 0).display, "3");
        assert_eq!(find_cell(31, 1).display, "4");
        assert_eq!(find_cell(32, 0).display, "5");
        assert_eq!(find_cell(32, 1).display, "6");

        // Block one cell inside the spill region -> anchor shows #SPILL! and children vanish
        st.dispatch("cell.set", json!({ "row": 31, "col": 1, "value": "BLOCK" })).unwrap();
        let snap2 = st.snapshot();
        let anchor = snap2.cells.iter().find(|x| x.row == 30 && x.col == 0).unwrap();
        assert_eq!(anchor.display, "#SPILL!");
        assert!(anchor.is_error);
        assert!(snap2.cells.iter().find(|x| x.row == 30 && x.col == 1).is_none());
    }

    #[test]
    fn clipboard_exports_tsv_and_parses_external_tsv() {
        let mut st = StudioState::new_demo();
        st.dispatch("cell.select", json!({ "row": 7, "col": 0, "rowEnd": 8, "colEnd": 1 })).unwrap();
        let copied = st.dispatch("home.copy", json!({})).unwrap();
        let tsv = copied.data.as_ref().and_then(|d| d.get("tsv")).and_then(|v| v.as_str()).unwrap();
        assert!(tsv.contains("Category\tPlan"));
        assert!(tsv.contains("Salary\t$4,800.00"));

        st.dispatch("cell.select", json!({ "row": 30, "col": 0 })).unwrap();
        st.dispatch("home.paste", json!({ "externalText": "X1\t10\r\nX2\t20\n" })).unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(30, 0)).map(String::as_str), Some("X1"));
        assert_eq!(st.active_extra().raw_cells.get(&(30, 1)).map(String::as_str), Some("10"));
        assert_eq!(st.active_extra().raw_cells.get(&(31, 0)).map(String::as_str), Some("X2"));
        assert_eq!(st.active_extra().raw_cells.get(&(31, 1)).map(String::as_str), Some("20"));
    }

    #[test]
    fn external_paste_rejects_spill_children_without_overwriting() {
        let mut st = StudioState::new_demo();
        st.dispatch("cell.set", json!({ "row": 30, "col": 0, "value": "=SEQUENCE(3,2)" })).unwrap();
        st.dispatch("cell.select", json!({ "row": 30, "col": 1 })).unwrap();
        let err = st.dispatch("home.paste", json!({ "externalText": "HACK" })).unwrap_err();
        assert!(err.contains("spilled"), "unexpected error: {err}");
        let snap = st.snapshot();
        let child = snap.cells.iter().find(|x| x.row == 30 && x.col == 1).unwrap();
        assert_eq!(child.display, "2");
        assert_eq!(child.spill_origin.as_deref(), Some("A31"));
        assert_eq!(st.active_extra().raw_cells.get(&(30, 1)), None);
        assert_eq!(st.active_extra().raw_cells.get(&(30, 0)).map(String::as_str), Some("=SEQUENCE(3,2)"));
    }

    #[test]
    fn undo_redo_restores_cleared_cells() {
        let mut st = StudioState::new_demo();
        st.dispatch("cell.select", json!({ "row": 8, "col": 1, "rowEnd": 9, "colEnd": 2 })).unwrap();
        st.dispatch("home.clear_contents", json!({})).unwrap();
        assert!(!st.active_extra().raw_cells.contains_key(&(8, 1)));
        st.dispatch("home.undo", json!({})).unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(8, 1)).map(String::as_str), Some("4800"));
        st.dispatch("home.redo", json!({})).unwrap();
        assert!(!st.active_extra().raw_cells.contains_key(&(8, 1)));
    }

    #[test]
    fn pivot_table_and_pr_diff_and_xray_work() {
        let mut st = StudioState::new_demo();
        st.dispatch("cell.select", json!({ "row": 12, "col": 2 })).unwrap();
        let xray = st.build_xray_report();
        assert_eq!(xray.target, "Budget!C13");
        assert!(!xray.steps.is_empty());
        assert!(
            xray.steps.iter().all(|s| !s.is_error && s.result != "#VALUE!"),
            "unexpected error step in X-Ray for Budget!C13 (=SUM(C9:C12)): {:?}",
            xray.steps
        );
        assert!(
            xray.steps.iter().any(|s| s.result == "6395"),
            "expected evaluated SUM(C9:C12)=6395 step in X-Ray: {:?}",
            xray.steps
        );
        assert!(!xray.heatmap.is_empty());

        st.dispatch("review.pr_accept_cell", json!({ "sheet": "Budget", "addr": "B19" })).unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(18, 1)).map(String::as_str), Some("700"));
        st.dispatch("review.pr_reject_cell", json!({ "sheet": "Budget", "addr": "C19" })).unwrap();

        st.dispatch("insert.pivot", json!({ "rowField": "Category", "valueFields": ["Actual", "Plan"], "aggregation": "sum" })).unwrap();
        assert_eq!(st.active_sheet, "Pivot Summary");
        assert!(st.pivot.total_primary > 4000.0);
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
                "data.sql_run" => json!({ "targetSheet": "SQL", "query": "SELECT * FROM Budget LIMIT 2" }),
                "data.sql_save" => json!({ "name": "SmokeSql", "targetSheet": "SQL", "query": "SELECT * FROM Budget LIMIT 2" }),
                "data.sql_delete" => json!({ "name": "SmokeSql" }),
                "insert.link" => json!({ "url": "https://cleargrid.dev", "text": "Docs" }),
                "formulas.define_name" => json!({ "name": "TestRange", "refersTo": "Budget!$B$9:$C$12" }),
                "formulas.delete_name" => json!({ "name": "TestRange" }),
                "sheet.select" => json!({ "name": st.sheets_order[0] }),
                "sheet.rename" => json!({ "oldName": "Sheet2", "newName": "Renamed2" }),
                "sheet.delete" => json!({ "name": "Renamed2" }),
                "review.pr_accept_cell" | "review.pr_reject_cell" => {
                    st.dispatch("review.pr_create_demo", json!({})).ok();
                    json!({ "sheet": "Budget", "addr": "B19" })
                }
                "data.goal_seek" => {
                    let mut gs = StudioState::new_demo();
                    let r = gs.dispatch("data.goal_seek", json!({ "targetCell": "C13", "targetValue": 6500.0, "changingCell": "C9" }));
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
        st.dispatch("cell.select", json!({ "row": 8, "col": 2 })).unwrap();
        st.dispatch("review.comment_add", json!({ "text": "Verified salary actual." })).unwrap();
        st.dispatch("view.freeze_top_row", json!({})).unwrap();
        let path = std::env::temp_dir()
            .join("cleargrid_studio_rt.xlsx")
            .to_string_lossy()
            .to_string();
        st.save_path(&path).unwrap();

        let mut st2 = StudioState::new_demo();
        st2.open_path(&path).unwrap();
        let snap = st2.snapshot();
        assert!(snap.sheets.iter().any(|s| s.name == "Budget"));
        assert_eq!(snap.freeze_rows, 1);
        assert!(snap.filter_range.is_some());
        assert!(!snap.comments.is_empty());
        assert!(!snap.cond_rules.is_empty());
        assert!(!snap.charts.is_empty());
        let c13 = snap.cells.iter().find(|c| c.addr == "C13").unwrap();
        assert_eq!(c13.raw, "=SUM(C9:C12)");
        assert_eq!(c13.display, "$6,395.00");
        assert!(c13.bold, "C13 bold should survive .xlsx round-trip");
        assert_eq!(c13.h_align, "right");
        assert_eq!(c13.num_fmt, "currency");

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn studio_xlsx_roundtrip_preserves_extended_ooxml_structures() {
        use engine_core::{parse_a1_ref, CellValue, DateSystem};
        use xlsx_io::{
            read_package, write_package, CellEntry, CellStyleSpec, ChartAnchor, ChartSeriesSpec,
            PackageKind, SheetChartSpec, SheetComment, SheetModel, WorkbookPackage, ZipLimits,
        };

        let mut sh = SheetModel::new("Data");
        let a1 = parse_a1_ref("A1").unwrap().coord;
        let b1 = parse_a1_ref("B1").unwrap().coord;
        let c1 = parse_a1_ref("C1").unwrap().coord;
        let d1 = parse_a1_ref("D1").unwrap().coord;
        let e1 = parse_a1_ref("E1").unwrap().coord;
        let f1 = parse_a1_ref("F1").unwrap().coord;
        let f2 = parse_a1_ref("F2").unwrap().coord;
        let a3 = parse_a1_ref("A3").unwrap().coord;

        sh.cells.insert(
            a1,
            CellEntry {
                value: CellValue::Text("Plain".into()),
                formula: None,
            },
        );
        sh.cells.insert(
            b1,
            CellEntry {
                value: CellValue::Text("Bold Tail".into()),
                formula: None,
            },
        );
        sh.rich_strings.insert(
            b1,
            "<si><r><rPr><b/></rPr><t>Bold</t></r><r><t xml:space=\"preserve\"> Tail</t></r></si>".into(),
        );
        sh.cells.insert(
            c1,
            CellEntry {
                value: CellValue::number(46_380.0),
                formula: None,
            },
        );
        sh.cells.insert(
            d1,
            CellEntry {
                value: CellValue::number(0.125),
                formula: None,
            },
        );
        sh.cells.insert(
            e1,
            CellEntry {
                value: CellValue::number(1_234.5),
                formula: None,
            },
        );
        sh.cells.insert(
            f1,
            CellEntry {
                value: CellValue::Text("Plain!".into()),
                formula: Some("A1&\"!\"".into()),
            },
        );
        sh.cells.insert(
            f2,
            CellEntry {
                value: CellValue::number(84.0),
                formula: None,
            },
        );
        sh.formula_xml
            .insert(f2, "<f t=\"shared\" si=\"0\"/>".into());
        sh.cells.insert(
            a3,
            CellEntry {
                value: CellValue::number(0.0),
                formula: Some("SUM(B1:B2)".into()),
            },
        );
        sh.formula_xml.insert(
            a3,
            "<f t=\"array\" ref=\"A3:A4\">SUM(B1:B2)</f>".into(),
        );
        let style = |fmt: &str| CellStyleSpec {
            num_fmt: fmt.into(),
            ..Default::default()
        };
        sh.cell_styles.insert(c1, style("mm-dd-yy"));
        sh.cell_styles.insert(d1, style("0.00%"));
        sh.cell_styles.insert(e1, style("0.000"));
        sh.row_heights.insert(1, 30.0);
        sh.sheet_protection_xml = Some("<sheetProtection sheet=\"1\" objects=\"1\"/>".into());
        sh.data_validations_xml = Some(
            "<dataValidations count=\"1\"><dataValidation type=\"list\" sqref=\"A1\"><formula1>\"Yes,No\"</formula1></dataValidation></dataValidations>".into(),
        );
        sh.hyperlinks_xml =
            Some("<hyperlinks><hyperlink ref=\"A1\" r:id=\"rId5\"/></hyperlinks>".into());
        sh.table_parts_xml = Some("<tableParts count=\"1\"><tablePart r:id=\"rId4\"/></tableParts>".into());
        sh.extra_sheet_xml.push(
            "<pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\"/>".into(),
        );
        sh.extra_sheet_xml.push(
            "<customWorksheetTag flag=\"yes\"><nested/></customWorksheetTag>".into(),
        );
        sh.extra_sheet_rels.push(
            "<Relationship Id=\"rId4\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/table\" Target=\"../tables/table1.xml\"/>".into(),
        );
        sh.extra_sheet_rels.push(
            "<Relationship Id=\"rId5\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"https://example.com\" TargetMode=\"External\"/>".into(),
        );
        sh.comments.push(SheetComment {
            cell: "B1".into(),
            author: "Reviewer".into(),
            text: "Check".into(),
        });
        use engine_core::{CellRange1, Col1, Row1};
        sh.charts.push(SheetChartSpec {
            title: "Two Series".into(),
            chart_type: 0,
            range: CellRange1::new(
                Row1::new(1).unwrap(),
                Col1::new(2).unwrap(),
                Row1::new(2).unwrap(),
                Col1::new(2).unwrap(),
            ),
            pos_x: 74.0,
            pos_y: 40.0,
            width: 400.0,
            height: 200.0,
        });
        sh.chart_series.insert(
            0,
            vec![
                ChartSeriesSpec {
                    title: "Plan".into(),
                    range: CellRange1::new(
                        Row1::new(1).unwrap(),
                        Col1::new(2).unwrap(),
                        Row1::new(2).unwrap(),
                        Col1::new(2).unwrap(),
                    ),
                },
                ChartSeriesSpec {
                    title: "Actual".into(),
                    range: CellRange1::new(
                        Row1::new(1).unwrap(),
                        Col1::new(3).unwrap(),
                        Row1::new(2).unwrap(),
                        Col1::new(3).unwrap(),
                    ),
                },
            ],
        );
        sh.chart_anchors.insert(0, ChartAnchor::OneCell);
        sh.charts.push(SheetChartSpec {
            title: "Absolute".into(),
            chart_type: 1,
            range: CellRange1::new(
                Row1::new(1).unwrap(),
                Col1::new(2).unwrap(),
                Row1::new(2).unwrap(),
                Col1::new(2).unwrap(),
            ),
            pos_x: 200.0,
            pos_y: 100.0,
            width: 300.0,
            height: 160.0,
        });
        sh.chart_anchors.insert(1, ChartAnchor::Absolute);

        let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
        pkg.sheets.push(sh);
        pkg.extra_content_types.push(
            "<Override PartName=\"/xl/tables/table1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml\"/>".into(),
        );
        pkg.extra_content_types.push(
            "<Override PartName=\"/xl/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/>".into(),
        );
        pkg.extra_workbook_rels.push(
            "<Relationship Id=\"rIdTheme\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"theme/theme1.xml\"/>".into(),
        );
        pkg.extra_workbook_xml
            .push("<customWorkbookTag foo=\"bar\"/>".into());
        pkg.passthrough_parts.insert(
            "xl/tables/table1.xml".into(),
            b"<table xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" id=\"1\" name=\"Table1\" displayName=\"Table1\" ref=\"A1:B2\"/>".to_vec(),
        );
        pkg.passthrough_parts.insert(
            "xl/theme/theme1.xml".into(),
            b"<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"Office\"/>".to_vec(),
        );

        let src = std::env::temp_dir().join("cleargrid_studio_ext_rt_in.xlsx");
        let dst = std::env::temp_dir().join("cleargrid_studio_ext_rt_out.xlsx");
        std::fs::write(&src, write_package(&pkg).unwrap()).unwrap();

        let mut st = StudioState::new_demo();
        st.open_path(&src.to_string_lossy()).unwrap();
        st.save_path(&dst.to_string_lossy()).unwrap();

        let out = read_package(&std::fs::read(&dst).unwrap(), &ZipLimits::default()).unwrap();
        let r = &out.sheets[0];
        assert_eq!(r.name, "Data");
        assert_eq!(r.get_value(a1), CellValue::Text("Plain".into()));
        assert_eq!(r.get_value(b1), CellValue::Text("Bold Tail".into()));
        assert!(r
            .rich_strings
            .get(&b1)
            .unwrap_or(&String::new())
            .contains("<rPr><b/></rPr>"));
        assert_eq!(r.cell_styles[&c1].num_fmt, "mm-dd-yy");
        assert_eq!(r.cell_styles[&d1].num_fmt, "0.00%");
        assert_eq!(r.cell_styles[&e1].num_fmt, "0.000");
        assert_eq!(r.row_heights.get(&1), Some(&30.0));
        assert!(r
            .sheet_protection_xml
            .as_deref()
            .unwrap_or("")
            .contains("sheetProtection"));
        assert!(r
            .data_validations_xml
            .as_deref()
            .unwrap_or("")
            .contains("dataValidation"));
        assert!(r.hyperlinks_xml.as_deref().unwrap_or("").contains("hyperlink"));
        assert!(r.table_parts_xml.as_deref().unwrap_or("").contains("tableParts"));
        assert!(r.extra_sheet_xml.iter().any(|x| x.contains("pageMargins")));
        assert!(r
            .extra_sheet_xml
            .iter()
            .any(|x| x.contains("customWorksheetTag")));
        assert!(r
            .extra_sheet_rels
            .iter()
            .any(|x| x.contains("relationships/table")));
        assert!(r
            .extra_sheet_rels
            .iter()
            .any(|x| x.contains("relationships/hyperlink")));
        assert_eq!(r.comments.len(), 1);
        assert_eq!(r.comments[0].cell, "B1");
        assert_eq!(r.comments[0].text, "Check");
        assert!(r
            .formula_xml
            .get(&f2)
            .unwrap_or(&String::new())
            .contains("t=\"shared\""));
        assert!(r
            .formula_xml
            .get(&a3)
            .unwrap_or(&String::new())
            .contains("t=\"array\""));
        assert_eq!(r.chart_series[&0].len(), 2);
        assert_eq!(r.chart_series[&0][1].title, "Actual");
        assert_eq!(r.chart_anchors.get(&0), Some(&ChartAnchor::OneCell));
        assert_eq!(r.chart_anchors.get(&1), Some(&ChartAnchor::Absolute));
        assert!(out
            .extra_content_types
            .iter()
            .any(|ct| ct.contains("/xl/tables/table1.xml")));
        assert!(out
            .extra_workbook_rels
            .iter()
            .any(|rel| rel.contains("relationships/theme")));
        assert!(out
            .extra_workbook_xml
            .iter()
            .any(|x| x.contains("customWorkbookTag")));
        assert!(out.passthrough_parts.contains_key("xl/tables/table1.xml"));
        assert!(out.passthrough_parts.contains_key("xl/theme/theme1.xml"));

        // A fresh blank workbook must not inherit package preservation state.
        let fresh_path = std::env::temp_dir().join("cleargrid_studio_ext_rt_fresh.xlsx");
        st.dispatch("file.new_blank", json!({})).unwrap();
        st.save_path(&fresh_path.to_string_lossy()).unwrap();
        let fresh =
            read_package(&std::fs::read(&fresh_path).unwrap(), &ZipLimits::default()).unwrap();
        assert!(fresh.passthrough_parts.is_empty());
        assert!(!fresh
            .extra_content_types
            .iter()
            .any(|ct| ct.contains("/xl/tables/table1.xml") || ct.contains("/xl/theme/theme1.xml")));
        assert!(fresh.extra_workbook_rels.is_empty());
        assert!(fresh.extra_workbook_xml.is_empty());
        assert!(fresh.sheets[0].data_validations_xml.is_none());
        assert!(fresh.sheets[0].table_parts_xml.is_none());
        let _ = std::fs::remove_file(&fresh_path);

        let _ = std::fs::remove_file(&src);
        let _ = std::fs::remove_file(&dst);
    }

    #[test]
    #[ignore = "invoked by scripts/parity_harness/run_parity.py with CLEARGRID_RT_IN/OUT"]
    fn roundtrip_xlsx_for_excel_com_check() {
        let input = std::env::var("CLEARGRID_RT_IN").expect("CLEARGRID_RT_IN");
        let output = std::env::var("CLEARGRID_RT_OUT").expect("CLEARGRID_RT_OUT");
        let mut st = StudioState::new_demo();
        st.open_path(&input).expect("open input xlsx");
        st.save_path(&output).expect("save round-tripped xlsx");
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
        st.dispatch("cell.select", json!({ "row": 8, "col": 1 })).unwrap();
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
        let b9 = st2.snapshot().cells.into_iter().find(|c| c.addr == "B9").unwrap();
        assert!(b9.underline, "underline should survive .xlsx round-trip");
        assert!(b9.strikethrough, "strikethrough should survive .xlsx round-trip");
        assert_eq!(b9.border, "all", "border should survive .xlsx round-trip");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn empty_styled_cells_preserve_borders_underline_strike_and_fill_on_roundtrip() {
        let mut st = StudioState::new_demo();
        st.dispatch("file.new_blank", json!({})).unwrap();
        // Style empty cells (no raw_cells value set anywhere in B2:D4)
        st.dispatch("cell.select", json!({ "row": 1, "col": 1 })).unwrap();
        st.dispatch("home.underline", json!({})).unwrap();
        st.dispatch("home.strike", json!({})).unwrap();
        st.dispatch("home.bg_color", json!({ "color": "#FEF08A" })).unwrap();
        st.dispatch("cell.select", json!({ "row": 1, "col": 1, "rowEnd": 3, "colEnd": 3 })).unwrap();
        st.dispatch("home.border", json!({ "style": "outside" })).unwrap();

        let path = std::env::temp_dir()
            .join("cleargrid_studio_empty_styled_rt.xlsx")
            .to_string_lossy()
            .to_string();
        st.save_path(&path).unwrap();

        let mut st2 = StudioState::new_demo();
        st2.open_path(&path).unwrap();
        let snap = st2.snapshot();
        let cell = |addr: &str| snap.cells.iter().find(|c| c.addr == addr);

        let b2 = cell("B2").expect("empty styled B2 must survive .xlsx round-trip");
        assert!(b2.raw.is_empty());
        assert!(b2.underline, "B2 underline must survive");
        assert!(b2.strikethrough, "B2 strikethrough must survive");
        assert_eq!(b2.bg_color, "#FEF08A", "B2 fill must survive");
        assert_eq!(b2.border, "e:tl", "B2 outside corner border must survive");

        let c2 = cell("C2").expect("empty styled C2 must survive");
        assert!(c2.raw.is_empty());
        assert_eq!(c2.border, "top");

        let d4 = cell("D4").expect("empty styled D4 must survive");
        assert!(d4.raw.is_empty());
        assert_eq!(d4.border, "e:rb");

        assert!(cell("C3").map(|c| c.border.as_str()).unwrap_or("none") == "none");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn outside_border_sets_all_four_outer_edges_and_round_trips() {
        let mut st = StudioState::new_demo();
        st.dispatch("file.new_blank", json!({})).unwrap();
        // Put non-empty values in B2:D4 so border cells round-trip through .xlsx
        for r in 1..=3u32 {
            for c in 1..=3u32 {
                st.dispatch("cell.set", json!({ "row": r, "col": c, "value": "1" })).unwrap();
            }
        }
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

    #[test]
    fn no_border_clears_shared_neighbor_edges() {
        let mut st = StudioState::new_demo();
        st.dispatch("file.new_blank", json!({})).unwrap();
        let border_of = |st: &StudioState, addr: &str| {
            st.snapshot()
                .cells
                .into_iter()
                .find(|c| c.addr == addr)
                .map(|c| c.border)
                .unwrap_or_else(|| "none".to_owned())
        };
        // Clear any demo borders in A1:E5 first
        st.dispatch("cell.select", json!({ "row": 0, "col": 0, "rowEnd": 4, "colEnd": 4 })).unwrap();
        st.dispatch("home.border", json!({ "style": "none" })).unwrap();

        // Apply all borders to 3x3 block B2:D4
        st.dispatch("cell.select", json!({ "row": 1, "col": 1, "rowEnd": 3, "colEnd": 3 })).unwrap();
        st.dispatch("home.border", json!({ "style": "all" })).unwrap();
        assert_eq!(border_of(&st, "B2"), "all");
        assert_eq!(border_of(&st, "D2"), "all");
        assert_eq!(border_of(&st, "B4"), "all");

        // Clear 2x2 sub-block B2:C3 -> must clear shared left edge on D2, D3 and shared top edge on B4, C4
        st.dispatch("cell.select", json!({ "row": 1, "col": 1, "rowEnd": 2, "colEnd": 2 })).unwrap();
        st.dispatch("home.border", json!({ "style": "none" })).unwrap();
        assert_eq!(border_of(&st, "B2"), "none");
        assert_eq!(border_of(&st, "C3"), "none");
        // D2/D3 must lose 'l' (remain t,r,b)
        assert_eq!(border_of(&st, "D2"), "e:trb", "D2 shared left edge must be cleared");
        assert_eq!(border_of(&st, "D3"), "e:trb", "D3 shared left edge must be cleared");
        // B4/C4 must lose 't' (remain r,b,l)
        assert_eq!(border_of(&st, "B4"), "e:rbl", "B4 shared top edge must be cleared");
        assert_eq!(border_of(&st, "C4"), "e:rbl", "C4 shared top edge must be cleared");
        // D4 is untouched
        assert_eq!(border_of(&st, "D4"), "all");

        // Also verify reverse neighbor: right edge on A1 cleared when B1 clears none
        st.dispatch("cell.select", json!({ "row": 0, "col": 0 })).unwrap();
        st.dispatch("home.border", json!({ "style": "right" })).unwrap();
        assert_eq!(border_of(&st, "A1"), "right");
        st.dispatch("cell.select", json!({ "row": 0, "col": 1 })).unwrap();
        st.dispatch("home.border", json!({ "style": "none" })).unwrap();
        assert_eq!(border_of(&st, "A1"), "none", "A1 shared right edge must be cleared when B1 clears none");
    }

    #[test]
    fn thick_box_and_extended_border_styles_round_trip() {
        let mut st = StudioState::new_demo();
        st.dispatch("file.new_blank", json!({})).unwrap();
        let border_of = |st: &StudioState, addr: &str| {
            st.snapshot()
                .cells
                .into_iter()
                .find(|c| c.addr == addr)
                .map(|c| c.border)
                .unwrap_or_else(|| "none".to_owned())
        };
        for r in 5..=7u32 {
            for c in 1..=3u32 {
                st.dispatch("cell.set", json!({ "row": r, "col": c, "value": "1" })).unwrap();
            }
        }
        st.dispatch("cell.select", json!({ "row": 5, "col": 1, "rowEnd": 7, "colEnd": 3 })).unwrap();
        st.dispatch("home.border", json!({ "style": "none" })).unwrap();
        st.dispatch("home.border", json!({ "style": "thick_box" })).unwrap();
        assert_eq!(border_of(&st, "B6"), "e:TL", "thick_box top-left must use medium(2) edges");
        assert_eq!(border_of(&st, "D8"), "e:RB", "thick_box bottom-right must use medium(2) edges");
        assert_eq!(border_of(&st, "C7"), "none");

        // Extended style + custom color on single populated cell F2
        st.dispatch("cell.select", json!({ "row": 1, "col": 5 })).unwrap();
        st.dispatch("cell.set", json!({ "row": 1, "col": 5, "value": "Dashed" })).unwrap();
        st.dispatch("home.border", json!({ "style": "all", "lineStyle": "dashed", "color": "#DC2626" })).unwrap();
        assert_eq!(border_of(&st, "F2"), "x:t=dashed@#DC2626;r=dashed@#DC2626;b=dashed@#DC2626;l=dashed@#DC2626");

        let path = std::env::temp_dir()
            .join("cleargrid_studio_ext_borders_rt.xlsx")
            .to_string_lossy()
            .to_string();
        st.save_path(&path).unwrap();
        let mut st2 = StudioState::new_demo();
        st2.open_path(&path).unwrap();
        assert_eq!(border_of(&st2, "B6"), "e:TL");
        assert_eq!(border_of(&st2, "F2"), "x:t=dashed@#DC2626;r=dashed@#DC2626;b=dashed@#DC2626;l=dashed@#DC2626");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn erase_border_edge_clears_shared_neighbor() {
        let mut st = StudioState::new_demo();
        st.dispatch("file.new_blank", json!({})).unwrap();
        let border_of = |st: &StudioState, addr: &str| {
            st.snapshot()
                .cells
                .into_iter()
                .find(|c| c.addr == addr)
                .map(|c| c.border)
                .unwrap_or_else(|| "none".to_owned())
        };
        st.dispatch("cell.select", json!({ "row": 9, "col": 1, "rowEnd": 9, "colEnd": 2 })).unwrap();
        st.dispatch("home.border", json!({ "style": "none" })).unwrap();
        st.dispatch("home.border", json!({ "style": "all" })).unwrap();
        st.dispatch("home.border_edge", json!({ "row": 9, "col": 1, "edge": "r", "erase": true })).unwrap();
        assert_eq!(border_of(&st, "B10"), "e:tbl", "erasing B10 right edge must remove r");
        assert_eq!(border_of(&st, "C10"), "e:trb", "erasing B10 right edge must also remove C10 left edge");
    }

    #[test]
    fn undo_redo_restores_border_clear_fill_row_height_and_merge() {
        let mut st = StudioState::new_demo();
        st.dispatch("file.new_blank", json!({})).unwrap();
        let cell_of = |st: &StudioState, addr: &str| {
            st.snapshot().cells.into_iter().find(|c| c.addr == addr)
        };
        assert!(!st.snapshot().can_undo, "initial undo stack must be empty");

        // 1. Border clear + Undo
        st.dispatch("cell.select", json!({ "row": 1, "col": 1, "rowEnd": 2, "colEnd": 2 })).unwrap();
        st.dispatch("home.border", json!({ "style": "all" })).unwrap();
        assert_eq!(cell_of(&st, "B2").unwrap().border, "all");
        st.dispatch("cell.select", json!({ "row": 1, "col": 1 })).unwrap();
        st.dispatch("home.border", json!({ "style": "none" })).unwrap();
        assert_eq!(cell_of(&st, "B2").unwrap().border, "none");
        assert_eq!(cell_of(&st, "C2").unwrap().border, "e:trb");
        st.dispatch("home.undo", json!({})).unwrap();
        assert_eq!(cell_of(&st, "B2").unwrap().border, "all");
        assert_eq!(cell_of(&st, "C2").unwrap().border, "all");

        // 2. Fill color + Undo
        st.dispatch("home.bg_color", json!({ "color": "#FEF08A" })).unwrap();
        assert_eq!(cell_of(&st, "B2").unwrap().bg_color, "#FEF08A");
        st.dispatch("home.undo", json!({})).unwrap();
        assert_eq!(cell_of(&st, "B2").unwrap().bg_color, "");

        // 3. Row height + Undo
        let prev_h = st.snapshot().row_heights.get(&1).copied().unwrap_or(20);
        st.dispatch("home.set_row_height", json!({ "row": 1, "height": 48 })).unwrap();
        assert_eq!(st.snapshot().row_heights.get(&1).copied(), Some(48));
        st.dispatch("home.undo", json!({})).unwrap();
        assert_eq!(st.snapshot().row_heights.get(&1).copied().unwrap_or(20), prev_h);

        // 4. Merge + Undo
        st.dispatch("cell.select", json!({ "row": 12, "col": 1, "rowEnd": 12, "colEnd": 3 })).unwrap();
        st.dispatch("home.merge", json!({ "mode": "merge_center" })).unwrap();
        assert_eq!(cell_of(&st, "B13").unwrap().merged_span, Some((1, 3)));
        st.dispatch("home.undo", json!({})).unwrap();
        assert!(cell_of(&st, "B13").and_then(|c| c.merged_span).is_none());
        assert!(st.snapshot().can_redo, "redo stack must be active after undo");
    }

    #[test]
    fn freeze_top_row_and_first_col_are_mutually_exclusive() {
        let mut st = StudioState::new_demo();
        st.dispatch("view.freeze_top_row", json!({})).unwrap();
        let s1 = st.snapshot();
        assert_eq!((s1.freeze_rows, s1.freeze_cols), (1, 0));

        st.dispatch("view.freeze_first_col", json!({})).unwrap();
        let s2 = st.snapshot();
        assert_eq!((s2.freeze_rows, s2.freeze_cols), (0, 1), "freeze_first_col must clear freeze_rows");

        st.dispatch("view.freeze_top_row", json!({})).unwrap();
        let s3 = st.snapshot();
        assert_eq!((s3.freeze_rows, s3.freeze_cols), (1, 0), "freeze_top_row must clear freeze_cols");

        st.dispatch("view.unfreeze", json!({})).unwrap();
        let s4 = st.snapshot();
        assert_eq!((s4.freeze_rows, s4.freeze_cols), (0, 0));
    }

    #[test]
    fn number_formats_accounting_long_date_fraction_text() {
        use crate::studio_helpers::format_number_value;
        assert_eq!(format_number_value(1234.5, "accounting", ""), "$ 1,234.50");
        assert_eq!(format_number_value(-50.0, "accounting", ""), "$ (50.00)");
        assert_eq!(format_number_value(0.0, "accounting", ""), "$ -");
        assert_eq!(format_number_value(1.5, "fraction", ""), "1 1/2");
        assert_eq!(format_number_value(0.25, "fraction", ""), "1/4");
        assert_eq!(format_number_value(42.0, "text", ""), "42");
        assert_eq!(format_number_value(45658.0, "long_date", ""), "Wednesday, January 1, 2025");
        assert_eq!(format_number_value(87555.0, "custom", "$#,##0"), "$87,555");
        assert_eq!(format_number_value(-120.0, "custom", "$#,##0"), "-$120");
        assert_eq!(format_number_value(-120.0, "custom", "$#,##0;($#,##0)"), "($120)");
        assert_eq!(format_number_value(1.0215260763, "custom", "0.0%"), "102.2%");
        assert_eq!(format_number_value(0.805, "custom", "0.0%"), "80.5%");
        assert_eq!(format_number_value(-0.805, "custom", "0.0%"), "-80.5%");

        // Regression #12: Date1904 serial formatting.
        use crate::studio_helpers::format_number_value_with_date_system;
        assert_eq!(format_number_value_with_date_system(0.0, "m/d/yyyy", "", true), "1/1/1904");
        assert_eq!(format_number_value_with_date_system(43830.0, "m/d/yyyy", "", true), "1/1/2024");
        assert_eq!(format_number_value_with_date_system(0.0, "date", "", true), "1-Jan-04");
        assert_eq!(format_number_value_with_date_system(43830.0, "date", "", true), "1-Jan-24");

        // Regression #13: Lotus 1900 fictitious leap day serial 60.
        assert_eq!(format_number_value_with_date_system(60.0, "date", "", false), "29-Feb-00");

        // Regression #14 & #15: multi-section neg/zero formatting and locale currency codes.
        assert_eq!(format_number_value(-1234.5, "custom", "#,##0.00;(#,##0.00);-"), "(1,234.50)");
        assert_eq!(format_number_value(0.0, "custom", "#,##0.00;(#,##0.00);-"), "-");
        assert_eq!(format_number_value(1234.5, "custom", "[$€-407]#,##0.00"), "€1,234.50");

        // Issue #13: Excel half-away-from-zero rounding (never banker's rounding).
        assert_eq!(format_number_value(120.5, "custom", "$#,##0"), "$121");
        assert_eq!(format_number_value(-120.5, "custom", "$#,##0"), "-$121");
        assert_eq!(format_number_value(-120.5, "custom", "$#,##0;($#,##0)"), "($121)");
        assert_eq!(format_number_value(0.0125, "custom", "0.0%"), "1.3%");
        assert_eq!(format_number_value(-0.0125, "custom", "0.0%"), "-1.3%");
        assert_eq!(crate::studio_helpers::format_thousands(120.5, 0), "121");
        assert_eq!(crate::studio_helpers::format_thousands(-120.5, 0), "-121");
    }

    #[test]
    fn structural_shift_updates_filters_freeze_and_named_ranges() {
        let mut st = StudioState::new_demo();
        st.dispatch("file.new_blank", json!({})).unwrap();
        let sh = st.active_sheet.clone();
        {
            let ex = st.extras.get_mut(&sh).unwrap();
            ex.freeze_rows = 2;
            ex.freeze_cols = 3;
            ex.filter_hidden.insert(2, ["x".to_owned()].into_iter().collect());
            ex.filter_conditions.insert(
                2,
                crate::dto::FilterConditionDto {
                    op: "gt".to_owned(),
                    value: "10".to_owned(),
                    value2: String::new(),
                },
            );
        }
        st.named_ranges.push(crate::dto::NamedRangeDto {
            name: "MyRange".to_owned(),
            refers_to: format!("{sh}!$C$2:$C$5"),
        });
        st.pkg_defined_names.push(engine_core::NamedRange {
            name: "SheetLocal".to_owned(),
            refers_to: "$C$2:$C$5".to_owned(),
            scope_sheet: Some(0),
        });

        st.dispatch("home.insert_col", json!({ "col": 1 })).unwrap();
        let ex = st.active_extra();
        assert_eq!(ex.freeze_cols, 4);
        assert!(!ex.filter_hidden.contains_key(&2));
        assert!(ex.filter_hidden.contains_key(&3));
        assert!(!ex.filter_conditions.contains_key(&2));
        assert!(ex.filter_conditions.contains_key(&3));
        assert_eq!(st.named_ranges[0].refers_to, format!("{sh}!$D$2:$D$5"));
        assert_eq!(st.pkg_defined_names[0].refers_to, "$D$2:$D$5");

        st.dispatch("home.insert_row", json!({ "row": 0 })).unwrap();
        assert_eq!(st.active_extra().freeze_rows, 3);
        assert_eq!(st.named_ranges[0].refers_to, format!("{sh}!$D$3:$D$6"));
        assert_eq!(st.pkg_defined_names[0].refers_to, "$D$3:$D$6");

        st.dispatch("home.delete_col", json!({ "col": 1 })).unwrap();
        assert_eq!(st.active_extra().freeze_cols, 3);
        assert!(st.active_extra().filter_hidden.contains_key(&2));
        assert!(st.active_extra().filter_conditions.contains_key(&2));
        assert_eq!(st.named_ranges[0].refers_to, format!("{sh}!$C$3:$C$6"));
        assert_eq!(st.pkg_defined_names[0].refers_to, "$C$3:$C$6");

        st.dispatch("home.delete_row", json!({ "row": 0 })).unwrap();
        assert_eq!(st.active_extra().freeze_rows, 2);
        assert_eq!(st.named_ranges[0].refers_to, format!("{sh}!$C$2:$C$5"));
        assert_eq!(st.pkg_defined_names[0].refers_to, "$C$2:$C$5");
    }

    #[test]
    fn studio_empty_cell_ref_and_huge_merge_guards() {
        // Regression #11: empty cell reference evaluates to 0 consistently with calc-graph.
        let mut st = StudioState::new_demo();
        st.dispatch("file.new_blank", json!({})).unwrap();
        let sh = st.active_sheet.clone();
        st.extras.get_mut(&sh).unwrap().raw_cells.insert((0, 0), "=Z99".to_owned());
        st.recalc_all();
        assert_eq!(
            st.calc_cache.get(&sh).and_then(|m| m.get(&(0, 0))),
            Some(&engine_core::CellValue::Number(0.0))
        );

        // Full-sheet merge (A1:XFD1048576) is preserved safely as bounds without expanding cells / OOM.
        let mut pkg = xlsx_io::WorkbookPackage::new(
            xlsx_io::PackageKind::Xlsx,
            engine_core::DateSystem::Date1900,
        );
        let mut sheet = xlsx_io::SheetModel::new("Big");
        sheet.merges.push("A1:XFD1048576".to_owned());
        pkg.sheets.push(sheet);
        st.from_workbook_package(&pkg);
        assert_eq!(st.extras.get("Big").unwrap().merged, vec![(0, 0, 1_048_575, 16_383)]);
    }

    #[test]
    fn integer_currency_and_one_decimal_percent_round_trip_xlsx() {
        use engine_core::{parse_a1_ref, CellValue, DateSystem};
        use xlsx_io::{
            read_package, write_package, CellEntry, CellStyleSpec, PackageKind, SheetModel,
            WorkbookPackage, ZipLimits,
        };

        let mut sh = SheetModel::new("Formats");
        let cases = [
            ("A1", 87_555.0, "$#,##0", "$87,555"),
            ("A2", -120.0, "$#,##0;($#,##0)", "($120)"),
            ("A3", 1.021_526_076_3, "0.0%", "102.2%"),
        ];
        for (addr, value, fmt, _) in cases {
            let coord = parse_a1_ref(addr).unwrap().coord;
            sh.cells.insert(
                coord,
                CellEntry {
                    value: CellValue::number(value),
                    formula: None,
                },
            );
            let style = CellStyleSpec {
                num_fmt: fmt.into(),
                ..Default::default()
            };
            sh.cell_styles.insert(coord, style);
        }
        let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
        pkg.sheets.push(sh);
        let src = std::env::temp_dir().join("cleargrid_studio_formats_rt_in.xlsx");
        let dst = std::env::temp_dir().join("cleargrid_studio_formats_rt_out.xlsx");
        std::fs::write(&src, write_package(&pkg).unwrap()).unwrap();

        let mut st = StudioState::new_demo();
        st.open_path(&src.to_string_lossy()).unwrap();
        st.recalc_all();
        let snap = st.snapshot();
        for (addr, _, fmt, display) in cases {
            let cell = snap.cells.iter().find(|c| c.addr == addr).unwrap();
            assert_eq!(cell.display, display);
            assert_eq!(cell.custom_fmt, fmt);
        }
        st.save_path(&dst.to_string_lossy()).unwrap();

        let out = read_package(&std::fs::read(&dst).unwrap(), &ZipLimits::default()).unwrap();
        for (addr, _, fmt, _) in cases {
            let coord = parse_a1_ref(addr).unwrap().coord;
            assert_eq!(out.sheets[0].cell_styles[&coord].num_fmt, fmt);
        }
        let _ = std::fs::remove_file(&src);
        let _ = std::fs::remove_file(&dst);
    }

    #[test]
    fn chart_range_preserves_headers_and_categories_on_xlsx_import() {
        use engine_core::{parse_a1_ref, CellRange1, CellValue, Col1, DateSystem, Row1};
        use xlsx_io::{
            PackageKind, SheetChartSpec, SheetModel, WorkbookPackage,
        };

        let mut sh = SheetModel::new("Summary");
        sh.set_cell(parse_a1_ref("A6").unwrap().coord, CellValue::Text("Line".into()), None);
        sh.set_cell(parse_a1_ref("B6").unwrap().coord, CellValue::Text("Q1 Actual".into()), None);
        sh.set_cell(parse_a1_ref("C6").unwrap().coord, CellValue::Text("Q2 Actual".into()), None);
        sh.set_cell(parse_a1_ref("A7").unwrap().coord, CellValue::Text("Core NA".into()), None);
        sh.set_cell(parse_a1_ref("B7").unwrap().coord, CellValue::Number(100.0), None);
        sh.set_cell(parse_a1_ref("C7").unwrap().coord, CellValue::Number(120.0), None);
        sh.set_cell(parse_a1_ref("A8").unwrap().coord, CellValue::Text("Core EU".into()), None);
        sh.set_cell(parse_a1_ref("B8").unwrap().coord, CellValue::Number(80.0), None);
        sh.set_cell(parse_a1_ref("C8").unwrap().coord, CellValue::Number(95.0), None);
        // SheetChartSpec stores typed 1-based Excel coordinates ($A$6:$C$8).
        sh.charts.push(SheetChartSpec {
            title: "Quarterly Revenue".into(),
            chart_type: 0,
            range: CellRange1::new(
                Row1::new(6).unwrap(),
                Col1::new(1).unwrap(),
                Row1::new(8).unwrap(),
                Col1::new(3).unwrap(),
            ),
            pos_x: 10.0,
            pos_y: 200.0,
            width: 400.0,
            height: 200.0,
        });

        let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
        pkg.sheets.push(sh);
        let mut st = StudioState::new_demo();
        st.from_workbook_package(&pkg);
        st.recalc_all();
        let snap = st.snapshot();
        assert_eq!(snap.charts.len(), 1);
        let ch = &snap.charts[0];
        assert_eq!(ch.range, "A6:C8");
        assert_eq!(ch.labels, vec!["Core NA", "Core EU"]);
        let names: Vec<&str> = ch.series.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["Q1 Actual", "Q2 Actual"]);
    }

    #[test]
    fn autofilter_type_aware_conditions_clear_and_undo() {
        let mut st = StudioState::new_demo();
        let snap0 = st.snapshot();
        let cat_col = snap0.filter_columns.iter().find(|f| f.col == 0).unwrap();
        let plan_col = snap0.filter_columns.iter().find(|f| f.col == 1).unwrap();
        assert_eq!(cat_col.data_type, "text");
        assert_eq!(plan_col.data_type, "number");
        assert!(!cat_col.active);
        assert!(!plan_col.active);

        // Text filter: contains "gro"
        st.dispatch("data.filter_apply", json!({
            "col": 0,
            "condition": { "op": "contains", "value": "gro", "value2": "" }
        })).unwrap();
        let snap1 = st.snapshot();
        assert!(snap1.filter_columns.iter().find(|f| f.col == 0).unwrap().active);
        // "Groceries" (row index 18) matches; "Housing" (row index 16) is hidden
        assert!(!snap1.hidden_rows.contains(&18));
        assert!(snap1.hidden_rows.contains(&16));

        // Clear filter restores all rows
        st.dispatch("data.filter_clear", json!({ "col": 0 })).unwrap();
        let snap2 = st.snapshot();
        assert!(!snap2.filter_columns.iter().find(|f| f.col == 0).unwrap().active);
        assert!(snap2.hidden_rows.is_empty());

        // Undo brings back the filter
        st.dispatch("home.undo", json!({})).unwrap();
        let snap3 = st.snapshot();
        assert!(snap3.filter_columns.iter().find(|f| f.col == 0).unwrap().active);
        assert!(snap3.hidden_rows.contains(&16));

        // Number filter: >= 600
        st.dispatch("data.filter_clear", json!({})).unwrap();
        st.dispatch("data.filter_apply", json!({
            "col": 1,
            "condition": { "op": "gte", "value": "600", "value2": "" }
        })).unwrap();
        let snap4 = st.snapshot();
        assert!(snap4.filter_columns.iter().find(|f| f.col == 1).unwrap().active);
        assert!(!snap4.hidden_rows.contains(&16)); // Housing 1600
        assert!(snap4.hidden_rows.contains(&17)); // Utilities 240

        // Undo clears numeric filter
        st.dispatch("home.undo", json!({})).unwrap();
        assert!(st.snapshot().hidden_rows.is_empty());
    }

    #[test]
    fn data_validation_reject_clear_all_undo_and_xlsx_roundtrip() {
        let mut st = StudioState::new_demo();
        st.dispatch("cell.select", json!({ "row": 1, "col": 5, "rowEnd": 3, "colEnd": 5 })).unwrap();
        st.dispatch("data.validation_set", json!({
            "kind": "list",
            "formula1": "Approved,Pending,Review",
            "showDropdown": true,
            "errorMessage": "Pick a valid status"
        })).unwrap();

        // Valid value succeeds
        let ok_res = st.dispatch("cell.set", json!({ "row": 1, "col": 5, "value": "Approved" })).unwrap();
        assert!(ok_res.ok);

        // Invalid value returns structured validationError without mutating cell
        let bad_res = st.dispatch("cell.set", json!({ "row": 1, "col": 5, "value": "Invalid" })).unwrap();
        assert!(!bad_res.ok);
        assert_eq!(
            bad_res.data.as_ref().and_then(|d| d.pointer("/validationError/previous")).and_then(|v| v.as_str()),
            Some("Approved")
        );
        assert_eq!(st.active_extra().raw_cells.get(&(1, 5)).map(String::as_str), Some("Approved"));

        // Whole number rule rejects floats
        st.dispatch("cell.select", json!({ "row": 1, "col": 6 })).unwrap();
        st.dispatch("data.validation_set", json!({
            "kind": "whole",
            "operator": "between",
            "formula1": "1",
            "formula2": "10"
        })).unwrap();
        assert!(!st.dispatch("cell.set", json!({ "row": 1, "col": 6, "value": "3.5" })).unwrap().ok);
        assert!(st.dispatch("cell.set", json!({ "row": 1, "col": 6, "value": "7" })).unwrap().ok);

        // XLSX round-trip preserves DV rules
        let path = std::env::temp_dir().join("cleargrid_studio_dv_rt.xlsx").to_string_lossy().to_string();
        st.save_path(&path).unwrap();
        let mut st2 = StudioState::new_demo();
        st2.open_path(&path).unwrap();
        assert_eq!(st2.snapshot().data_validations.len(), 2);
        let _ = std::fs::remove_file(&path);

        // Clear All removes rule and arrow; Undo restores both
        st.dispatch("cell.select", json!({ "row": 1, "col": 5 })).unwrap();
        st.dispatch("home.clear_all", json!({})).unwrap();
        assert!(st.dispatch("cell.set", json!({ "row": 1, "col": 5, "value": "Anything" })).unwrap().ok);
        // Undo the "Anything" edit, then undo clear_all -> DV rule & restriction return!
        st.dispatch("home.undo", json!({})).unwrap();
        st.dispatch("home.undo", json!({})).unwrap();
        assert!(!st.dispatch("cell.set", json!({ "row": 1, "col": 5, "value": "Anything" })).unwrap().ok);
    }

    #[test]
    fn paste_special_transpose_values_operation_and_single_cell_fill() {
        let mut st = StudioState::new_demo();
        st.dispatch("file.new_blank", json!({})).unwrap();
        // Set 2x2 block with formula at A11:B12
        st.dispatch("cell.set", json!({ "row": 10, "col": 0, "value": "10" })).unwrap();
        st.dispatch("cell.set", json!({ "row": 10, "col": 1, "value": "20" })).unwrap();
        st.dispatch("cell.set", json!({ "row": 11, "col": 0, "value": "30" })).unwrap();
        st.dispatch("cell.set", json!({ "row": 11, "col": 1, "value": "=A11+B11" })).unwrap();

        // Transpose into D11:E12
        st.dispatch("cell.select", json!({ "row": 10, "col": 0, "rowEnd": 11, "colEnd": 1 })).unwrap();
        st.dispatch("home.copy", json!({})).unwrap();
        st.dispatch("cell.select", json!({ "row": 10, "col": 3 })).unwrap();
        st.dispatch("home.paste_transpose", json!({})).unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(10, 4)).map(String::as_str), Some("30"));
        assert_eq!(st.active_extra().raw_cells.get(&(11, 3)).map(String::as_str), Some("20"));

        // Values only + Add operation
        st.dispatch("cell.select", json!({ "row": 11, "col": 1 })).unwrap();
        st.dispatch("home.copy", json!({})).unwrap();
        st.dispatch("cell.set", json!({ "row": 14, "col": 0, "value": "5" })).unwrap();
        st.dispatch("cell.select", json!({ "row": 14, "col": 0 })).unwrap();
        st.dispatch("home.paste_values", json!({})).unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(14, 0)).map(String::as_str), Some("30"));

        st.dispatch("cell.set", json!({ "row": 14, "col": 1, "value": "100" })).unwrap();
        st.dispatch("cell.select", json!({ "row": 14, "col": 1 })).unwrap();
        st.dispatch("home.paste", json!({ "mode": "values", "operation": "add" })).unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(14, 1)).map(String::as_str), Some("130"));

        // Single copied cell formula replicated into a 3-row selection with relative shifts
        st.dispatch("cell.set", json!({ "row": 19, "col": 0, "value": "1" })).unwrap();
        st.dispatch("cell.set", json!({ "row": 20, "col": 0, "value": "2" })).unwrap();
        st.dispatch("cell.set", json!({ "row": 21, "col": 0, "value": "3" })).unwrap();
        st.dispatch("cell.set", json!({ "row": 19, "col": 1, "value": "=A20*10" })).unwrap();
        st.dispatch("cell.select", json!({ "row": 19, "col": 1 })).unwrap();
        st.dispatch("home.copy", json!({})).unwrap();
        st.dispatch("cell.select", json!({ "row": 19, "col": 2, "rowEnd": 21, "colEnd": 2 })).unwrap();
        st.dispatch("home.paste", json!({})).unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(19, 2)).map(String::as_str), Some("=B20*10"));
        assert_eq!(st.active_extra().raw_cells.get(&(20, 2)).map(String::as_str), Some("=B21*10"));
        assert_eq!(st.active_extra().raw_cells.get(&(21, 2)).map(String::as_str), Some("=B22*10"));

        // Undo reverts entire paste
        st.dispatch("home.undo", json!({})).unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(21, 2)), None);
    }

    #[test]
    fn format_cells_border_8edge_alignment_fill_and_protection_roundtrip() {
        let mut st = StudioState::new_demo();
        st.dispatch("file.new_blank", json!({})).unwrap();
        st.dispatch("cell.select", json!({ "row": 1, "col": 1, "rowEnd": 2, "colEnd": 2 })).unwrap();
        st.dispatch("home.apply_format", json!({
            "hAlign": "center",
            "vAlign": "bottom",
            "indent": 2,
            "wrap": true,
            "shrinkToFit": true,
            "textRotation": 45,
            "readingOrder": "rtl",
            "underlineStyle": "double",
            "superscript": true,
            "patternType": "stripe_dd",
            "patternColor": "#0F7643",
            "locked": false,
            "hiddenFormula": true,
            "borderEdges": {
                "t": { "style": "thick", "color": "#0F7643" },
                "mh": { "style": "dashed", "color": "#475569" },
                "b": { "style": "double", "color": "#0F7643" },
                "l": { "style": "thin", "color": "#334155" },
                "mv": { "style": "dotted", "color": "#64748B" },
                "r": { "style": "thin", "color": "#334155" },
                "dd": { "style": "hair", "color": "#DC2626" }
            }
        })).unwrap();

        let snap = st.snapshot();
        let b2 = snap.cells.iter().find(|c| c.addr == "B2").unwrap();
        assert_eq!(b2.text_rotation, 45);
        assert_eq!(b2.indent, 2);
        assert!(b2.shrink_to_fit);
        assert_eq!(b2.reading_order, "rtl");
        assert_eq!(b2.underline_style, "double");
        assert!(b2.superscript);
        assert_eq!(b2.pattern_type, "stripe_dd");
        assert_eq!(b2.pattern_color, "#0F7643");
        assert!(!b2.locked);
        assert!(b2.hidden_formula);
        assert!(b2.border.contains("t=thick@#0F7643"));
        assert!(b2.border.contains("b=dashed@#475569"));
        assert!(b2.border.contains("r=dotted@#64748B"));
        assert!(b2.border.contains("dd=hair@#DC2626"));

        // Protection honors locked=false & hiddenFormula=true
        st.dispatch("cell.select", json!({ "row": 1, "col": 1 })).unwrap();
        st.dispatch("home.currency", json!({})).unwrap();
        st.dispatch("cell.set", json!({ "row": 1, "col": 1, "value": "=10+20" })).unwrap();
        st.dispatch("review.protect_toggle", json!({})).unwrap();
        // Unlocked B2 remains editable
        assert!(st.dispatch("cell.set", json!({ "row": 1, "col": 1, "value": "=15+25" })).unwrap().ok);
        // Formula bar hides formula when protected + hiddenFormula
        st.dispatch("cell.select", json!({ "row": 1, "col": 1 })).unwrap();
        assert_eq!(st.snapshot().active_formula, "");
        assert_eq!(st.snapshot().active_display, "$40.00");
        // Locked A1 remains rejected
        assert!(st.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "Blocked" })).is_err());

        // Border survives XLSX save/load round-trip
        let path = std::env::temp_dir().join("cleargrid_studio_fmt_wave2_rt.xlsx").to_string_lossy().to_string();
        st.save_path(&path).unwrap();
        let mut st2 = StudioState::new_demo();
        st2.open_path(&path).unwrap();
        let b2_rt = st2.snapshot().cells.into_iter().find(|c| c.addr == "B2").unwrap();
        assert!(b2_rt.border.contains("dd=hair@#DC2626"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn import_xlsx_preserves_hidden_rows_cols_merges_and_subtotal_109() {
        use engine_core::{CellCoord, CellValue, DateSystem};
        use xlsx_io::{
            read_package, write_package, CellEntry, PackageKind, SheetModel, WorkbookPackage,
            ZipLimits,
        };

        let mut sheet = SheetModel::new("Sheet1");
        sheet.cells.insert(
            CellCoord::new(2, 1).unwrap(),
            CellEntry { value: CellValue::Number(10.0), formula: None },
        );
        sheet.cells.insert(
            CellCoord::new(3, 1).unwrap(),
            CellEntry { value: CellValue::Number(20.0), formula: None },
        );
        sheet.cells.insert(
            CellCoord::new(4, 1).unwrap(),
            CellEntry { value: CellValue::Number(30.0), formula: None },
        );
        sheet.cells.insert(
            CellCoord::new(5, 1).unwrap(),
            CellEntry {
                value: CellValue::Empty,
                formula: Some("SUBTOTAL(109,A2:A4)".to_owned()),
            },
        );
        sheet.hidden_rows = vec![3]; // 1-based row 3 (A3 = 20)
        sheet.hidden_cols = vec![2]; // 1-based col 2 (B)
        sheet.merges = vec!["D1:E2".to_owned()];

        let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
        pkg.sheets.push(sheet);
        let bytes = write_package(&pkg).expect("write test xlsx");

        let src = std::env::temp_dir().join("cleargrid_import_hidden_src.xlsx");
        let dst = std::env::temp_dir().join("cleargrid_import_hidden_rt.xlsx");
        std::fs::write(&src, &bytes).unwrap();

        let mut st = StudioState::new_demo();
        st.open_path(&src.to_string_lossy()).unwrap();

        let ex = st.active_extra();
        assert!(ex.hidden_rows.contains(&2) && !ex.hidden_rows.contains(&3));
        assert!(ex.hidden_cols.contains(&1) && !ex.hidden_cols.contains(&2));
        assert_eq!(ex.merged, vec![(0, 3, 1, 4)]);

        let snap = st.snapshot();
        let a5 = snap.cells.iter().find(|c| c.addr == "A5").unwrap();
        assert_eq!(a5.display, "40");

        st.save_path(&dst.to_string_lossy()).unwrap();
        let rt_bytes = std::fs::read(&dst).unwrap();
        let rt_pkg = read_package(&rt_bytes, &ZipLimits::default()).unwrap();
        assert_eq!(rt_pkg.sheets[0].hidden_rows, vec![3]);
        assert_eq!(rt_pkg.sheets[0].hidden_cols, vec![2]);
        assert_eq!(rt_pkg.sheets[0].merges, vec!["D1:E2".to_owned()]);

        let _ = std::fs::remove_file(&src);
        let _ = std::fs::remove_file(&dst);
    }

    #[test]
    fn sql_query_executes_and_round_trips_through_cgrid() {
        let path = std::env::temp_dir().join("cleargrid_studio_sql_rt.cgrid");
        let path_s = path.to_string_lossy().to_string();
        let query = "SELECT Region, Account FROM Accounts WHERE Region = 'AMER' ORDER BY Account ASC";

        let mut st = StudioState::new_demo();
        let mut src = studio_state::SheetExtra::default();
        for (c, h) in ["Region", "Account", "ARR ($K)", "Margin"].iter().enumerate() {
            src.raw_cells.insert((0, c as u32), (*h).to_owned());
        }
        for (i, (reg, acc, arr, mar)) in [
            ("AMER", "Acme Corp", "120", "0.78"),
            ("EMEA", "Nordic AB", "94", "0.74"),
            ("APAC", "Kuro Labs", "82", "0.81"),
            ("AMER", "Solis Inc", "68", "0.72"),
        ]
        .iter()
        .enumerate()
        {
            let r = (i + 1) as u32;
            src.raw_cells.insert((r, 0), (*reg).to_owned());
            src.raw_cells.insert((r, 1), (*acc).to_owned());
            src.raw_cells.insert((r, 2), (*arr).to_owned());
            src.raw_cells.insert((r, 3), (*mar).to_owned());
        }
        st.sheets_order.push("Accounts".to_owned());
        st.extras.insert("Accounts".to_owned(), src);
        st.recalc_all();
        st.dispatch(
            "data.sql_save",
            json!({ "name": "AmerAccounts", "targetSheet": "SQL_Out", "query": query }),
        )
        .unwrap();
        let run1 = st
            .dispatch(
                "data.sql_run",
                json!({ "name": "AmerAccounts", "targetSheet": "SQL_Out", "query": query }),
            )
            .unwrap();
        assert_eq!(run1.snapshot.active_sheet, "SQL_Out");
        assert_eq!(run1.data.unwrap()["rows"], json!(2));
        let out_ex = st.extras.get("SQL_Out").unwrap();
        assert_eq!(out_ex.raw_cells.get(&(0, 0)).map(String::as_str), Some("Region"));
        assert_eq!(out_ex.raw_cells.get(&(1, 1)).map(String::as_str), Some("Acme Corp"));
        assert_eq!(out_ex.raw_cells.get(&(2, 1)).map(String::as_str), Some("Solis Inc"));

        st.save_path(&path_s).unwrap();

        let mut reopened = StudioState::new_demo();
        reopened.open_path(&path_s).unwrap();
        assert_eq!(reopened.sql_queries.len(), 1);
        assert_eq!(reopened.sql_queries[0].name, "AmerAccounts");
        assert_eq!(reopened.sql_queries[0].target_sheet, "SQL_Out");
        assert_eq!(reopened.sql_queries[0].query, query);

        // Re-run saved query after reopen
        let saved = reopened.sql_queries[0].clone();
        let run2 = reopened
            .dispatch(
                "data.sql_run",
                json!({ "name": saved.name, "targetSheet": saved.target_sheet, "query": saved.query }),
            )
            .unwrap();
        assert_eq!(run2.data.unwrap()["rows"], json!(2));
        assert_eq!(
            reopened.extras.get("SQL_Out").unwrap().raw_cells.get(&(1, 1)).map(String::as_str),
            Some("Acme Corp")
        );

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn starter_templates_recalc_zero_errors_and_roundtrip_xlsx() {
        let cell_disp = |snap: &WorkbookSnapshotDto, addr: &str| -> String {
            snap.cells
                .iter()
                .find(|c| c.addr == addr)
                .map(|c| c.display.clone())
                .unwrap_or_default()
        };

        for lang in ["en", "ru"] {
            for (cmd, expected_file, expected_freeze, expect_filter, expect_chart, expect_dv) in [
                ("file.new_budget", "Monthly_Budget.xlsx", 5u32, true, true, false),
                ("file.new_tracker", "Task_Tracker.xlsx", 7u32, true, false, true),
                ("file.new_schedule", "Project_Schedule.xlsx", 7u32, true, false, false),
            ] {
                let mut st = StudioState::new_demo();
                st.settings.language = lang.to_owned();
                let res = st.dispatch(cmd, json!({})).unwrap();
                let snap = res.snapshot;
                assert_eq!(snap.file_name, expected_file, "{lang}/{cmd}");
                assert_eq!(snap.freeze_rows, expected_freeze, "{lang}/{cmd} freeze");
                assert_eq!(snap.filter_range.is_some(), expect_filter, "{lang}/{cmd} filter");
                assert_eq!(!snap.charts.is_empty(), expect_chart, "{lang}/{cmd} chart");
                assert_eq!(!snap.data_validations.is_empty(), expect_dv, "{lang}/{cmd} dv");

                let errs: Vec<_> = snap
                    .cells
                    .iter()
                    .filter(|c| c.is_error)
                    .map(|c| format!("{}:{}", c.addr, c.display))
                    .collect();
                assert!(errs.is_empty(), "{lang}/{cmd} formula errors: {errs:?}");
                assert!(
                    snap.sheets.iter().all(|sh| sh.error_count == 0),
                    "{lang}/{cmd} sheet error count != 0"
                );

                match cmd {
                    "file.new_budget" => {
                        assert_eq!(cell_disp(&snap, "A5"), "$6,395.00", "{lang} income KPI");
                        assert_eq!(cell_disp(&snap, "B5"), "$4,427.00", "{lang} expenses KPI");
                        assert_eq!(cell_disp(&snap, "C5"), "$1,968.00", "{lang} balance KPI");
                        assert_eq!(cell_disp(&snap, "D5"), "30.8%", "{lang} savings rate KPI");
                        assert_eq!(snap.charts[0].labels.len(), 9, "{lang} budget chart categories");
                        assert_eq!(snap.charts[0].series.len(), 2, "{lang} budget chart series");
                        assert!(snap.cond_rules.len() >= 4, "{lang} budget cond rules");
                    }
                    "file.new_tracker" => {
                        assert_eq!(cell_disp(&snap, "A5"), "13", "{lang} total tasks KPI");
                        assert_eq!(cell_disp(&snap, "C5"), "5", "{lang} done tasks KPI");
                        assert_eq!(cell_disp(&snap, "D5"), "3", "{lang} in-progress KPI");
                        assert_eq!(cell_disp(&snap, "E5"), "7", "{lang} high-priority KPI");
                        assert_eq!(cell_disp(&snap, "G5"), "38.5%", "{lang} completion KPI");
                        assert_eq!(snap.data_validations.len(), 2, "{lang} tracker DVs");
                        assert!(
                            snap.cells.iter().filter(|c| c.checkbox.is_some()).count() == 13,
                            "{lang} tracker checkboxes"
                        );
                    }
                    "file.new_schedule" => {
                        assert_eq!(cell_disp(&snap, "A5"), "11", "{lang} phases KPI");
                        assert_eq!(cell_disp(&snap, "D5"), "5-Jan-26", "{lang} start KPI");
                        assert_eq!(cell_disp(&snap, "F5"), "13-Mar-26", "{lang} finish KPI");
                        assert_eq!(cell_disp(&snap, "I5"), "68", "{lang} span KPI");
                        assert_eq!(cell_disp(&snap, "M5"), "3", "{lang} milestones KPI");
                        assert!(
                            snap.cells.iter().any(|c| c.data_bar_pct.is_some()),
                            "{lang} schedule progress dataBar"
                        );
                    }
                    _ => unreachable!(),
                }

                // Save and reload .xlsx round-trip check
                let path = std::env::temp_dir().join(format!("cleargrid_tpl_{lang}_{expected_file}"));
                let path_s = path.to_string_lossy().to_string();
                st.save_path(&path_s).unwrap();

                let mut reopened = StudioState::new_demo();
                reopened.open_path(&path_s).unwrap();
                let rsnap = reopened.snapshot();
                assert_eq!(rsnap.freeze_rows, expected_freeze, "rt {lang}/{cmd} freeze");
                assert_eq!(rsnap.filter_range.is_some(), expect_filter, "rt {lang}/{cmd} filter");
                assert_eq!(!rsnap.charts.is_empty(), expect_chart, "rt {lang}/{cmd} chart");
                assert_eq!(!rsnap.data_validations.is_empty(), expect_dv, "rt {lang}/{cmd} dv");
                let rerrs: Vec<_> = rsnap
                    .cells
                    .iter()
                    .filter(|c| c.is_error)
                    .map(|c| format!("{}:{}", c.addr, c.display))
                    .collect();
                assert!(rerrs.is_empty(), "rt {lang}/{cmd} formula errors: {rerrs:?}");
                assert_eq!(
                    cell_disp(&rsnap, "A5"),
                    cell_disp(&snap, "A5"),
                    "rt {lang}/{cmd} A5"
                );
                let _ = std::fs::remove_file(&path);
            }
        }
    }

    #[test]
    fn unsaved_close_confirmation_guards_dirty_workbook() {
        assert!(!should_prevent_window_close(false, false));
        assert!(!should_prevent_window_close(false, true));
        assert!(should_prevent_window_close(true, false));
        assert!(!should_prevent_window_close(true, true));

        let mut st = StudioState::new_demo();
        assert!(!st.dirty);
        st.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "changed" }))
            .unwrap();
        assert!(st.dirty);
        assert!(should_prevent_window_close(st.dirty, false));
        assert!(!should_prevent_window_close(st.dirty, true));

        for lang in ["en", "ru", "uk", "de", "fr", "es", "ar", "ja", "zh"] {
            let (title, body) = unsaved_close_copy(lang, "Budget.xlsx");
            assert!(!title.is_empty(), "empty title for {lang}");
            assert!(body.contains("Budget.xlsx"), "missing file name for {lang}: {body}");
        }
    }

    #[test]
    fn coordinate_bounds_reject_out_of_excel_range() {
        use crate::studio_helpers::{addr_a1, parse_a1};
        assert!(parse_a1("A1").is_some());
        assert_eq!(parse_a1("XFD1048576"), Some((1_048_575, 16_383)));
        assert!(parse_a1("XFE1").is_none());
        assert!(parse_a1("A1048577").is_none());
        assert!(parse_a1("A4294967296").is_none());
        assert_eq!(addr_a1(u32::MAX, 0), format!("A{}", u32::MAX));

        let mut st = StudioState::new_demo();
        assert!(st.dispatch("cell.select", json!({ "row": 1_048_576, "col": 0 })).is_err());
        assert!(st.dispatch("cell.select", json!({ "row": 0, "col": 16_384 })).is_err());
        assert!(st.dispatch("cell.set", json!({ "row": 0, "col": 16_384, "value": "x" })).is_err());
        assert!(st.dispatch("home.insert_row", json!({ "row": 1_048_576 })).is_err());
    }

    #[test]
    fn undo_restores_sql_pivot_strokes_sheet_move_and_dirty() {
        let mut st = StudioState::new_demo();
        st.dirty = false;
        let orig_sheets = st.sheets_order.clone();

        // draw.stroke_add
        st.dispatch("draw.stroke_add", json!({ "points": [[1.0, 2.0], [10.0, 20.0]] })).unwrap();
        assert_eq!(st.active_extra().strokes.len(), 1);
        assert!(st.dirty);
        st.dispatch("home.undo", json!({})).unwrap();
        assert!(st.active_extra().strokes.is_empty());
        assert!(!st.dirty);

        // data.sql_save & data.sql_delete
        st.dispatch("data.sql_save", json!({ "name": "q1", "targetSheet": "SQL", "query": "SELECT * FROM Sheet1" })).unwrap();
        assert_eq!(st.sql_queries.len(), 1);
        st.dispatch("data.sql_delete", json!({ "name": "q1" })).unwrap();
        assert!(st.sql_queries.is_empty());
        st.dispatch("home.undo", json!({})).unwrap();
        assert_eq!(st.sql_queries.len(), 1);
        st.dispatch("home.undo", json!({})).unwrap();
        assert!(st.sql_queries.is_empty());
        assert!(!st.dirty);

        // sheet.move
        st.dispatch("insert.sheet", json!({})).unwrap();
        let after_insert = st.sheets_order.clone();
        let moved_name = after_insert.last().unwrap().clone();
        st.dispatch("sheet.move", json!({ "name": moved_name, "delta": -1 })).unwrap();
        assert_ne!(st.sheets_order, after_insert);
        st.dispatch("home.undo", json!({})).unwrap();
        assert_eq!(st.sheets_order, after_insert);
        st.dispatch("home.undo", json!({})).unwrap();
        assert_eq!(st.sheets_order, orig_sheets);

        // insert.pivot
        st.dispatch("insert.pivot", json!({ "aggregation": "count" })).unwrap();
        assert!(st.pivot.open);
        assert_eq!(st.pivot.aggregation, "count");
        st.dispatch("home.undo", json!({})).unwrap();
        assert!(!st.pivot.open);
    }

    #[test]
    fn recent_files_skip_exists_probe_on_unc_paths() {
        let mut probed = Vec::new();
        let raw = "0\tNet.xlsx\t\\\\nonexistent-host.invalid\\share\\Net.xlsx\n\
                   1\tLongUnc.xlsx\t\\\\?\\UNC\\server\\share\\LongUnc.xlsx\n\
                   0\tPosixUnc.xlsx\t//server/share/PosixUnc.xlsx\n\
                   0\tMissing.xlsx\tC:\\definitely_missing_local.xlsx\n\
                   0\tPresent.xlsx\tC:\\present_local.xlsx\n";
        let items = StudioState::parse_recent_files_with_probe(raw, |p| {
            probed.push(p.to_owned());
            p.ends_with("present_local.xlsx")
        });
        assert_eq!(items.len(), 4);
        assert_eq!(probed.len(), 2);
        assert!(probed.iter().all(|p| !p.starts_with("\\\\") && !p.starts_with("//")));
    }

    #[test]
    fn large_merge_and_all_chart_types_roundtrip() {
        use engine_core::{CellRange1, Col1, DateSystem, Row1};
        use xlsx_io::{PackageKind, SheetChartSpec, SheetModel, WorkbookPackage};

        let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
        let mut sh = SheetModel::new("Sheet1");
        sh.merges.push("A1:XFD1048576".to_owned());
        let chart_range = CellRange1::new(Row1::MIN, Col1::MIN, Row1::new(4).unwrap(), Col1::new(2).unwrap());
        for (i, t) in (0u8..=7u8).enumerate() {
            sh.charts.push(SheetChartSpec {
                title: format!("C{i}"),
                chart_type: t,
                range: chart_range,
                pos_x: 10.0,
                pos_y: 10.0,
                width: 300.0,
                height: 200.0,
            });
        }
        pkg.sheets.push(sh);

        let bytes = xlsx_io::write_package(&pkg).unwrap();
        let reopened_pkg = xlsx_io::read_package(&bytes, &xlsx_io::ZipLimits::default()).unwrap();
        let mut st = StudioState::new_demo();
        st.from_workbook_package(&reopened_pkg);

        // #18: Full-sheet merge survives import & re-export.
        assert_eq!(st.active_extra().merged, vec![(0, 0, 1_048_575, 16_383)]);
        let exported = st.to_workbook_package();
        assert_eq!(exported.sheets[0].merges, vec!["A1:XFD1048576".to_owned()]);

        // #31: All 8 chart types survive round-trip.
        let types: Vec<&str> = st.active_extra().charts.iter().map(|c| c.chart_type.as_str()).collect();
        assert_eq!(
            types,
            vec!["bar", "line", "pie", "stacked_bar", "hbar", "area", "doughnut", "scatter"]
        );
        let re_types: Vec<u8> = exported.sheets[0].charts.iter().map(|c| c.chart_type).collect();
        assert_eq!(re_types, vec![0, 1, 2, 3, 4, 5, 6, 7]);
    }

    #[test]
    fn date_overflow_goal_seek_nan_and_insert_row_shifts_metadata() {
        use crate::studio_helpers::format_serial_date_with_system;
        // #27b: Huge serial produces #NUM! instead of overflowing.
        assert_eq!(format_serial_date_with_system(1e20, false), "#NUM!");
        assert_eq!(format_serial_date_with_system(1e20, true), "#NUM!");

        // #27c: goal_seek rejects "NaN" before touching undo/redo/dirty.
        let mut st = StudioState::new_demo();
        st.dispatch("file.new_blank", json!({})).unwrap();
        st.dirty = false;
        st.undo_stack.clear();
        assert!(st.dispatch("data.goal_seek", json!({ "targetCell": "A1", "targetValue": "NaN", "changingCell": "B1" })).is_err());
        assert!(st.undo_stack.is_empty());
        assert!(!st.dirty);

        // #27d: insert_row shifts merged, filter_range, and data_validations.
        let ex = st.active_extra_mut();
        ex.merged.push((2, 0, 4, 2));
        ex.filter_range = Some((2, 0, 6, 2));
        ex.data_validations.push(crate::dto::DataValidationDto {
            range: "A3:C5".to_owned(),
            kind: "list".to_owned(),
            operator: "between".to_owned(),
            formula1: "a,b".to_owned(),
            formula2: String::new(),
            show_dropdown: true,
            error_title: String::new(),
            error_message: String::new(),
            allow_blank: true,
        });
        st.dispatch("home.insert_row", json!({ "row": 1 })).unwrap();
        let ex = st.active_extra();
        assert_eq!(ex.merged, vec![(3, 0, 5, 2)]);
        assert_eq!(ex.filter_range, Some((3, 0, 7, 2)));
        assert_eq!(ex.data_validations[0].range, "A4:C6");
    }

    #[test]
    fn detect_cycle_from_is_linear_on_diamond_dag_and_finds_cycles() {
        let mut st = StudioState::new_demo();
        st.dispatch("file.new_blank", json!({})).unwrap();
        let sh = st.active_sheet.clone();
        {
            let ex = st.extras.get_mut(&sh).unwrap();
            ex.raw_cells.clear();
            // 120-layer diamond DAG would be 2^120 paths without O(V+E) 3-color DFS.
            for r in 0..120u32 {
                let next = r + 2;
                ex.raw_cells.insert((r, 0), format!("=A{next}+B{next}"));
                ex.raw_cells.insert((r, 1), format!("=A{next}+B{next}"));
            }
            ex.raw_cells.insert((120, 0), "1".to_owned());
            ex.raw_cells.insert((120, 1), "2".to_owned());
        }
        assert!(!st.detect_cycle_from(&sh, (0, 0)));

        // Introduce a cycle at layer 50 back to A1.
        st.extras.get_mut(&sh).unwrap().raw_cells.insert((50, 0), "=A1".to_owned());
        assert!(st.detect_cycle_from(&sh, (0, 0)));
    }

    #[test]
    fn open_and_new_clear_undo_and_failed_csv_preserves_workbook() {
        let dir = std::env::temp_dir().join(format!("cleargrid_io_guard_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let xlsx_a = dir.join("a.xlsx").to_string_lossy().to_string();
        let cgrid_b = dir.join("b.cgrid").to_string_lossy().to_string();
        let csv_c = dir.join("c.csv").to_string_lossy().to_string();
        let bad_utf8_csv = dir.join("bad.csv").to_string_lossy().to_string();
        let missing_csv = dir.join("missing.csv").to_string_lossy().to_string();

        let mut st = StudioState::new_demo();
        st.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "FILE_A" })).unwrap();
        st.save_path(&xlsx_a).unwrap();
        st.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "FILE_A_EDIT" })).unwrap();
        assert!(st.dirty);
        assert!(!st.undo_stack.is_empty());

        // #9: Failed CSV open must preserve currently open workbook untouched.
        assert!(st.open_path(&missing_csv).is_err());
        assert_eq!(st.active_extra().raw_cells.get(&(0, 0)).map(String::as_str), Some("FILE_A_EDIT"));
        assert_eq!(st.file_path.as_deref(), Some(xlsx_a.as_str()));
        assert!(st.dirty);
        assert!(!st.undo_stack.is_empty());

        std::fs::write(&bad_utf8_csv, [0xff, 0xfe, 0x80]).unwrap();
        assert!(st.open_path(&bad_utf8_csv).is_err());
        assert_eq!(st.active_extra().raw_cells.get(&(0, 0)).map(String::as_str), Some("FILE_A_EDIT"));
        assert_eq!(st.file_path.as_deref(), Some(xlsx_a.as_str()));

        // #1: Opening another xlsx / cgrid / csv clears undo/redo and dirty.
        st.save_path(&cgrid_b).unwrap();
        st.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "DIRTY_AGAIN" })).unwrap();
        assert!(!st.undo_stack.is_empty());
        st.open_path(&xlsx_a).unwrap();
        assert!(st.undo_stack.is_empty());
        assert!(st.redo_stack.is_empty());
        assert!(!st.dirty);
        st.dispatch("home.undo", json!({})).unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(0, 0)).map(String::as_str), Some("FILE_A"));

        st.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "TEMP" })).unwrap();
        st.open_path(&cgrid_b).unwrap();
        assert!(st.undo_stack.is_empty());
        assert!(st.redo_stack.is_empty());
        assert!(!st.dirty);

        std::fs::write(&csv_c, "Name,Val\nAlpha,1\n").unwrap();
        st.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "TEMP2" })).unwrap();
        st.open_path(&csv_c).unwrap();
        assert!(st.undo_stack.is_empty());
        assert!(st.redo_stack.is_empty());
        assert!(!st.dirty);
        assert_eq!(st.active_extra().raw_cells.get(&(1, 0)).map(String::as_str), Some("Alpha"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ipc_path_validation_and_sql_safety() {
        let mut st = StudioState::new_demo();
        // #4: IPC rejects arbitrary file.open outside recent_files and explicit paths for save/export/import.
        assert!(st.dispatch_ipc("file.open", json!({ "path": "C:\\tmp\\evil.csv" })).is_err());
        assert!(st.dispatch_ipc("file.save", json!({ "path": "C:\\tmp\\evil.xlsx" })).is_err());
        assert!(st.dispatch_ipc("file.export_csv", json!({ "path": "C:\\tmp\\evil.csv" })).is_err());
        assert!(st.dispatch_ipc("data.import_csv", json!({ "path": "C:\\tmp\\evil.csv" })).is_err());
        assert!(st.dispatch("file.open", json!({ "path": r"\\host\share\a.xlsx" })).is_err());
        assert!(st.dispatch("file.open", json!({ "path": "../secret.xlsx" })).is_err());
        assert!(st.dispatch("file.open", json!({ "path": "C:\\tmp\\notes.txt" })).is_err());
        assert!(st.dispatch("data.import_csv", json!({ "path": "C:\\tmp\\bad.xlsx" })).is_err());

        // #3: data.sql_run rejects UNC and unscoped external paths.
        assert!(st.dispatch("data.sql_run", json!({ "query": r"SELECT * FROM '\\host\share\x.csv'" })).is_err());
        assert!(st.dispatch("data.sql_run", json!({ "query": "SELECT * FROM 'C:\\Windows\\win.ini'" })).is_err());
        assert!(st.dispatch("data.sql_run", json!({ "query": "SELECT * FROM '../secret.csv'" })).is_err());
    }

    #[test]
    fn sparse_csv_export_and_clear_all_avoid_oom() {
        let dir = std::env::temp_dir().join(format!("cleargrid_sparse_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let csv_path = dir.join("sparse.csv").to_string_lossy().to_string();

        let mut st = StudioState::new_demo();
        st.dispatch("file.new_blank", json!({})).unwrap();
        st.active_extra_mut().raw_cells.insert((0, 0), "top".to_owned());
        st.active_extra_mut().raw_cells.insert((2, 2), "corner".to_owned());

        // Sparse export keeps real row/column indices (no coordinate compression).
        st.save_path(&csv_path).unwrap();
        let text = std::fs::read_to_string(&csv_path).unwrap();
        assert_eq!(text, "top,,\n,,\n,,corner");

        // Extreme sparse range now returns an explicit error instead of corrupting coordinates.
        st.active_extra_mut().raw_cells.insert((1_048_575, 16_383), "far".to_owned());
        assert!(st.save_path(&csv_path).is_err());
        st.active_extra_mut().raw_cells.remove(&(1_048_575, 16_383));

        // #5: clear_all over the entire Excel sheet is O(populated).
        st.dispatch("cell.select", json!({ "row": 0, "col": 0, "rowEnd": 1_048_575, "colEnd": 16_383 })).unwrap();
        st.dispatch("home.clear_all", json!({})).unwrap();
        assert!(st.active_extra().raw_cells.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unicode_replace_cyrillic_formula_rewrite_and_fill_down_no_mojibake() {
        let mut st = StudioState::new_demo();
        st.dispatch("file.new_blank", json!({})).unwrap();
        st.dispatch("sheet.rename", json!({ "oldName": "Sheet1", "newName": "Лист1" })).unwrap();

        // #6: 'İ' changes byte length on to_lowercase() (2 bytes -> 3 bytes).
        st.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "İstanbul İZMİR привет 🚀" })).unwrap();
        let cnt = st.replace_cells("і", "X", true, false);
        assert_eq!(cnt, 0);
        let cnt2 = st.replace_cells("привет", "мир", true, false);
        assert_eq!(cnt2, 1);
        assert_eq!(
            st.active_extra().raw_cells.get(&(0, 0)).map(String::as_str),
            Some("İstanbul İZMİR мир 🚀")
        );
        let cnt3 = st.replace_cells("i\u{0307}stanbul", "City", true, false);
        assert_eq!(cnt3, 1);
        assert_eq!(
            st.active_extra().raw_cells.get(&(0, 0)).map(String::as_str),
            Some("City İZMİR мир 🚀")
        );

        // #7: insert_row with Cyrillic sheet name & Cyrillic string literal in formula.
        st.dispatch("cell.set", json!({ "row": 2, "col": 0, "value": "=Лист1!B5&\"Привет🚀\"" })).unwrap();
        st.dispatch("cell.select", json!({ "row": 1, "col": 0 })).unwrap();
        st.dispatch("home.insert_row", json!({})).unwrap();
        assert_eq!(
            st.active_extra().raw_cells.get(&(3, 0)).map(String::as_str),
            Some("=Лист1!B6&\"Привет🚀\"")
        );

        // #8: fill_down preserves Cyrillic/emoji UTF-8 inside formula & sheet prefix.
        st.dispatch("cell.set", json!({ "row": 5, "col": 0, "value": "='Лист1'!B6&\"Привет\"" })).unwrap();
        st.dispatch("cell.select", json!({ "row": 5, "col": 0, "rowEnd": 6, "colEnd": 0 })).unwrap();
        st.dispatch("home.fill_down", json!({})).unwrap();
        assert_eq!(
            st.active_extra().raw_cells.get(&(6, 0)).map(String::as_str),
            Some("='Лист1'!B7&\"Привет\"")
        );
    }

    #[test]
    fn dirty_revision_invariants_clear_protected_chart_move_and_utf8_messages() {
        let dir = std::env::temp_dir().join(format!("cleargrid_rev_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rev.xlsx").to_string_lossy().to_string();

        let mut st = StudioState::new_demo();
        st.dispatch("file.new_blank", json!({})).unwrap();
        assert!(!st.dirty);

        // #10-#11, #19-#21: save -> edit -> undo (clean!) -> undo (dirty!) -> redo (clean!) -> branch (dirty!)
        st.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "v1" })).unwrap();
        st.save_path(&path).unwrap();
        assert!(!st.dirty);
        st.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "v2" })).unwrap();
        assert!(st.dirty);
        st.dispatch("home.undo", json!({})).unwrap();
        assert!(!st.dirty, "undo back to saved revision must be clean");
        assert_eq!(st.active_extra().raw_cells.get(&(0, 0)).map(String::as_str), Some("v1"));
        st.dispatch("home.undo", json!({})).unwrap();
        assert!(st.dirty, "undo past saved revision must be dirty");
        assert!(!st.active_extra().raw_cells.contains_key(&(0, 0)));
        st.dispatch("home.redo", json!({})).unwrap();
        assert!(!st.dirty, "redo back to saved revision must be clean");

        // No-op commands must not push undo frames or flip dirty.
        let undo_before = st.undo_stack.len();
        st.dispatch("cell.select", json!({ "row": 10, "col": 10 })).unwrap();
        st.dispatch("home.clear_contents", json!({})).unwrap();
        st.dispatch("home.merge", json!({ "mode": "merge_cells" })).unwrap();
        st.dispatch("data.filter_clear", json!({})).unwrap();
        st.dispatch("home.cond_fmt_clear", json!({})).unwrap();
        st.dispatch("draw.clear", json!({})).unwrap();
        assert_eq!(st.replace_cells("NONEXISTENT", "X", true, false), 0);
        assert_eq!(st.undo_stack.len(), undo_before);
        assert!(!st.dirty);

        // #12: protected sheet blocks clear_all / clear_contents / clear_formats.
        st.dispatch("review.protect_toggle", json!({})).unwrap();
        st.dispatch("cell.select", json!({ "row": 0, "col": 0 })).unwrap();
        assert!(st.dispatch("home.clear_all", json!({})).is_err());
        assert!(st.dispatch("home.clear_contents", json!({})).is_err());
        assert!(st.dispatch("home.clear_formats", json!({})).is_err());
        assert_eq!(st.active_extra().raw_cells.get(&(0, 0)).map(String::as_str), Some("v1"));
        st.dispatch("review.protect_toggle", json!({})).unwrap();

        // #13: chart_move supports Undo/Redo without deleting the chart.
        st.dispatch("insert.chart_bar", json!({ "title": "Sales" })).unwrap();
        let chart_id = st.active_extra().charts[0].id;
        let orig_x = st.active_extra().charts[0].x;
        let orig_y = st.active_extra().charts[0].y;
        st.dispatch("insert.chart_move", json!({ "id": chart_id, "x": 120.0, "y": 80.0 })).unwrap();
        assert_eq!(st.active_extra().charts[0].x, 120.0);
        st.dispatch("home.undo", json!({})).unwrap();
        assert_eq!(st.active_extra().charts.len(), 1, "undo chart_move must not delete chart");
        assert_eq!(st.active_extra().charts[0].x, orig_x);
        assert_eq!(st.active_extra().charts[0].y, orig_y);
        st.dispatch("home.redo", json!({})).unwrap();
        assert_eq!(st.active_extra().charts[0].x, 120.0);
        assert_eq!(st.active_extra().charts[0].y, 80.0);

        // #30: dispatch status messages & default symbol are clean UTF-8 (no mojibake).
        let sort_msg = st.dispatch("data.sort_asc", json!({})).unwrap().message;
        assert!(sort_msg.contains("A→Z"), "unexpected sort msg: {sort_msg}");
        let fp_msg = st.dispatch("home.format_painter", json!({})).unwrap().message;
        assert!(fp_msg.contains("—"), "unexpected format painter msg: {fp_msg}");
        st.dispatch("cell.select", json!({ "row": 4, "col": 4 })).unwrap();
        st.dispatch("insert.symbol", json!({})).unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(4, 4)).map(String::as_str), Some("±"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn final_audit_regressions_h1_h2_h3_h5_h7_m2_m6_m7_l5() {
        let dir = std::env::temp_dir().join(format!("cleargrid_final_audit_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // H-1 + M-2: protect_toggle marks dirty, records undo, persists XML, and blocks mutations.
        let mut st = StudioState::new_demo();
        st.mark_clean();
        let undo0 = st.undo_stack.len();
        st.dispatch("review.protect_toggle", json!({})).unwrap();
        assert!(st.active_extra().protected);
        assert!(st.active_extra().pkg_sheet_protection_xml.is_some());
        assert!(st.dirty);
        assert_eq!(st.undo_stack.len(), undo0 + 1);

        let rev_prot = st.edit_rev;
        let undo_prot = st.undo_stack.len();
        let mut saved_snapshot = st.active_extra().raw_cells.clone();
        for (cmd, payload) in [
            ("home.cut", json!({})),
            ("home.paste", json!({})),
            ("home.insert_row", json!({ "row": 0 })),
            ("home.delete_row", json!({ "row": 0 })),
            ("home.insert_col", json!({ "col": 0 })),
            ("home.delete_col", json!({ "col": 0 })),
            ("home.fill_down", json!({})),
            ("home.fill_right", json!({})),
            ("home.fill_series", json!({ "sr0": 0, "sc0": 0, "sr1": 0, "sc1": 0, "tr1": 2, "tc1": 0 })),
            ("home.autosum", json!({})),
            ("data.sort_asc", json!({})),
            ("data.sort_desc", json!({})),
            ("data.dedupe", json!({})),
            ("data.text_to_columns", json!({ "delimiter": "," })),
            ("data.goal_seek", json!({ "targetCell": "A5", "changingCell": "B9", "targetValue": 100 })),
            ("data.subtotal", json!({})),
            ("data.import_csv", json!({})),
            ("formulas.insert_fn", json!({ "formula": "=1+1" })),
            ("insert.checkbox", json!({})),
            ("insert.link", json!({ "url": "https://example.com" })),
            ("insert.symbol", json!({ "symbol": "*" })),
            ("insert.chart_delete", json!({ "id": 1 })),
            ("home.bold", json!({})),
            ("home.apply_format", json!({ "bold": true })),
            ("home.merge", json!({ "mode": "merge_cells" })),
            ("review.comment_add", json!({ "text": "nope" })),
            ("review.pr_accept_all", json!({})),
        ] {
            let err = st.dispatch(cmd, payload);
            assert!(err.is_err(), "expected protected sheet to block {cmd}");
            assert_eq!(st.edit_rev, rev_prot, "{cmd} mutated edit_rev");
            assert_eq!(st.undo_stack.len(), undo_prot, "{cmd} pushed undo");
            assert_eq!(st.active_extra().raw_cells, saved_snapshot, "{cmd} mutated cells");
        }
        assert!(st.replace_cells_checked("Salary", "Wage", true, false).is_err());
        assert_eq!(st.edit_rev, rev_prot);
        assert_eq!(st.undo_stack.len(), undo_prot);
        assert!(st.dispatch("data.sql_run", json!({ "targetSheet": st.active_sheet, "query": "SELECT 1" })).is_err());

        // M-2: protection persists across save/reopen in .xlsx and supports Undo.
        let prot_path = dir.join("protected.xlsx");
        let prot_path_s = prot_path.to_string_lossy().to_string();
        st.save_path(&prot_path_s).unwrap();
        let mut reopened_prot = StudioState::new_demo();
        reopened_prot.open_path(&prot_path_s).unwrap();
        assert!(reopened_prot.active_extra().protected, "protection lost on reopen");

        st.dispatch("home.undo", json!({})).unwrap();
        assert!(!st.active_extra().protected);
        assert!(st.active_extra().pkg_sheet_protection_xml.is_none());
        let _ = saved_snapshot.len();
        saved_snapshot.clear();

        // H-2: named_ranges and pkg_defined_names stay synchronized across save/reopen.
        let mut st2 = StudioState::new_demo();
        st2.dispatch("formulas.define_name", json!({ "name": "MyTax", "refersTo": "Budget!$B$9" })).unwrap();
        assert!(st2.pkg_defined_names.iter().any(|n| n.name == "MyTax"));
        let nr_path = dir.join("names.xlsx");
        let nr_path_s = nr_path.to_string_lossy().to_string();
        st2.save_path(&nr_path_s).unwrap();
        let mut st2_open = StudioState::new_demo();
        st2_open.open_path(&nr_path_s).unwrap();
        assert!(st2_open.snapshot().named_ranges.iter().any(|n| n.name == "MyTax"));
        assert!(st2_open.pkg_defined_names.iter().any(|n| n.name == "MyTax"));
        st2_open.dispatch("formulas.delete_name", json!({ "name": "MyTax" })).unwrap();
        assert!(!st2_open.pkg_defined_names.iter().any(|n| n.name == "MyTax"));
        assert!(!st2_open.named_ranges.iter().any(|n| n.name == "MyTax"));

        // H-3: sparse full-sheet selection A1:XFD1048576 completes instantly without OOM.
        let mut st3 = StudioState::new_demo();
        st3.dispatch("cell.select", json!({ "row": 0, "col": 0 })).unwrap();
        st3.dispatch("home.copy", json!({})).unwrap();
        st3.dispatch("cell.select", json!({ "row": 0, "col": 0, "rowEnd": 1_048_575, "colEnd": 16_383 })).unwrap();
        assert!(st3.dispatch("home.paste", json!({})).is_err());
        assert!(st3.dispatch("home.copy", json!({})).is_err());
        assert!(st3.dispatch("home.fill_down", json!({})).is_err());
        assert!(st3.dispatch("home.fill_right", json!({})).is_err());
        assert!(st3.dispatch("home.fill_series", json!({ "sr0": 0, "sc0": 0, "sr1": 0, "sc1": 0, "tr1": 1_048_575, "tc1": 0 })).is_err());
        assert!(st3.dispatch("home.border", json!({ "style": "all" })).is_ok());
        assert!(st3.dispatch("home.apply_format", json!({ "borderEdges": { "t": { "style": "thin", "color": "#000000" } } })).is_ok());
        assert!(st3.dispatch("data.sort_asc", json!({})).is_ok());
        assert!(st3.dispatch("data.dedupe", json!({})).is_ok());

        // H-5: insert_row shifts pkg_formula_xml, pkg_rich_strings, pkg_cell_cm, hidden_rows, row_heights, cond_rules, charts, pkg_tables.
        let mut st5 = StudioState::new_demo();
        let c_a2 = engine_core::CellCoord::new(2, 1).unwrap();
        let c_a3 = engine_core::CellCoord::new(3, 1).unwrap();
        {
            let ex = st5.active_extra_mut();
            std::sync::Arc::make_mut(&mut ex.pkg_formula_xml).insert(c_a2, "<f t=\"array\" ref=\"A2:A4\">A2:A4</f>".to_owned());
            std::sync::Arc::make_mut(&mut ex.pkg_rich_strings).insert(c_a2, "<si><r><t>Rich</t></r></si>".to_owned());
            std::sync::Arc::make_mut(&mut ex.pkg_cell_cm).insert(c_a2, "1".to_owned());
            ex.hidden_rows.insert(1);
            ex.row_heights.insert(1, 30);
            ex.cond_rules.push(crate::dto::CondRuleDto { id: 99, range: "A2:B5".to_owned(), preset: "data_bar_blue".to_owned(), threshold: "0".to_owned() });
            ex.charts.push(crate::studio_state::ChartSpecInternal {
                id: 77, title: "T".to_owned(), subtitle: "Budget!A2:B5".to_owned(),
                chart_type: "bar".to_owned(), range: "A2:B5".to_owned(), x: 0.0, y: 0.0, w: 300.0, h: 200.0,
            });
            ex.pkg_tables.push(engine_core::TableDef {
                name: "Tbl1".to_owned(),
                sheet: 0,
                range: engine_core::CellRange1::new(
                    engine_core::Row1::new(2).unwrap(),
                    engine_core::Col1::new(1).unwrap(),
                    engine_core::Row1::new(5).unwrap(),
                    engine_core::Col1::new(2).unwrap(),
                ),
                columns: vec!["A".to_owned(), "B".to_owned()],
                header_row_count: 1,
                totals_row_count: 0,
            });
        }
        st5.dispatch("home.insert_row", json!({ "row": 0 })).unwrap();
        let ex5 = st5.active_extra();
        assert_eq!(ex5.pkg_formula_xml.get(&c_a3).map(String::as_str), Some("<f t=\"array\" ref=\"A3:A5\">A2:A4</f>"));
        assert!(ex5.pkg_rich_strings.contains_key(&c_a3));
        assert!(ex5.pkg_cell_cm.contains_key(&c_a3));
        assert!(ex5.hidden_rows.contains(&2));
        assert_eq!(ex5.row_heights.get(&2).copied(), Some(30));
        assert!(ex5.cond_rules.iter().any(|r| r.id == 99 && r.range == "A3:B6"));
        assert!(ex5.charts.iter().any(|c| c.id == 77 && c.range == "A3:B6"));
        assert_eq!(ex5.pkg_tables[0].range.row_bounds_0_inclusive(), (engine_core::Row0::new(2).unwrap(), engine_core::Row0::new(5).unwrap()));

        // H-7: Studio Risk X-Ray detects evaluated formula errors and hidden sheets.
        let mut st7 = StudioState::new_demo();
        st7.dispatch("cell.set", json!({ "row": 35, "col": 0, "value": "=1/0" })).unwrap();
        st7.dispatch("insert.sheet", json!({})).unwrap();
        st7.active_extra_mut().pkg_visibility = "hidden".to_owned();
        let audit = st7.dispatch("review.risk_audit", json!({})).unwrap();
        let data = audit.data.unwrap();
        let score = data["score"].as_u64().unwrap_or(0);
        let label = data["label"].as_str().unwrap_or("");
        let findings_str = data["findings"].to_string();
        assert!(score > 0 && label != "Clean", "score={score} label={label}");
        assert!(findings_str.contains("#DIV/0!"), "findings={findings_str}");
        assert!(findings_str.to_lowercase().contains("hidden"), "findings={findings_str}");

        // M-6 + M-7: sheet.rename rewrites cross-sheet refs; formula_rewrite handles `Sheet1!#REF!` and `'A"B'!A1`.
        let mut st6 = StudioState::new_demo();
        st6.dispatch("insert.sheet", json!({})).unwrap();
        let sh2 = st6.active_sheet.clone();
        st6.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "=Budget!C13" })).unwrap();
        st6.dispatch("sheet.rename", json!({ "oldName": "Budget", "newName": "Продажи" })).unwrap();
        assert_eq!(st6.extras.get(&sh2).unwrap().raw_cells.get(&(0, 0)).map(String::as_str), Some("=Продажи!C13"));
        assert_eq!(st6.pivot.source_sheet, "Продажи");
        // Deleting referenced row emits #REF!, not Продажи!#REF!
        st6.dispatch("sheet.select", json!({ "name": "Продажи" })).unwrap();
        st6.dispatch("home.delete_row", json!({ "row": 12 })).unwrap();
        assert_eq!(st6.extras.get(&sh2).unwrap().raw_cells.get(&(0, 0)).map(String::as_str), Some("=#REF!"));

        // M-7: data.sql_run refuses to silently overwrite non-empty sheet.
        assert!(st6.dispatch("data.sql_run", json!({ "targetSheet": sh2, "query": "SELECT 1" })).is_err());

        // L-5: file.open / validate_file_path rejects reserved Windows device names.
        for bad in ["CON.csv", "nul.xlsx", "AUX", "COM1.tsv", "LPT9.cgrid"] {
            let err = st6
                .dispatch("file.open", json!({ "path": bad, "force": true }))
                .unwrap_err();
            assert!(err.contains("Reserved Windows device name"), "bad={bad} err={err}");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ui_wave2_fill_series_all_four_directions() {
        let mut st = StudioState::new_demo();
        st.dispatch("insert.sheet", json!({})).unwrap();

        // Upward numeric series: 1,2 in A3:A4 extends up as -1,0 in A1:A2.
        st.dispatch("cell.set", json!({ "row": 2, "col": 0, "value": "1" })).unwrap();
        st.dispatch("cell.set", json!({ "row": 3, "col": 0, "value": "2" })).unwrap();
        st.dispatch(
            "home.fill_series",
            json!({ "sr0": 2, "sc0": 0, "sr1": 3, "sc1": 0, "tr0": 0, "tc0": 0, "tr1": 3, "tc1": 0 }),
        )
        .unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(0, 0)).map(String::as_str), Some("-1"));
        assert_eq!(st.active_extra().raw_cells.get(&(1, 0)).map(String::as_str), Some("0"));
        assert_eq!(st.sel_r0, 0);
        assert_eq!(st.sel_r1, 3);

        // Leftward fill copies the seed value into columns to the left.
        st.dispatch("cell.set", json!({ "row": 10, "col": 2, "value": "L" })).unwrap();
        st.dispatch(
            "home.fill_series",
            json!({ "sr0": 10, "sc0": 2, "sr1": 10, "sc1": 2, "tr0": 10, "tc0": 0, "tr1": 10, "tc1": 2 }),
        )
        .unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(10, 0)).map(String::as_str), Some("L"));
        assert_eq!(st.active_extra().raw_cells.get(&(10, 1)).map(String::as_str), Some("L"));
        assert_eq!(st.sel_c0, 0);

        // Rightward fill shifts relative formula references.
        st.dispatch("cell.set", json!({ "row": 12, "col": 0, "value": "=A1" })).unwrap();
        st.dispatch(
            "home.fill_series",
            json!({ "sr0": 12, "sc0": 0, "sr1": 12, "sc1": 0, "tr0": 12, "tc0": 0, "tr1": 12, "tc1": 2 }),
        )
        .unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(12, 1)).map(String::as_str), Some("=B1"));
        assert_eq!(st.active_extra().raw_cells.get(&(12, 2)).map(String::as_str), Some("=C1"));

        // Downward fill preserves existing legacy payload shape (only tr1/tc1 supplied).
        st.dispatch("cell.set", json!({ "row": 14, "col": 0, "value": "=A1" })).unwrap();
        st.dispatch(
            "home.fill_series",
            json!({ "sr0": 14, "sc0": 0, "sr1": 14, "sc1": 0, "tr1": 15, "tc1": 0 }),
        )
        .unwrap();
        assert_eq!(st.active_extra().raw_cells.get(&(15, 0)).map(String::as_str), Some("=A2"));
    }

    #[test]
    fn data_safety_wave1_export_numbers_csv_protection_sheets_and_confirm() {
        use crate::studio_helpers::parse_raw_to_cell_value;
        use engine_core::CellValue;

        let dir = std::env::temp_dir().join(format!("cleargrid_wave1_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // C1/C2: exports write copies without changing active path/name/dirty/recent.
        let mut st = StudioState::new_demo();
        st.mark_clean();
        st.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "CHANGED" })).unwrap();
        assert!(st.dirty);
        let path_before = st.file_path.clone();
        let name_before = st.file_name.clone();
        let recent_before = st.recent_files.len();
        let csvp = dir.join("export.csv").to_string_lossy().to_string();
        let xlsxp = dir.join("export.xlsx").to_string_lossy().to_string();
        let cgridp = dir.join("export.cgrid").to_string_lossy().to_string();
        for (cmd, path) in [
            ("file.export_csv", &csvp),
            ("file.export_xlsx", &xlsxp),
            ("file.export_cgrid", &cgridp),
        ] {
            let res = st.dispatch(cmd, json!({ "path": path })).unwrap();
            assert!(res.ok, "{cmd} not ok");
            assert_eq!(st.file_path, path_before, "{cmd} changed file_path");
            assert_eq!(st.file_name, name_before, "{cmd} changed file_name");
            assert!(st.dirty, "{cmd} cleared dirty");
            assert_eq!(st.recent_files.len(), recent_before, "{cmd} changed recent files");
            assert_eq!(res.data.as_ref().unwrap()["exportOnly"], json!(true));
        }
        assert!(std::path::Path::new(&csvp).is_file());
        assert!(std::path::Path::new(&xlsxp).is_file());
        assert!(std::path::Path::new(&cgridp).is_file());

        // C2: cgrid export explicitly lists lossy features while preserving source workbook.
        let mut st_loss = StudioState::new_demo();
        st_loss.mark_clean();
        st_loss.active_extra_mut().meta.entry((0, 0)).or_default().bold = true;
        st_loss.active_extra_mut().cond_rules.push(crate::dto::CondRuleDto {
            id: 1,
            range: "A1:A2".to_owned(),
            preset: "data_bar_blue".to_owned(),
            threshold: "0".to_owned(),
        });
        st_loss.active_extra_mut().data_validations.push(crate::dto::DataValidationDto {
            range: "A1:A2".to_owned(),
            kind: "list".to_owned(),
            operator: "between".to_owned(),
            formula1: "a,b".to_owned(),
            formula2: String::new(),
            show_dropdown: true,
            error_title: String::new(),
            error_message: String::new(),
            allow_blank: true,
        });
        st_loss.dispatch("review.protect_toggle", json!({})).unwrap();
        let loss_cgrid = dir.join("lossy.cgrid").to_string_lossy().to_string();
        let loss_res = st_loss
            .dispatch("file.export_cgrid", json!({ "path": loss_cgrid }))
            .unwrap();
        let loss_msg = loss_res.message.to_lowercase();
        for needle in ["styles", "conditional", "data validation", "sheet protection"] {
            assert!(loss_msg.contains(needle), "cgrid export message missing {needle}: {}", loss_res.message);
        }
        let omitted = loss_res.data.as_ref().unwrap()["omitted"].as_array().unwrap();
        assert!(omitted.len() >= 4);
        assert_eq!(st_loss.file_name, "Monthly_Budget.xlsx");
        assert!(st_loss.dirty);

        // C5: decimal comma, thousands separators, and explicit apostrophe text.
        match parse_raw_to_cell_value("1,5") {
            CellValue::Number(n) => assert!((n - 1.5).abs() < 1e-9, "got {n}"),
            other => panic!("1,5 parsed as {other:?}"),
        }
        match parse_raw_to_cell_value("1,234.56") {
            CellValue::Number(n) => assert!((n - 1234.56).abs() < 1e-9, "got {n}"),
            other => panic!("1,234.56 parsed as {other:?}"),
        }
        match parse_raw_to_cell_value("1,234,567") {
            CellValue::Number(n) => assert!((n - 1_234_567.0).abs() < 1e-9, "got {n}"),
            other => panic!("1,234,567 parsed as {other:?}"),
        }
        match parse_raw_to_cell_value("'123") {
            CellValue::Text(s) => assert_eq!(s, "123"),
            other => panic!("'123 parsed as {other:?}"),
        }

        // C6/C12 + H3: cp1251 semicolon CSV, embedded quote, and formula-injection safe text.
        let cp1251_bytes: Vec<u8> = "Имя;Число\nfoo\"bar;42\n=1+1;ok\n"
            .chars()
            .map(|c| {
                if c.is_ascii() {
                    c as u8
                } else if ('А'..='Я').contains(&c) {
                    0xC0 + (c as u32 - 0x0410) as u8
                } else if ('а'..='я').contains(&c) {
                    0xE0 + (c as u32 - 0x0430) as u8
                } else {
                    b'?'
                }
            })
            .collect();
        let cp1251_path = dir.join("cp1251.csv").to_string_lossy().to_string();
        std::fs::write(&cp1251_path, &cp1251_bytes).unwrap();
        let mut st_csv = StudioState::new_demo();
        st_csv.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "DIRTY" })).unwrap();
        // H3: dirty workbook requires confirmation before open.
        let blocked = st_csv.dispatch("file.open", json!({ "path": cp1251_path })).unwrap();
        assert!(!blocked.ok);
        assert_eq!(blocked.data.as_ref().unwrap()["needsConfirmation"], json!(true));
        assert_eq!(st_csv.active_sheet, "Budget");
        // H3: force: true executes the open.
        let opened = st_csv
            .dispatch("file.open", json!({ "path": cp1251_path, "force": true }))
            .unwrap();
        assert!(opened.ok);
        let ex = st_csv.active_extra();
        assert_eq!(ex.raw_cells.get(&(0, 0)).map(String::as_str), Some("Имя"));
        assert_eq!(ex.raw_cells.get(&(0, 1)).map(String::as_str), Some("Число"));
        assert_eq!(ex.raw_cells.get(&(1, 0)).map(String::as_str), Some("foo\"bar"));
        assert_eq!(ex.raw_cells.get(&(1, 1)).map(String::as_str), Some("42"));
        assert_eq!(ex.raw_cells.get(&(2, 0)).map(String::as_str), Some("'=1+1"));
        let snap_csv = st_csv.snapshot();
        let a3 = snap_csv.cells.iter().find(|c| c.addr == "A3").unwrap();
        assert_eq!(a3.display, "=1+1");
        assert!(!a3.is_formula);
        assert_eq!(a3.kind, "text");
        // H3: dirty new workbook requires confirmation; force executes.
        let st_new = &mut st_csv;
        st_new.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "X" })).unwrap();
        assert!(st_new.dirty);
        let blocked_new = st_new.dispatch("file.new_blank", json!({})).unwrap();
        assert!(!blocked_new.ok);
        assert_eq!(blocked_new.data.as_ref().unwrap()["needsConfirmation"], json!(true));
        assert_eq!(
            st_new.active_extra().raw_cells.get(&(0, 0)).map(String::as_str),
            Some("X"),
            "blocked new_blank must keep the current workbook"
        );
        let forced_new = st_new.dispatch("file.new_blank", json!({ "force": true })).unwrap();
        assert!(forced_new.ok);
        assert_eq!(st_new.active_sheet, "Sheet1");
        assert!(!st_new.dirty);
        assert!(st_new.active_extra().raw_cells.is_empty());

        // C9 + C8: sheet name validation, quoted rename rewrite + recalc, delete -> #REF! + recalc.
        let mut st_sheets = StudioState::new_demo();
        st_sheets.dispatch("insert.sheet", json!({})).unwrap();
        let sh2 = st_sheets.active_sheet.clone();
        assert!(st_sheets
            .dispatch("sheet.rename", json!({ "oldName": sh2, "newName": "budget" }))
            .is_err());
        let too_long = "A".repeat(32);
        assert!(st_sheets
            .dispatch("sheet.rename", json!({ "oldName": sh2, "newName": too_long }))
            .is_err());
        for bad in ["a[b", "a]b", "a:b", "a*b", "a?b", "a/b", "a\\b", "History", "history"] {
            assert!(
                st_sheets
                    .dispatch("sheet.rename", json!({ "oldName": sh2, "newName": bad }))
                    .is_err(),
                "bad name accepted: {bad}"
            );
        }
        st_sheets.dispatch("sheet.select", json!({ "name": sh2 })).unwrap();
        st_sheets.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "21" })).unwrap();
        st_sheets.dispatch("sheet.select", json!({ "name": "Budget" })).unwrap();
        st_sheets.dispatch("cell.set", json!({ "row": 40, "col": 0, "value": format!("={sh2}!A1") })).unwrap();
        st_sheets
            .dispatch("sheet.rename", json!({ "oldName": sh2, "newName": "New Name" }))
            .unwrap();
        assert_eq!(
            st_sheets.active_extra().raw_cells.get(&(40, 0)).map(String::as_str),
            Some("='New Name'!A1")
        );
        match st_sheets.calc_cache.get("Budget").and_then(|m| m.get(&(40, 0))) {
            Some(CellValue::Number(n)) => assert!((n - 21.0).abs() < 1e-9),
            other => panic!("rename recalc expected 21, got {other:?}"),
        }
        st_sheets
            .dispatch("sheet.delete", json!({ "name": "New Name" }))
            .unwrap();
        let budget = st_sheets.extras.get("Budget").unwrap();
        assert_eq!(budget.raw_cells.get(&(40, 0)).map(String::as_str), Some("=#REF!"));
        match st_sheets.calc_cache.get("Budget").and_then(|m| m.get(&(40, 0))) {
            Some(CellValue::Error(engine_core::CellError::Ref)) => {}
            other => panic!("delete recalc expected #REF!, got {other:?}"),
        }

        // C7: protect_toggle preserves protection XML and allows explicitly unlocked cells.
        let mut st_prot = StudioState::new_demo();
        let original_xml = "<sheetProtection sheet=\"1\" algorithmName=\"SHA-512\" hashValue=\"abc\" saltValue=\"def\" spinCount=\"100000\"/>";
        st_prot.active_extra_mut().protected = true;
        st_prot.active_extra_mut().pkg_sheet_protection_xml = Some(std::sync::Arc::new(original_xml.to_owned()));
        st_prot.dispatch("review.protect_toggle", json!({})).unwrap();
        assert!(!st_prot.active_extra().protected);
        let off_xml = st_prot
            .active_extra()
            .pkg_sheet_protection_xml
            .as_deref()
            .expect("protection XML erased on unprotect");
        assert!(off_xml.contains("hashValue=\"abc\""));
        assert!(off_xml.contains("saltValue=\"def\""));
        assert!(off_xml.contains("sheet=\"0\""));
        st_prot.dispatch("review.protect_toggle", json!({})).unwrap();
        assert!(st_prot.active_extra().protected);
        let on_xml = st_prot
            .active_extra()
            .pkg_sheet_protection_xml
            .as_deref()
            .unwrap();
        assert!(on_xml.contains("hashValue=\"abc\""));
        assert!(on_xml.contains("sheet=\"1\""));
        st_prot
            .active_extra_mut()
            .meta
            .entry((1, 1))
            .or_default()
            .locked = false;
        st_prot.dispatch("cell.select", json!({ "row": 1, "col": 1 })).unwrap();
        st_prot
            .dispatch("cell.set", json!({ "row": 1, "col": 1, "value": "unlocked" }))
            .unwrap();
        assert!(st_prot
            .dispatch("home.apply_format", json!({ "bold": true }))
            .is_ok());
        st_prot.dispatch("cell.select", json!({ "row": 0, "col": 0 })).unwrap();
        assert!(st_prot
            .dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "locked" }))
            .is_err());
        assert!(st_prot
            .dispatch("sheet.rename", json!({ "oldName": st_prot.active_sheet, "newName": "Nope" }))
            .is_err());
        assert!(st_prot
            .dispatch("sheet.delete", json!({ "name": st_prot.active_sheet }))
            .is_err());

        // C4: cut defers deletion until paste, clears source metadata on paste, and large selection >100k keeps TSV grid structure.
        let mut st_cut = StudioState::new_demo();
        st_cut.dispatch("file.new_blank", json!({})).unwrap();
        st_cut.dispatch("home.apply_format", json!({ "bold": true })).unwrap();
        assert!(st_cut.active_extra().meta.contains_key(&(0, 0)));
        st_cut.dispatch("home.cut", json!({})).unwrap();
        assert!(st_cut.active_extra().meta.contains_key(&(0, 0)));
        st_cut.dispatch("cell.select", json!({ "row": 0, "col": 1 })).unwrap();
        st_cut.dispatch("home.paste", json!({})).unwrap();
        assert!(!st_cut.active_extra().meta.contains_key(&(0, 0)));
        assert!(st_cut.active_extra().meta.get(&(0, 1)).is_some_and(|m| m.bold));

        let mut st_tsv = StudioState::new_demo();
        st_tsv.dispatch("file.new_blank", json!({})).unwrap();
        st_tsv.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "a" })).unwrap();
        st_tsv.dispatch("cell.set", json!({ "row": 2, "col": 2, "value": "b" })).unwrap();
        st_tsv
            .dispatch("cell.select", json!({ "row": 0, "col": 0, "rowEnd": 316, "colEnd": 316 }))
            .unwrap();
        let copied = st_tsv.dispatch("home.copy", json!({})).unwrap();
        let tsv = copied.data.as_ref().unwrap()["tsv"].as_str().unwrap();
        let lines: Vec<&str> = tsv.split('\n').collect();
        assert_eq!(lines.len(), 317);
        assert_eq!(lines[0].split('\t').count(), 317);
        let row2: Vec<&str> = lines[2].split('\t').collect();
        assert_eq!(row2.len(), 317);
        assert_eq!(row2[2], "b");
        assert!(row2[0].is_empty() && row2[1].is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wave3_arch_delta_undo_ipc_search_and_stats() {
        let mut st = StudioState::new_demo();
        st.dispatch("file.new_blank", json!({})).unwrap();
        st.dispatch("cell.set", json!({ "row": 0, "col": 0, "value": "10" })).unwrap();
        assert!(st.undo_stack.back().unwrap().is_delta(), "cell.set must push delta undo");
        st.dispatch("home.bold", json!({})).unwrap();
        assert!(st.undo_stack.back().unwrap().is_delta(), "home.bold must push delta undo");
        st.dispatch("home.undo", json!({})).unwrap();
        assert!(!st.active_extra().meta.get(&(0, 0)).is_some_and(|m| m.bold));
        st.dispatch("home.redo", json!({})).unwrap();
        assert!(st.active_extra().meta.get(&(0, 0)).is_some_and(|m| m.bold));

        // Chart move uses compact ChartDelta.
        st.dispatch("insert.chart_bar", json!({ "title": "Wave3" })).unwrap();
        let ch_id = st.active_extra().charts[0].id;
        st.dispatch("insert.chart_move", json!({ "id": ch_id, "x": 200.0, "y": 90.0 })).unwrap();
        assert!(st.undo_stack.back().unwrap().is_delta(), "chart_move must push delta undo");
        st.dispatch("home.undo", json!({})).unwrap();
        assert_ne!(st.active_extra().charts[0].x, 200.0);

        // Split IPC: i18n bundle, selection delta, viewport patch.
        let i18n = st.i18n_bundle();
        assert_eq!(i18n.locales.len(), 9);
        assert!(!i18n.ui_strings.is_empty());

        let delta = st.dispatch_select_delta(&json!({ "row": 0, "col": 0 })).unwrap();
        assert_eq!(delta.active_addr, "A1");
        assert_eq!(delta.active_formula, "10");

        let vp = st.viewport_patch(0, 0, 2, 2);
        assert!(vp.cells.iter().any(|c| c.addr == "A1"));

        // Search in formulas vs values + case sensitivity.
        st.dispatch("cell.set", json!({ "row": 1, "col": 0, "value": "=A1+5" })).unwrap();
        let in_f = st.search_cells_in("A1", true, "formulas");
        assert!(in_f.iter().any(|m| m.addr == "A2"));
        let in_v = st.search_cells_in("15", true, "values");
        assert!(in_v.iter().any(|m| m.addr == "A2"));
        let miss_f = st.search_cells_in("15", true, "formulas");
        assert!(miss_f.iter().all(|m| m.addr != "A2"));
        let miss_cs = st.search_cells_in("a1", true, "formulas");
        assert!(miss_cs.is_empty());

        // Stats cover beyond 200x50 and report min/max cleanly.
        st.dispatch("cell.set", json!({ "row": 250, "col": 60, "value": "99" })).unwrap();
        st.dispatch("cell.select", json!({ "row": 0, "col": 0, "rowEnd": 250, "colEnd": 60 })).unwrap();
        let snap = st.snapshot();
        assert_eq!(snap.stats.num_count, 3);
        assert_eq!(snap.stats.min, 10.0);
        assert_eq!(snap.stats.max, 99.0);
        assert!(!snap.stats.truncated);
    }
}
