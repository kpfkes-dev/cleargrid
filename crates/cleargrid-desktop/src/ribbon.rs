#![forbid(unsafe_code)]

//! Ribbon tabs, unified dense Home instrument panel, title/quick-access bar,
//! and fullscreen `File` Backstage screen.

use egui::{Align2, CentralPanel, Color32, Context, FontId, Frame, Key, Margin, Pos2, Rect, Sense, Stroke, TopBottomPanel, Vec2};
use engine_core::col_index_to_label;

use crate::app::{cell_font_id, ClearGridApp, Screen};
use crate::app_model::{BorderPreset, HAlign, NumberFmt, PanelKind, PasteMode, VAlign};
use crate::icons::{self, Icon};
use crate::widgets::{self, RibbonItemKind, RibbonItemSpec};

    fn backstage_template_card(
        ui: &mut egui::Ui,
        tokens: &crate::theme::Tokens,
        title: &str,
        sub: &str,
        bars: &[f32],
    ) -> bool {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(178.0, 146.0), Sense::click());
        let bg = if resp.hovered() { tokens.bg_hover } else { tokens.bg_card };
        ui.painter().rect_filled(rect, 8.0, bg);
        ui.painter().rect_stroke(
            rect,
            8.0,
            Stroke::new(1.0, if resp.hovered() { tokens.accent } else { tokens.border }),
            egui::StrokeKind::Inside,
        );
        // Mini-grid preview rendered directly via egui::Painter
        let prev = Rect::from_min_size(Pos2::new(rect.left() + 12.0, rect.top() + 12.0), Vec2::new(154.0, 82.0));
        ui.painter().rect_filled(prev, 3.0, Color32::WHITE);
        ui.painter().rect_stroke(prev, 3.0, Stroke::new(1.0, Color32::from_rgb(0xDC, 0xE0, 0xE5)), egui::StrokeKind::Inside);
        let grid_c = Color32::from_rgb(0xE8, 0xEC, 0xF0);
        for r in 1..6 {
            let y = prev.top() + (prev.height() / 6.0) * r as f32;
            ui.painter().line_segment([Pos2::new(prev.left(), y), Pos2::new(prev.right(), y)], Stroke::new(0.8, grid_c));
        }
        for c in 1..4 {
            let x = prev.left() + (prev.width() / 4.0) * c as f32;
            ui.painter().line_segment([Pos2::new(x, prev.top()), Pos2::new(x, prev.bottom())], Stroke::new(0.8, grid_c));
        }
        if !bars.is_empty() {
            let hdr = Rect::from_min_size(prev.min, Vec2::new(prev.width(), prev.height() / 6.0));
            ui.painter().rect_filled(hdr, 0.0, Color32::from_rgba_unmultiplied(tokens.accent.r(), tokens.accent.g(), tokens.accent.b(), 36));
            for (i, &frac) in bars.iter().enumerate().take(5) {
                let y = prev.top() + (prev.height() / 6.0) * (i as f32 + 1.25);
                let bw = (prev.width() * 0.56 * frac.clamp(0.15, 1.0)).max(12.0);
                let br = Rect::from_min_size(Pos2::new(prev.left() + 42.0, y), Vec2::new(bw, 6.0));
                ui.painter().rect_filled(br, 2.0, tokens.accent);
            }
        }
        ui.painter().text(
            Pos2::new(rect.left() + 12.0, rect.bottom() - 34.0),
            Align2::LEFT_CENTER,
            title,
            cell_font_id(12.5, true, false),
            tokens.text_primary,
        );
        ui.painter().text(
            Pos2::new(rect.left() + 12.0, rect.bottom() - 16.0),
            Align2::LEFT_CENTER,
            sub,
            FontId::proportional(10.5),
            tokens.text_secondary,
        );
        resp.clicked()
    }

    pub fn draw_backstage_screen(app: &mut ClearGridApp, ctx: &Context) {
        let t = app.tokens;
        let loc = i18n_locales::locale_spec(&app.model.app_settings.locale).code;
        let tr = |k: &'static str| i18n_locales::ui_text(loc, k);

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            app.screen = Screen::Grid;
            return;
        }

        // Keep SettingsDialogState synced while viewing Backstage -> Options
        if app.backstage_section == 7 {
            if !app.settings_dialog.open {
                app.settings_dialog.app = app.model.app_settings.clone();
                app.settings_dialog.wb = app.model.wb_settings.clone();
                app.settings_dialog.allow_plugins = app.model.allow_plugins;
                app.settings_dialog.allow_vba = app.model.allow_vba;
                app.settings_dialog.spell_check = app.model.spell_check;
                app.settings_dialog.a11y_hints = app.model.a11y_hints;
                app.settings_dialog.open = true;
            }
        }

        egui::SidePanel::left("backstage_rail")
            .exact_width(214.0)
            .resizable(false)
            .frame(Frame::new().fill(t.accent).inner_margin(Margin::same(12)))
            .show(ctx, |ui| {
                let (back_r, back_resp) = ui.allocate_exact_size(Vec2::new(190.0, 32.0), Sense::click());
                if back_resp.hovered() {
                    ui.painter().rect_filled(back_r, 5.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28));
                }
                ui.painter().text(
                    Pos2::new(back_r.left() + 10.0, back_r.center().y),
                    Align2::LEFT_CENTER,
                    "<-  Back to Sheet",
                    cell_font_id(12.5, true, false),
                    t.text_on_accent,
                );
                if back_resp.clicked() {
                    app.settings_dialog.open = false;
                    app.screen = Screen::Grid;
                }
                ui.add_space(10.0);
                let items: &[(usize, Icon, &str)] = &[
                    (0, Icon::Home, "Home"),
                    (1, Icon::Info, "Info"),
                    (2, Icon::NewFile, "New"),
                    (3, Icon::Open, "Open"),
                    (4, Icon::Save, "Save As"),
                    (5, Icon::Export, "Export"),
                    (6, Icon::Print, "Print"),
                ];
                for &(idx, ic, lbl) in items {
                    let active = app.backstage_section == idx;
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(190.0, 34.0), Sense::click());
                    if active {
                        ui.painter().rect_filled(r, 5.0, Color32::from_rgba_unmultiplied(255, 255, 255, 44));
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, 5.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22));
                    }
                    icons::draw(ui.painter(), ic, Rect::from_center_size(Pos2::new(r.left() + 18.0, r.center().y), Vec2::splat(16.0)), t.text_on_accent);
                    ui.painter().text(
                        Pos2::new(r.left() + 36.0, r.center().y),
                        Align2::LEFT_CENTER,
                        lbl,
                        if active { cell_font_id(13.0, true, false) } else { FontId::proportional(13.0) },
                        t.text_on_accent,
                    );
                    if resp.clicked() {
                        app.backstage_section = idx;
                        app.settings_dialog.open = false;
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(
                        egui::RichText::new("ClearGrid v1.3.0 • Esc to return")
                            .size(10.0)
                            .color(Color32::from_rgba_unmultiplied(255, 255, 255, 190)),
                    );
                    ui.add_space(6.0);
                    let active = app.backstage_section == 7;
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(190.0, 34.0), Sense::click());
                    if active {
                        ui.painter().rect_filled(r, 5.0, Color32::from_rgba_unmultiplied(255, 255, 255, 44));
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, 5.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22));
                    }
                    icons::draw(ui.painter(), Icon::Settings, Rect::from_center_size(Pos2::new(r.left() + 18.0, r.center().y), Vec2::splat(16.0)), t.text_on_accent);
                    ui.painter().text(
                        Pos2::new(r.left() + 36.0, r.center().y),
                        Align2::LEFT_CENTER,
                        tr("start_options"),
                        if active { cell_font_id(13.0, true, false) } else { FontId::proportional(13.0) },
                        t.text_on_accent,
                    );
                    if resp.clicked() {
                        app.backstage_section = 7;
                    }
                });
            });

        CentralPanel::default()
            .frame(Frame::new().fill(t.bg_window).inner_margin(Margin::same(28)))
            .show(ctx, |ui| {
                match app.backstage_section {
                    // 0 = Home (templates with mini-grid previews + recent/pinned search)
                    0 => {
                        ui.label(egui::RichText::new("Home").font(cell_font_id(22.0, true, false)).color(t.text_primary));
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if backstage_template_card(ui, &t, tr("tpl_blank"), tr("tpl_blank_sub"), &[]) {
                                let _ = app.run_command(ctx, "file.new", "");
                            }
                            ui.add_space(10.0);
                            if backstage_template_card(ui, &t, tr("tpl_budget"), tr("tpl_budget_sub"), &[0.6, 0.9, 0.45, 0.78, 0.35]) {
                                app.model.load_template("budget");
                                app.screen = Screen::Grid;
                                app.sync_formula_bar();
                            }
                            ui.add_space(10.0);
                            if backstage_template_card(ui, &t, tr("tpl_tracker"), tr("tpl_tracker_sub"), &[0.4, 0.75, 0.95, 0.5, 0.82]) {
                                app.model.load_template("tracker");
                                app.screen = Screen::Grid;
                                app.sync_formula_bar();
                            }
                            ui.add_space(10.0);
                            if backstage_template_card(ui, &t, tr("tpl_schedule"), tr("tpl_schedule_sub"), &[0.85, 0.3, 0.65, 0.92, 0.55]) {
                                app.model.load_template("schedule");
                                app.screen = Screen::Grid;
                                app.sync_formula_bar();
                            }
                        });
                        ui.add_space(18.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Recent").font(cell_font_id(15.0, true, false)).color(t.text_primary));
                            ui.add_space(16.0);
                            ui.add(egui::TextEdit::singleline(&mut app.start_search).desired_width(240.0).hint_text("Search recent workbooks..."));
                        });
                        ui.add_space(8.0);
                        let q = app.start_search.to_lowercase();
                        let matches: Vec<_> = app
                            .model
                            .recent_files
                            .iter()
                            .filter(|e| q.is_empty() || e.name.to_lowercase().contains(&q) || e.subtitle.to_lowercase().contains(&q))
                            .cloned()
                            .collect();
                        if matches.is_empty() {
                            ui.label(egui::RichText::new(tr("start_no_recent")).color(t.text_secondary));
                        } else {
                            for e in matches {
                                if ui.button(format!("{} — {}", e.name, e.subtitle)).clicked() {
                                    if app.model.open_file(&e.path).is_ok() {
                                        app.screen = Screen::Grid;
                                        app.sync_formula_bar();
                                    }
                                }
                            }
                        }
                    }
                    // 1 = Info
                    1 => {
                        let formula_count = app.model.raw_cells.values().filter(|v| v.starts_with('=')).count();
                        let error_count = app
                            .model
                            .raw_cells
                            .keys()
                            .filter(|&&(r, c)| app.model.display_of(r, c).starts_with('#'))
                            .count();
                        let max_r = app.model.raw_cells.keys().map(|&(r, _)| r).max().unwrap_or(0);
                        let max_c = app.model.raw_cells.keys().map(|&(_, c)| c).max().unwrap_or(0);
                        ui.label(egui::RichText::new("Workbook Info").font(cell_font_id(22.0, true, false)).color(t.text_primary));
                        ui.add_space(12.0);
                        Frame::new()
                            .fill(t.bg_card)
                            .stroke(Stroke::new(1.0, t.border))
                            .corner_radius(6.0)
                            .inner_margin(Margin::same(16))
                            .show(ui, |ui| {
                                egui::Grid::new("backstage_info_grid")
                                    .num_columns(2)
                                    .spacing([28.0, 8.0])
                                    .show(ui, |ui| {
                                        let file_lbl = app
                                            .model
                                            .active_file
                                            .as_ref()
                                            .and_then(|p| p.file_name())
                                            .and_then(|s| s.to_str())
                                            .unwrap_or("Untitled (unsaved)");
                                        for (k, v) in [
                                            ("File Name", file_lbl.to_owned()),
                                            ("Active Sheet", app.model.sheet_name.clone()),
                                            ("Sheets", app.model.sheet_names.len().to_string()),
                                            ("Populated Cells", app.model.raw_cells.len().to_string()),
                                            ("Used Bounds", format!("{max_r} rows x {max_c} cols")),
                                            ("Formulas", formula_count.to_string()),
                                            ("Errors", error_count.to_string()),
                                            ("Risk Score", app.model.risk_report.risk_score.to_string()),
                                            ("Calc Engine", "ECMA-376 • 505 built-in functions".to_owned()),
                                        ] {
                                            ui.label(egui::RichText::new(k).size(12.0).color(t.text_secondary));
                                            ui.label(egui::RichText::new(v).font(cell_font_id(12.0, true, false)).color(t.text_primary));
                                            ui.end_row();
                                        }
                                    });
                            });
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if ui.button("Run Risk Audit").clicked() {
                                app.model.toggle_risk_panel();
                                app.screen = Screen::Grid;
                            }
                            if ui.button("Open Workbook...").clicked() {
                                app.open_file_dialog();
                            }
                            if ui.button("Save Workbook").clicked() {
                                app.save_file_dialog();
                            }
                        });
                    }
                    // 2 = New
                    2 => {
                        ui.label(egui::RichText::new("New Workbook").font(cell_font_id(22.0, true, false)).color(t.text_primary));
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if backstage_template_card(ui, &t, tr("tpl_blank"), tr("tpl_blank_sub"), &[]) {
                                let _ = app.run_command(ctx, "file.new", "");
                            }
                            ui.add_space(10.0);
                            if backstage_template_card(ui, &t, tr("tpl_budget"), tr("tpl_budget_sub"), &[0.6, 0.9, 0.45, 0.78, 0.35]) {
                                app.model.load_template("budget");
                                app.screen = Screen::Grid;
                                app.sync_formula_bar();
                            }
                            ui.add_space(10.0);
                            if backstage_template_card(ui, &t, tr("tpl_tracker"), tr("tpl_tracker_sub"), &[0.4, 0.75, 0.95, 0.5, 0.82]) {
                                app.model.load_template("tracker");
                                app.screen = Screen::Grid;
                                app.sync_formula_bar();
                            }
                            ui.add_space(10.0);
                            if backstage_template_card(ui, &t, tr("tpl_schedule"), tr("tpl_schedule_sub"), &[0.85, 0.3, 0.65, 0.92, 0.55]) {
                                app.model.load_template("schedule");
                                app.screen = Screen::Grid;
                                app.sync_formula_bar();
                            }
                        });
                    }
                    // 3 = Open
                    3 => {
                        ui.label(egui::RichText::new("Open Workbook").font(cell_font_id(22.0, true, false)).color(t.text_primary));
                        ui.add_space(10.0);
                        if ui.button("Browse (.xlsx / .cgrid)...").clicked() {
                            app.open_file_dialog();
                        }
                        ui.add_space(12.0);
                        if app.model.recent_files.is_empty() {
                            ui.label(egui::RichText::new(tr("start_no_recent")).color(t.text_secondary));
                        } else {
                            let mut open_path = None;
                            for e in &app.model.recent_files {
                                if ui.button(format!("{} — {}", e.name, e.subtitle)).clicked() {
                                    open_path = Some(e.path.clone());
                                }
                            }
                            if let Some(p) = open_path {
                                if app.model.open_file(&p).is_ok() {
                                    app.screen = Screen::Grid;
                                    app.sync_formula_bar();
                                }
                            }
                        }
                    }
                    // 4 = Save As
                    4 => {
                        ui.label(egui::RichText::new("Save As").font(cell_font_id(22.0, true, false)).color(t.text_primary));
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new("Save the active workbook with full formulas, comments, conditional formatting, charts, column widths, AutoFilter, and freeze panes.").color(t.text_secondary));
                        ui.add_space(12.0);
                        if ui.button("Save Workbook (.xlsx / .cgrid)...").clicked() {
                            app.save_file_dialog();
                        }
                    }
                    // 5 = Export (.xlsx, .cgrid, .csv, .tsv)
                    5 => {
                        ui.label(egui::RichText::new("Export").font(cell_font_id(22.0, true, false)).color(t.text_primary));
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 8.0;
                            if ui.add_sized(Vec2::new(280.0, 32.0), egui::Button::new("Export Excel Workbook (.xlsx)")).clicked() {
                                if let Some(path) = rfd::FileDialog::new().add_filter("Excel Workbook", &["xlsx"]).set_file_name("export.xlsx").save_file() {
                                    match app.model.save_file(&path) {
                                        Ok(()) => app.model.status_msg = format!("Exported XLSX to {}", path.display()),
                                        Err(e) => app.model.status_msg = format!("XLSX export error: {e}"),
                                    }
                                }
                            }
                            if ui.add_sized(Vec2::new(280.0, 32.0), egui::Button::new("Export ClearGrid Snapshot (.cgrid)")).clicked() {
                                if let Some(path) = rfd::FileDialog::new().add_filter("ClearGrid", &["cgrid"]).set_file_name("export.cgrid").save_file() {
                                    match app.model.save_file(&path) {
                                        Ok(()) => app.model.status_msg = format!("Exported CGRID to {}", path.display()),
                                        Err(e) => app.model.status_msg = format!("CGRID export error: {e}"),
                                    }
                                }
                            }
                            for (lbl, ext, sep) in [
                                ("Export CSV (.csv)", "csv", ","),
                                ("Export TSV (.tsv)", "tsv", "\t"),
                            ] {
                                if ui.add_sized(Vec2::new(280.0, 32.0), egui::Button::new(lbl)).clicked() {
                                    if let Some(path) = rfd::FileDialog::new().add_filter(ext, &[ext]).set_file_name(format!("export.{ext}")).save_file() {
                                        let max_r = app.model.raw_cells.keys().map(|&(r, _)| r).max().unwrap_or(1);
                                        let max_c = app.model.raw_cells.keys().map(|&(_, c)| c).max().unwrap_or(1);
                                        let mut lines = Vec::with_capacity(max_r as usize);
                                        for r in 1..=max_r {
                                            let row_s: Vec<String> = (1..=max_c).map(|c| app.model.display_of(r, c)).collect();
                                            lines.push(row_s.join(sep));
                                        }
                                        match std::fs::write(&path, lines.join("\n")) {
                                            Ok(()) => app.model.status_msg = format!("Exported {ext} to {}", path.display()),
                                            Err(e) => app.model.status_msg = format!("{ext} export error: {e}"),
                                        }
                                    }
                                }
                            }
                        });
                    }
                    // 6 = Print
                    6 => {
                        ui.label(egui::RichText::new("Print & Page Setup").font(cell_font_id(22.0, true, false)).color(t.text_primary));
                        ui.add_space(12.0);
                        if ui.button("Open Print Preview...").clicked() {
                            app.print_dialog.open = true;
                            app.screen = Screen::Grid;
                        }
                    }
                    // 7 = Embedded Options (all 12 categories + 9 i18n-locales)
                    _ => {
                        ui.label(egui::RichText::new("Options").font(cell_font_id(22.0, true, false)).color(t.text_primary));
                        ui.add_space(10.0);
                        let (applied, _) = crate::dialogs::draw_settings_pane(ui, &t, &mut app.settings_dialog, true);
                        if applied {
                            app.apply_settings_from_dialog(ctx);
                        }
                    }
                }
            });
    }


pub fn draw_ribbon_and_title(app: &mut ClearGridApp, ctx: &Context) {
    let t = app.tokens;
        TopBottomPanel::top("menu_bar")
            .exact_height(32.0)
            .frame(Frame::new().fill(t.bg_window).inner_margin(Margin::symmetric(12, 3)))
            .show(ctx, |ui| {
                let bar_r = ui.max_rect();
                ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                ui.visuals_mut().widgets.inactive.bg_fill = Color32::TRANSPARENT;
                ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;

                // Centered workbook title
                let fname = app
                    .model
                    .active_file
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
                    .unwrap_or("Untitled");
                ui.painter().text(
                    bar_r.center(),
                    Align2::CENTER_CENTER,
                    fname,
                    cell_font_id(12.5, true, false),
                    t.text_primary,
                );

                ui.horizontal_centered(|ui| {
                    // Compact AutoSave pill toggle switch (label + capsule with sliding thumb)
                    ui.label(
                        egui::RichText::new("AutoSave")
                            .size(11.0)
                            .color(if app.autosave { t.text_primary } else { t.text_secondary }),
                    );
                    let (sw_r, sw_resp) = ui.allocate_exact_size(Vec2::new(32.0, 17.0), Sense::click());
                    let track_fill = if app.autosave { t.accent } else { t.bg_hover };
                    ui.painter().rect_filled(sw_r, 8.5, track_fill);
                    ui.painter().rect_stroke(
                        sw_r,
                        8.5,
                        Stroke::new(1.0, if app.autosave { t.accent } else { t.border }),
                        egui::StrokeKind::Inside,
                    );
                    let thumb_x = if app.autosave { sw_r.right() - 8.5 } else { sw_r.left() + 8.5 };
                    ui.painter().circle_filled(
                        Pos2::new(thumb_x, sw_r.center().y),
                        6.0,
                        if app.autosave { t.text_on_accent } else { t.bg_card },
                    );
                    if sw_resp.on_hover_text("Toggle AutoSave").clicked() {
                        let _ = app.run_command(ctx, "file.autosave", "");
                    }
                    ui.add_space(6.0);
                    for (ic, tip, cmd) in [
                        (Icon::Save, "Save (Ctrl+S)", "file.save"),
                        (Icon::Undo, "Undo (Ctrl+Z)", "home.undo"),
                        (Icon::Redo, "Redo (Ctrl+Y)", "home.redo"),
                    ] {
                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(r, 4.0, t.bg_hover);
                        }
                        icons::draw(ui.painter(), ic, r.shrink(4.0), t.icon_primary);
                        if resp.on_hover_text(tip).clicked() {
                            let _ = app.run_command(ctx, cmd, "");
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (theme_r, theme_resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                        if theme_resp.hovered() {
                            ui.painter().rect_filled(theme_r, 4.0, t.bg_hover);
                        }
                        icons::draw(ui.painter(), Icon::SunMoon, theme_r.shrink(4.0), t.icon_primary);
                        if theme_resp.on_hover_text("Toggle Light / Dark theme").clicked() {
                            let _ = app.run_command(ctx, "view.theme_toggle", "");
                        }
                        let risk = app.model.risk_report.risk_score;
                        let risk_col = if risk >= 50 {
                            t.danger
                        } else if risk > 0 {
                            t.warning
                        } else {
                            t.accent
                        };
                        let risk_btn = egui::Button::new(
                            egui::RichText::new(format!("RISK {risk}"))
                                .size(10.5)
                                .strong()
                                .color(t.text_on_accent),
                        )
                        .fill(risk_col)
                        .corner_radius(4.0)
                        .min_size(Vec2::new(50.0, 20.0));
                        if ui.add(risk_btn).on_hover_text("Click to inspect risk audit").clicked() {
                            let _ = app.run_command(ctx, "review.risk", "");
                        }
                        let search_btn = egui::Button::new(
                            egui::RichText::new("Search  Ctrl+K")
                                .size(11.0)
                                .color(t.text_secondary),
                        )
                        .fill(t.bg_input)
                        .stroke(Stroke::new(1.0, t.border))
                        .corner_radius(4.0)
                        .min_size(Vec2::new(112.0, 20.0));
                        if ui.add(search_btn).on_hover_text("Open Command Palette (Ctrl+K)").clicked() {
                            let _ = app.run_command(ctx, "file.search", "");
                        }
                    });
                });
            });

        // 2. Ribbon tabs + unified dense grouped ribbon body
        let tabs = widgets::ribbon_tabs();
        TopBottomPanel::top("ribbon_tabs")
            .exact_height(32.0)
            .frame(Frame::new().fill(t.bg_window).inner_margin(Margin { left: 12, right: 12, top: 2, bottom: 0 }))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (idx, (name, _)) in tabs.iter().enumerate() {
                        let active = app.active_ribbon_tab == idx;
                        let font = if active {
                            cell_font_id(13.5, true, false)
                        } else {
                            FontId::proportional(13.5)
                        };
                        let tw = ui.painter().layout_no_wrap((*name).to_owned(), font.clone(), t.text_primary).size().x;
                        let tab_w = (tw + 20.0).max(48.0);
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(tab_w, 28.0), Sense::click());
                        if resp.hovered() && !active {
                            ui.painter().rect_filled(rect.shrink2(Vec2::new(2.0, 3.0)), 5.0, t.bg_hover);
                        }
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            *name,
                            font,
                            if active { t.text_primary } else { t.text_secondary },
                        );
                        if active {
                            let bar = Rect::from_center_size(
                                Pos2::new(rect.center().x, rect.bottom() - 2.0),
                                Vec2::new(tw.clamp(20.0, 42.0), 3.0),
                            );
                            ui.painter().rect_filled(bar, 1.5, t.accent);
                        }
                        if resp.clicked() {
                            if idx == 0 {
                                app.screen = Screen::Backstage;
                            } else {
                                if app.active_ribbon_tab != idx {
                                    app.ribbon_scroll_x = 0.0;
                                }
                                app.active_ribbon_tab = idx;
                            }
                        }
                    }
                });
            });

        let active_items: &'static [RibbonItemSpec] = tabs
            .get(app.active_ribbon_tab)
            .map(|(_, items)| *items)
            .unwrap_or(&[]);

        TopBottomPanel::top("ribbon_body")
            .exact_height(94.0)
            .frame(
                Frame::new()
                    .fill(t.bg_window)
                    .inner_margin(Margin { left: 10, right: 10, top: 2, bottom: 4 }),
            )
            .show(ctx, |ui| {
                let card = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), 88.0));
                ui.painter().rect_filled(card, 10.0, t.bg_ribbon);
                ui.painter().rect_stroke(card, 10.0, Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
                let inner = card.shrink2(Vec2::new(10.0, 6.0));
                let mut scroll_content_w = inner.width();
                let mut cur_offset_x = app.ribbon_scroll_x;
                ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                    let sa_out = egui::ScrollArea::horizontal()
                        .id_salt(("ribbon_scroll", app.active_ribbon_tab))
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .horizontal_scroll_offset(app.ribbon_scroll_x)
                        .show(ui, |ui| {
                            if app.active_ribbon_tab == 1 {
                                draw_dense_home_ribbon(app, ctx, ui);
                                return;
                            }
                            let tab_idx = app.active_ribbon_tab;
                            let mut fired: Option<&'static str> = None;
                            let active_style = app.model.style_of(app.selection.active_row, app.selection.active_col);
                            ui.horizontal(|ui| {
                    let groups: Vec<(&'static str, &[RibbonItemSpec])> = match tab_idx {
                        0 => vec![
                            ("Workbook", &active_items[0..3]),
                            ("Workspace", &active_items[4..]),
                        ],
                        2 => vec![
                            ("Tables", &active_items[0..2]),
                            ("Charts", &active_items[3..5]),
                            ("Elements", &active_items[6..10]),
                            ("Text", &active_items[11..]),
                        ],
                        3 => vec![
                            ("Page Setup", &active_items[0..3]),
                            ("Print", &active_items[4..7]),
                            ("Sheet Options", &active_items[8..]),
                        ],
                        4 => vec![
                            ("Function Library", &active_items[0..2]),
                            ("Defined Names", &active_items[3..4]),
                            ("Formula Auditing", &active_items[5..11]),
                            ("Calculation", &active_items[12..]),
                        ],
                        5 => vec![
                            ("Get Data", &active_items[0..1]),
                            ("Sort & Filter", &active_items[2..5]),
                            ("Data Tools", &active_items[6..9]),
                            ("Forecast", &active_items[10..11]),
                            ("Outline", &active_items[12..]),
                        ],
                        6 => vec![
                            ("Comments", &active_items[0..1]),
                            ("Agent Sandbox", &active_items[2..5]),
                            ("Protection", &active_items[6..]),
                        ],
                        7 => vec![
                            ("Workbook Views", &active_items[0..3]),
                            ("Show", &active_items[4..8]),
                            ("Window & Zoom", &active_items[9..]),
                        ],
                        8 => vec![("Drawing Tools", active_items)],
                        9 => vec![("Automation", active_items)],
                        10 => vec![("Help & Info", active_items)],
                        _ => vec![("Actions", active_items)],
                    };
                    for (group_name, group_items) in groups {
                        widgets::ribbon_group(ui, &t, group_name, |ui| {
                            let mut i = 0;
                            while i < group_items.len() {
                                let item = &group_items[i];
                                if item.kind == RibbonItemKind::Separator {
                                    i += 1;
                                    continue;
                                }
                                // Stack consecutive Small items vertically in pairs for crisp density.
                                if item.kind == RibbonItemKind::Small
                                    && i + 1 < group_items.len()
                                    && group_items[i + 1].kind == RibbonItemKind::Small
                                {
                                    let next = &group_items[i + 1];
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        if widgets::small_button(ui, &t, item.icon, item.label, item.width_hint)
                                            .on_hover_text(item.command_id)
                                            .clicked()
                                        {
                                            fired = Some(item.command_id);
                                        }
                                        if widgets::small_button(ui, &t, next.icon, next.label, next.width_hint)
                                            .on_hover_text(next.command_id)
                                            .clicked()
                                        {
                                            fired = Some(next.command_id);
                                        }
                                    });
                                    i += 2;
                                    continue;
                                }
                                let is_active = match item.command_id {
                                    "home.bold" => active_style.bold,
                                    "home.italic" => active_style.italic,
                                    "home.underline" => active_style.underline,
                                    "page.print_grid" => app.print_grid,
                                    "page.print_headers" => app.print_headers,
                                    "page.orientation" => app.landscape,
                                    "data.filter" => app.filter_active,
                                    "formulas.show" => app.show_formulas,
                                    "review.protect" => app.protected,
                                    "review.risk" => app.model.panel_kind == PanelKind::Risk,
                                    "view.gridlines" => app.show_gridlines,
                                    "view.headers" => app.show_headers,
                                    "view.formula_bar" => app.show_formula_bar,
                                    "view.ruler" => app.show_ruler,
                                    "view.freeze" => app.freeze_panes,
                                    "draw.pen" => app.draw_mode == 1,
                                    "automate.record" => app.recording_macro,
                                    "formulas.xray" => app.model.panel_kind == PanelKind::XRay,
                                    "review.pr_diff" => app.model.panel_kind == PanelKind::PrDiff,
                                    _ => false,
                                };
                                match item.kind {
                                    RibbonItemKind::Big => {
                                        if widgets::big_button(ui, &t, item.icon, item.label, is_active)
                                            .on_hover_text(item.command_id)
                                            .clicked()
                                        {
                                            fired = Some(item.command_id);
                                        }
                                    }
                                    RibbonItemKind::Small => {
                                        if widgets::small_button(ui, &t, item.icon, item.label, item.width_hint)
                                            .on_hover_text(item.command_id)
                                            .clicked()
                                        {
                                            fired = Some(item.command_id);
                                        }
                                    }
                                    RibbonItemKind::Toggle => {
                                        if widgets::toggle_button(
                                            ui,
                                            &t,
                                            item.icon,
                                            item.label,
                                            item.width_hint,
                                            is_active,
                                        )
                                        .on_hover_text(item.command_id)
                                        .clicked()
                                        {
                                            fired = Some(item.command_id);
                                        }
                                    }
                                    RibbonItemKind::Split => {
                                        let (main_r, drop_r) = widgets::split_button(ui, &t, item.icon, item.label);
                                        if main_r.on_hover_text(item.command_id).clicked()
                                            || drop_r.on_hover_text(item.command_id).clicked()
                                        {
                                            fired = Some(item.command_id);
                                        }
                                    }
                                    RibbonItemKind::Separator => {}
                                }
                                i += 1;
                            }
                        });
                    }
                    if tab_idx == 9 {
                        let rec_count = app.model.recorded_actions.len();
                        let mut do_replay = false;
                        let mut do_clear = false;
                        widgets::ribbon_group(ui, &t, "Session Macro", |ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                let status_lbl = if app.recording_macro {
                                    format!("REC: {rec_count} step(s)")
                                } else {
                                    format!("{rec_count} step(s) saved")
                                };
                                ui.label(
                                    egui::RichText::new(status_lbl)
                                        .size(11.0)
                                        .color(if app.recording_macro { t.danger } else { t.text_secondary }),
                                );
                                ui.horizontal(|ui| {
                                    if widgets::mini_btn(ui, &t, "Replay", 54.0, false)
                                        .on_hover_text("Replay recorded commands")
                                        .clicked()
                                    {
                                        do_replay = true;
                                    }
                                    if widgets::mini_btn(ui, &t, "Clear", 46.0, false)
                                        .on_hover_text("Clear recorded macro log")
                                        .clicked()
                                    {
                                        do_clear = true;
                                    }
                                });
                            });
                        });
                        if do_replay {
                            app.replay_recorded_actions(ctx);
                        }
                        if do_clear {
                            app.model.recorded_actions.clear();
                            app.model.status_msg = "Cleared recorded macro steps".to_owned();
                        }
                    }
                });
                            if let Some(cmd) = fired {
                                let _ = app.run_command(ctx, cmd, "");
                            }
                        });
                    scroll_content_w = sa_out.content_size.x;
                    cur_offset_x = sa_out.state.offset.x;
                });
                let max_scroll = (scroll_content_w - inner.width()).max(0.0);
                app.ribbon_scroll_x = cur_offset_x.clamp(0.0, max_scroll);
                if app.ribbon_scroll_x > 1.0 {
                    let lr = Rect::from_min_size(
                        Pos2::new(card.left() + 2.0, card.top() + 8.0),
                        Vec2::new(22.0, card.height() - 16.0),
                    );
                    let lresp = ui.interact(lr, egui::Id::new("ribbon_overflow_left"), Sense::click());
                    ui.painter().rect_filled(lr, 6.0, if lresp.hovered() { t.bg_hover } else { t.bg_ribbon });
                    ui.painter().rect_stroke(lr, 6.0, Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
                    ui.painter().text(lr.center(), Align2::CENTER_CENTER, "<", cell_font_id(13.0, true, false), t.icon_primary);
                    if lresp.on_hover_text("Scroll ribbon left").clicked() {
                        app.ribbon_scroll_x = (app.ribbon_scroll_x - 180.0).max(0.0);
                    }
                }
                if max_scroll > 2.0 && app.ribbon_scroll_x < max_scroll - 1.0 {
                    let rr = Rect::from_min_size(
                        Pos2::new(card.right() - 24.0, card.top() + 8.0),
                        Vec2::new(22.0, card.height() - 16.0),
                    );
                    let rresp = ui.interact(rr, egui::Id::new("ribbon_overflow_right"), Sense::click());
                    ui.painter().rect_filled(rr, 6.0, if rresp.hovered() { t.bg_hover } else { t.bg_ribbon });
                    ui.painter().rect_stroke(rr, 6.0, Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
                    ui.painter().text(rr.center(), Align2::CENTER_CENTER, ">", cell_font_id(13.0, true, false), t.icon_primary);
                    if rresp.on_hover_text("More commands").clicked() {
                        app.ribbon_scroll_x = (app.ribbon_scroll_x + 180.0).min(max_scroll);
                    }
                }
            });
}

    fn draw_dense_home_ribbon(app: &mut ClearGridApp, ctx: &Context, ui: &mut egui::Ui) {
        let t = app.tokens;
        let (r0, c0, r1, c1) = app.selection.bounds();
        let (ar, ac) = (app.selection.active_row, app.selection.active_col);
        let mut st = app.model.style_of(ar, ac);
        let mut style_dirty = false;
        let mut fired: Option<&'static str> = None;
        let mut apply_bg: Option<Option<[u8; 3]>> = None;
        let mut apply_fg: Option<Option<[u8; 3]>> = None;
        let mut close_popovers = false;

        ui.horizontal(|ui| {
            // 1. Clipboard group
            widgets::ribbon_group(ui, &t, "Clipboard", |ui| {
                let (p_main, p_drop) = widgets::split_button(ui, &t, Icon::Paste, "Paste");
                if p_main.on_hover_text("Paste (Ctrl+V)").clicked() {
                    fired = Some("home.paste");
                    close_popovers = true;
                }
                let p_drop_pos = p_drop.rect.left_bottom();
                if p_drop.on_hover_text("Paste Special").clicked() {
                    app.paste_menu_open = if app.paste_menu_open.is_some() {
                        None
                    } else {
                        Some(p_drop_pos)
                    };
                    app.fg_palette_open = None;
                    app.fill_palette_open = None;
                    app.autosum_menu_open = None;
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if widgets::small_button(ui, &t, Icon::Cut, "Cut", 62.0).clicked() {
                        fired = Some("home.cut");
                    }
                    if widgets::small_button(ui, &t, Icon::Copy, "Copy", 62.0).clicked() {
                        fired = Some("home.copy");
                    }
                    if widgets::toggle_button(
                        ui,
                        &t,
                        Icon::Painter,
                        "Painter",
                        62.0,
                        app.format_painter_style.is_some(),
                    )
                    .on_hover_text("Copy style to next clicked cell")
                    .clicked()
                    {
                        fired = Some("home.format_painter");
                    }
                });
            });

            // 2. Font group (with working ComboBoxes, color bars + palettes, and dialog launcher)
            let (_, font_launch) = widgets::ribbon_group_launched(ui, &t, "Font", |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let fams = ["Segoe UI", "Sans", "Mono"];
                        let cur_fam = fams.get(st.font_family as usize).copied().unwrap_or("Segoe UI");
                        egui::ComboBox::from_id_salt("home_font_family")
                            .width(74.0)
                            .selected_text(egui::RichText::new(cur_fam).size(11.0))
                            .show_ui(ui, |ui| {
                                for (idx, name) in fams.iter().enumerate() {
                                    if ui.selectable_value(&mut st.font_family, idx as u8, *name).changed() {
                                        style_dirty = true;
                                    }
                                }
                            });
                        let fsize = if st.font_size == 0 { 12 } else { st.font_size };
                        egui::ComboBox::from_id_salt("home_font_size")
                            .width(38.0)
                            .selected_text(egui::RichText::new(format!("{fsize}")).size(11.0))
                            .show_ui(ui, |ui| {
                                for sz in [9u8, 10, 11, 12, 13, 14, 16, 18, 20, 24] {
                                    if ui.selectable_value(&mut st.font_size, sz, format!("{sz}")).changed() {
                                        style_dirty = true;
                                    }
                                }
                            });
                        if widgets::mini_btn(ui, &t, "A+", 22.0, false).clicked() {
                            st.font_size = (fsize + 1).min(24);
                            style_dirty = true;
                        }
                        if widgets::mini_btn(ui, &t, "A-", 22.0, false).clicked() {
                            st.font_size = fsize.saturating_sub(1).max(9);
                            style_dirty = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if widgets::mini_btn(ui, &t, "B", 20.0, st.bold).clicked() {
                            st.bold = !st.bold;
                            style_dirty = true;
                        }
                        if widgets::mini_btn(ui, &t, "I", 20.0, st.italic).clicked() {
                            st.italic = !st.italic;
                            style_dirty = true;
                        }
                        if widgets::mini_btn(ui, &t, "U", 20.0, st.underline).clicked() {
                            st.underline = !st.underline;
                            style_dirty = true;
                        }
                        let border_active = st.border != BorderPreset::None;
                        if widgets::mini_icon_btn(ui, &t, Icon::Borders, 22.0, border_active)
                            .on_hover_text("Cycle Borders")
                            .clicked()
                        {
                            st.border = match st.border {
                                BorderPreset::None => BorderPreset::All,
                                BorderPreset::All => BorderPreset::Bottom,
                                BorderPreset::Bottom => BorderPreset::ThickBox,
                                BorderPreset::ThickBox => BorderPreset::None,
                            };
                            style_dirty = true;
                        }
                        // Fill Color split with live color bar
                        let (fill_main, fill_drop) = ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let (mr, mresp) = ui.allocate_exact_size(Vec2::new(26.0, 22.0), Sense::click());
                            if mresp.hovered() {
                                ui.painter().rect_filled(mr, 2.0, t.bg_hover);
                            }
                            ui.painter().text(
                                Pos2::new(mr.center().x, mr.top() + 8.5),
                                Align2::CENTER_CENTER,
                                "Fill",
                                FontId::proportional(9.5),
                                t.text_primary,
                            );
                            let [br, bg, bb] = st.bg_rgb.unwrap_or(app.last_fill_rgb);
                            ui.painter().rect_filled(
                                Rect::from_min_max(
                                    Pos2::new(mr.left() + 3.0, mr.bottom() - 5.0),
                                    Pos2::new(mr.right() - 3.0, mr.bottom() - 2.0),
                                ),
                                0.5,
                                Color32::from_rgb(br, bg, bb),
                            );
                            let (dr, dresp) = ui.allocate_exact_size(Vec2::new(11.0, 22.0), Sense::click());
                            if dresp.hovered() {
                                ui.painter().rect_filled(dr, 2.0, t.bg_hover);
                            }
                            icons::draw(ui.painter(), Icon::ChevronDown, Rect::from_center_size(dr.center(), Vec2::splat(8.0)), t.icon_muted);
                            (mresp, dresp)
                        }).inner;
                        if fill_main.on_hover_text("Apply Fill Color").clicked() {
                            apply_bg = Some(Some(app.last_fill_rgb));
                        }
                        let fill_drop_pos = fill_drop.rect.left_bottom();
                        if fill_drop.on_hover_text("Fill Color Palette").clicked() {
                            app.fill_palette_open = if app.fill_palette_open.is_some() {
                                None
                            } else {
                                Some(fill_drop_pos)
                            };
                            app.fg_palette_open = None;
                            app.paste_menu_open = None;
                            app.autosum_menu_open = None;
                        }
                        // Font Color split with live color bar
                        let (fg_main, fg_drop) = ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let (mr, mresp) = ui.allocate_exact_size(Vec2::new(22.0, 22.0), Sense::click());
                            if mresp.hovered() {
                                ui.painter().rect_filled(mr, 2.0, t.bg_hover);
                            }
                            ui.painter().text(
                                Pos2::new(mr.center().x, mr.top() + 8.5),
                                Align2::CENTER_CENTER,
                                "A",
                                cell_font_id(11.5, true, false),
                                t.text_primary,
                            );
                            let [fr, fg, fb] = st.fg_rgb.unwrap_or(app.last_fg_rgb);
                            ui.painter().rect_filled(
                                Rect::from_min_max(
                                    Pos2::new(mr.left() + 3.0, mr.bottom() - 5.0),
                                    Pos2::new(mr.right() - 3.0, mr.bottom() - 2.0),
                                ),
                                0.5,
                                Color32::from_rgb(fr, fg, fb),
                            );
                            let (dr, dresp) = ui.allocate_exact_size(Vec2::new(11.0, 22.0), Sense::click());
                            if dresp.hovered() {
                                ui.painter().rect_filled(dr, 2.0, t.bg_hover);
                            }
                            icons::draw(ui.painter(), Icon::ChevronDown, Rect::from_center_size(dr.center(), Vec2::splat(8.0)), t.icon_muted);
                            (mresp, dresp)
                        }).inner;
                        if fg_main.on_hover_text("Apply Font Color").clicked() {
                            apply_fg = Some(Some(app.last_fg_rgb));
                        }
                        let fg_drop_pos = fg_drop.rect.left_bottom();
                        if fg_drop.on_hover_text("Font Color Palette").clicked() {
                            app.fg_palette_open = if app.fg_palette_open.is_some() {
                                None
                            } else {
                                Some(fg_drop_pos)
                            };
                            app.fill_palette_open = None;
                            app.paste_menu_open = None;
                            app.autosum_menu_open = None;
                        }
                    });
                });
            });
            if font_launch {
                fired = Some("home.format_cells");
            }

            // 3. Alignment group (with dialog launcher)
            let (_, align_launch) = widgets::ribbon_group_launched(ui, &t, "Alignment", |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if widgets::mini_icon_btn(ui, &t, Icon::AlignTop, 20.0, st.valign == VAlign::Top)
                            .on_hover_text("Align Top")
                            .clicked()
                        {
                            st.valign = VAlign::Top;
                            style_dirty = true;
                        }
                        if widgets::mini_icon_btn(ui, &t, Icon::AlignMid, 20.0, st.valign == VAlign::Middle)
                            .on_hover_text("Align Middle")
                            .clicked()
                        {
                            st.valign = VAlign::Middle;
                            style_dirty = true;
                        }
                        if widgets::mini_icon_btn(ui, &t, Icon::AlignBot, 20.0, st.valign == VAlign::Bottom)
                            .on_hover_text("Align Bottom")
                            .clicked()
                        {
                            st.valign = VAlign::Bottom;
                            style_dirty = true;
                        }
                        if widgets::mini_btn(ui, &t, "Wrap", 38.0, st.wrap_text).clicked() {
                            st.wrap_text = !st.wrap_text;
                            style_dirty = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if widgets::mini_icon_btn(ui, &t, Icon::AlignLeft, 20.0, st.align == HAlign::Left)
                            .on_hover_text("Align Left")
                            .clicked()
                        {
                            st.align = HAlign::Left;
                            style_dirty = true;
                        }
                        if widgets::mini_icon_btn(ui, &t, Icon::AlignCenter, 20.0, st.align == HAlign::Center)
                            .on_hover_text("Align Center")
                            .clicked()
                        {
                            st.align = HAlign::Center;
                            style_dirty = true;
                        }
                        if widgets::mini_icon_btn(ui, &t, Icon::AlignRight, 20.0, st.align == HAlign::Right)
                            .on_hover_text("Align Right")
                            .clicked()
                        {
                            st.align = HAlign::Right;
                            style_dirty = true;
                        }
                        let merged_here = app.model.merged_ranges.contains(&app.selection.bounds());
                        if widgets::toggle_button(ui, &t, Icon::Merge, "Merge", 58.0, merged_here)
                            .on_hover_text("Merge & Center selected range")
                            .clicked()
                        {
                            fired = Some("home.merge_center");
                        }
                    });
                });
            });
            if align_launch {
                fired = Some("home.format_cells");
            }

            // 4. Number group (with dialog launcher)
            let (_, num_launch) = widgets::ribbon_group_launched(ui, &t, "Number", |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.add_space(4.0);
                    let fmt_label = match st.num_fmt {
                        NumberFmt::General => "General",
                        NumberFmt::Number2 => "Number",
                        NumberFmt::Currency => "Currency",
                        NumberFmt::Percent => "Percent",
                        NumberFmt::Date => "Date",
                        NumberFmt::Text => "Text",
                    };
                    egui::ComboBox::from_id_salt("home_num_fmt")
                        .width(108.0)
                        .selected_text(egui::RichText::new(fmt_label).size(11.0))
                        .show_ui(ui, |ui| {
                            for (val, name) in [
                                (NumberFmt::General, "General"),
                                (NumberFmt::Number2, "Number"),
                                (NumberFmt::Currency, "Currency"),
                                (NumberFmt::Percent, "Percent"),
                                (NumberFmt::Date, "Date"),
                                (NumberFmt::Text, "Text"),
                            ] {
                                if ui.selectable_value(&mut st.num_fmt, val, name).changed() {
                                    style_dirty = true;
                                }
                            }
                        });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if widgets::mini_btn(ui, &t, "$", 20.0, st.num_fmt == NumberFmt::Currency).clicked() {
                            st.num_fmt = NumberFmt::Currency;
                            style_dirty = true;
                        }
                        if widgets::mini_btn(ui, &t, "%", 20.0, st.num_fmt == NumberFmt::Percent).clicked() {
                            st.num_fmt = NumberFmt::Percent;
                            style_dirty = true;
                        }
                        if widgets::mini_btn(ui, &t, ",", 19.0, st.thousands)
                            .on_hover_text("Thousands Separator")
                            .clicked()
                        {
                            if st.num_fmt == NumberFmt::General {
                                st.num_fmt = NumberFmt::Number2;
                            }
                            st.thousands = !st.thousands;
                            style_dirty = true;
                        }
                        if widgets::mini_btn(ui, &t, ".0+", 24.0, false).clicked() {
                            if st.num_fmt == NumberFmt::General {
                                st.num_fmt = NumberFmt::Number2;
                            }
                            let d = if st.decimals == 0 { 2 } else { st.decimals };
                            st.decimals = (d + 1).min(6);
                            style_dirty = true;
                        }
                        if widgets::mini_btn(ui, &t, ".0-", 24.0, false).clicked() {
                            if st.num_fmt == NumberFmt::General {
                                st.num_fmt = NumberFmt::Number2;
                            }
                            let d = if st.decimals == 0 { 2 } else { st.decimals };
                            st.decimals = d.saturating_sub(1).max(1);
                            style_dirty = true;
                        }
                    });
                });
            });
            if num_launch {
                fired = Some("home.format_cells");
            }

            // 5. Styles group (3 tight 22px rows = 66px exact fit inside 92px ribbon)
            widgets::ribbon_group(ui, &t, "Styles", |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if widgets::small_button(ui, &t, Icon::CondFmt, "Cond Fmt", 76.0)
                        .on_hover_text("Conditional Formatting Rules")
                        .clicked()
                    {
                        fired = Some("home.cond_format");
                    }
                    if widgets::small_button(ui, &t, Icon::Table, "Table", 76.0)
                        .on_hover_text("Format as Table")
                        .clicked()
                    {
                        fired = Some("home.table_style");
                    }
                    if widgets::small_button(ui, &t, Icon::StylePreset, "Cell Style", 76.0)
                        .on_hover_text("Cycle Cell Style Preset")
                        .clicked()
                    {
                        fired = Some("home.cell_style");
                    }
                });
            });

            // 6. Cells group
            widgets::ribbon_group(ui, &t, "Cells", |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add_space(6.0);
                    if widgets::small_button(ui, &t, Icon::RowInsert, "Insert", 58.0).clicked() {
                        fired = Some("home.insert_row");
                    }
                    if widgets::small_button(ui, &t, Icon::Trash, "Delete", 58.0).clicked() {
                        fired = Some("home.delete_row");
                    }
                });
                if widgets::big_button(ui, &t, Icon::Palette, "Format", false).clicked() {
                    fired = Some("home.format_cells");
                }
            });

            // 7. Editing group
            widgets::ribbon_group(ui, &t, "Editing", |ui| {
                let (m_r, d_r) = widgets::split_button(ui, &t, Icon::Sum, "AutoSum");
                if m_r.on_hover_text("Insert SUM formula").clicked() {
                    fired = Some("home.autosum");
                    close_popovers = true;
                }
                let d_r_pos = d_r.rect.left_bottom();
                if d_r.on_hover_text("More functions").clicked() {
                    app.autosum_menu_open = if app.autosum_menu_open.is_some() {
                        None
                    } else {
                        Some(d_r_pos)
                    };
                    app.fill_palette_open = None;
                    app.fg_palette_open = None;
                    app.paste_menu_open = None;
                }
                if widgets::big_button(ui, &t, Icon::Search, "Find", false).clicked() {
                    fired = Some("home.find");
                }
                if widgets::big_button(ui, &t, Icon::Clear, "Clear", false).clicked() {
                    fired = Some("home.clear");
                }
            });
        });

        // Floating swatch palettes & split menus
        const SWATCHES: &[[u8; 3]] = &[
            [0x1B, 0x20, 0x28], [0x5B, 0x65, 0x73], [0x0E, 0x6E, 0x48], [0x1D, 0x5F, 0xA8],
            [0xB3, 0x26, 0x1E], [0x9E, 0x62, 0x00], [0xD8, 0xF3, 0xE6], [0xDC, 0xEA, 0xFB],
            [0xFF, 0xF3, 0xCD], [0xFD, 0xE2, 0xE1], [0xE4, 0xE9, 0xF0], [0xFF, 0xFF, 0xFF],
        ];
        if let Some(pos) = app.fill_palette_open {
            egui::Area::new(egui::Id::new("fill_palette_pop"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    Frame::new().fill(t.bg_card).stroke(Stroke::new(1.0, t.border)).corner_radius(3.0).inner_margin(Margin::same(6)).show(ui, |ui| {
                        ui.label(egui::RichText::new("Fill Color").size(10.5).color(t.text_secondary));
                        for chunk in SWATCHES.chunks(6) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                for &rgb in chunk {
                                    let (sr, sresp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                                    ui.painter().rect_filled(sr, 2.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
                                    ui.painter().rect_stroke(sr, 2.0, Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
                                    if sresp.clicked() {
                                        app.last_fill_rgb = rgb;
                                        apply_bg = Some(Some(rgb));
                                        close_popovers = true;
                                    }
                                }
                            });
                        }
                        if ui.small_button("No Fill").clicked() {
                            apply_bg = Some(None);
                            close_popovers = true;
                        }
                    });
                });
        }
        if let Some(pos) = app.fg_palette_open {
            egui::Area::new(egui::Id::new("fg_palette_pop"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    Frame::new().fill(t.bg_card).stroke(Stroke::new(1.0, t.border)).corner_radius(3.0).inner_margin(Margin::same(6)).show(ui, |ui| {
                        ui.label(egui::RichText::new("Font Color").size(10.5).color(t.text_secondary));
                        for chunk in SWATCHES.chunks(6) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                for &rgb in chunk {
                                    let (sr, sresp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                                    ui.painter().rect_filled(sr, 2.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
                                    ui.painter().rect_stroke(sr, 2.0, Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
                                    if sresp.clicked() {
                                        app.last_fg_rgb = rgb;
                                        apply_fg = Some(Some(rgb));
                                        close_popovers = true;
                                    }
                                }
                            });
                        }
                        if ui.small_button("Automatic").clicked() {
                            apply_fg = Some(None);
                            close_popovers = true;
                        }
                    });
                });
        }
        if let Some(pos) = app.paste_menu_open {
            egui::Area::new(egui::Id::new("paste_menu_pop"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    Frame::new().fill(t.bg_card).stroke(Stroke::new(1.0, t.border)).corner_radius(3.0).inner_margin(Margin::same(4)).show(ui, |ui| {
                        ui.set_min_width(130.0);
                        for (lbl, mode) in [
                            ("Paste Values", PasteMode::Values),
                            ("Paste Formulas", PasteMode::Formulas),
                            ("Paste Formatting", PasteMode::Formatting),
                        ] {
                            if ui.selectable_label(false, lbl).clicked() {
                                let (rows, cols) = app.model.paste_range_mode(ar, ac, mode);
                                app.sync_formula_bar();
                                app.model.status_msg = format!("{lbl} ({rows}x{cols})");
                                close_popovers = true;
                            }
                        }
                    });
                });
        }
        if let Some(pos) = app.autosum_menu_open {
            egui::Area::new(egui::Id::new("autosum_menu_pop"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    Frame::new().fill(t.bg_card).stroke(Stroke::new(1.0, t.border)).corner_radius(3.0).inner_margin(Margin::same(4)).show(ui, |ui| {
                        ui.set_min_width(110.0);
                        for fn_name in ["SUM", "AVERAGE", "COUNT", "MIN", "MAX"] {
                            if ui.selectable_label(false, fn_name).clicked() {
                                let col_l = col_index_to_label(ac).unwrap_or_else(|_| "A".to_owned());
                                let formula = format!("={fn_name}({col_l}1:{col_l}{})", ar.saturating_sub(1).max(1));
                                app.model.set_cell_raw(ar, ac, &formula);
                                app.sync_formula_bar();
                                app.model.status_msg = format!("Inserted {formula}");
                                close_popovers = true;
                            }
                        }
                    });
                });
        }

        if let Some(bg) = apply_bg {
            st.bg_rgb = bg;
            style_dirty = true;
        }
        if let Some(fg) = apply_fg {
            st.fg_rgb = fg;
            style_dirty = true;
        }
        if style_dirty {
            for r in r0..=r1 {
                for c in c0..=c1 {
                    app.model.set_style(r, c, st);
                }
            }
        }
        if close_popovers {
            app.fill_palette_open = None;
            app.fg_palette_open = None;
            app.paste_menu_open = None;
            app.autosum_menu_open = None;
        }
        if let Some(cmd) = fired {
            let _ = app.run_command(ctx, cmd, "");
        }
    }
