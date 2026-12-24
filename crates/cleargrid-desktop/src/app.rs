#![forbid(unsafe_code)]

//! Main `egui`/`eframe` application shell for ClearGrid v1.1 (Step 1):
//! - Start Screen (`Создать / Открыть / Недавние`)
//! - Main Window Shell (Menu bar, Ribbon with tabs, Formula bar, Virtualized grid,
//!   Sheet tabs with `+`, Status bar with stats and zoom, X-Ray / PR-diff drawer)
//! - Unified command dispatcher (`agent_bridge::dispatch_command`)
//! - Built-in `--snapshot <out.png>` and `--control <port>` agent vision loop

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Instant;

use agent_bridge::{dispatch_command, CommandHandler, DispatchResult};
use egui::{
    Align2, CentralPanel, Color32, Context, FontId, Frame, Key, Margin, Pos2, Rect, Sense, Stroke,
    TopBottomPanel, Vec2, ViewportCommand,
};
use engine_core::col_index_to_label;
use ui_grid::{AxisLayout, Selection, MAX_COLS, MAX_ROWS};

use crate::app_model::{DesktopModel, PanelKind};
use crate::control::{ControlRequest, ControlServer};
use crate::icons::{self, Icon};
use crate::snapshot::save_color_image_png;
use crate::theme::{ThemeMode, Tokens};
use crate::widgets::{self, RibbonItemKind, RibbonItemSpec};

const DEFAULT_ROW_H: u32 = 24;
const DEFAULT_COL_W: u32 = 104;
const ROW_HEADER_W: f32 = 54.0;
const COL_HEADER_H: f32 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Start,
    Grid,
}

pub struct AppOptions {
    pub initial_screen: Screen,
    pub initial_theme: ThemeMode,
    pub initial_file: Option<PathBuf>,
    pub snapshot_path: Option<PathBuf>,
    pub control_port: Option<u16>,
    pub bench_frames: Option<u32>,
}

pub struct ClearGridApp {
    pub screen: Screen,
    pub theme_mode: ThemeMode,
    pub tokens: Tokens,
    pub model: DesktopModel,
    active_ribbon_tab: usize,
    rows: AxisLayout,
    cols: AxisLayout,
    scroll_x: f32,
    scroll_y: f32,
    zoom: f32,
    show_gridlines: bool,
    show_headers: bool,
    show_formulas: bool,
    freeze_panes: bool,
    bold_active: bool,
    italic_active: bool,
    filter_active: bool,
    protected: bool,
    selection: Selection,
    formula_text: String,
    formula_editing: bool,
    // Vision / automation
    snapshot_path: Option<PathBuf>,
    snapshot_warmup: u32,
    snapshot_requested: bool,
    pending_screenshot_reply: Option<(PathBuf, Sender<String>)>,
    control: Option<ControlServer>,
    // Benchmark
    bench_frames: Option<u32>,
    bench_done: u32,
    bench_start: Option<Instant>,
}

impl ClearGridApp {
    pub fn new(cc: &eframe::CreationContext<'_>, opts: AppOptions) -> Self {
        let mut model = DesktopModel::new();
        let mut screen = opts.initial_screen;
        if let Some(path) = opts.initial_file {
            if let Err(e) = model.open_file(&path) {
                model.status_msg = format!("Open error: {e}");
            } else {
                screen = Screen::Grid;
            }
        }
        let tokens = Tokens::for_mode(opts.initial_theme);
        tokens.apply(&cc.egui_ctx);

        let mut style = (*cc.egui_ctx.style()).clone();
        style.spacing.item_spacing = Vec2::new(6.0, 4.0);
        style.spacing.button_padding = Vec2::new(8.0, 4.0);
        style.visuals.widgets.noninteractive.corner_radius = 4.0.into();
        cc.egui_ctx.set_style(style);

        let control = opts.control_port.and_then(|port| match ControlServer::start(port) {
            Ok(srv) => {
                eprintln!("[control] listening on 127.0.0.1:{port}");
                Some(srv)
            }
            Err(e) => {
                eprintln!("[control] failed: {e}");
                None
            }
        });

        let formula_text = model.raw_of(1, 1).to_owned();
        Self {
            screen,
            theme_mode: opts.initial_theme,
            tokens,
            model,
            active_ribbon_tab: 0,
            rows: AxisLayout::new(MAX_ROWS, DEFAULT_ROW_H),
            cols: AxisLayout::new(MAX_COLS, DEFAULT_COL_W),
            scroll_x: 0.0,
            scroll_y: 0.0,
            zoom: 1.0,
            show_gridlines: true,
            show_headers: true,
            show_formulas: false,
            freeze_panes: false,
            bold_active: false,
            italic_active: false,
            filter_active: false,
            protected: false,
            selection: Selection::range(1, 1, 1, 1),
            formula_text,
            formula_editing: false,
            snapshot_path: opts.snapshot_path,
            snapshot_warmup: 0,
            snapshot_requested: false,
            pending_screenshot_reply: None,
            control,
            bench_frames: opts.bench_frames,
            bench_done: 0,
            bench_start: None,
        }
    }

    fn sync_formula_bar(&mut self) {
        self.formula_text = self
            .model
            .raw_of(self.selection.active_row, self.selection.active_col)
            .to_owned();
        self.formula_editing = false;
    }

    fn commit_formula_bar(&mut self) {
        self.model.set_cell_raw(
            self.selection.active_row,
            self.selection.active_col,
            &self.formula_text,
        );
        self.formula_editing = false;
    }

    fn set_theme(&mut self, ctx: &Context, mode: ThemeMode) {
        self.theme_mode = mode;
        self.tokens = Tokens::for_mode(mode);
        self.tokens.apply(ctx);
    }

    fn open_file_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Spreadsheets", &["xlsx", "xltx", "cgrid"])
            .pick_file()
        {
            match self.model.open_file(&path) {
                Ok(()) => {
                    self.screen = Screen::Grid;
                    self.sync_formula_bar();
                }
                Err(e) => {
                    self.model.status_msg = format!("Open error: {e}");
                }
            }
        }
    }

    fn save_file_dialog(&mut self) {
        let default_name = self
            .model
            .active_file
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("workbook.cgrid");
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("ClearGrid / Excel", &["xlsx", "cgrid"])
            .set_file_name(default_name)
            .save_file()
        {
            if let Err(e) = self.model.save_file(&path) {
                self.model.status_msg = format!("Save error: {e}");
            }
        }
    }

    fn run_command(&mut self, ctx: &Context, id: &str, arg: &str) -> DispatchResult {
        if id == "view.theme_toggle" {
            self.set_theme(ctx, self.theme_mode.toggle());
            return DispatchResult::Ok(format!("theme={}", self.theme_mode.as_str()));
        }
        let res = dispatch_command(self, id, arg);
        if let DispatchResult::Ok(ref msg) = res {
            self.model.status_msg = msg.clone();
        }
        res
    }

    fn handle_shortcuts(&mut self, ctx: &Context) {
        let (ctrl_o, ctrl_s, ctrl_n, ctrl_z, ctrl_y, ctrl_d, esc, f9, zoom_in, zoom_out, zoom_0) =
            ctx.input(|i| {
                (
                    i.modifiers.command && i.key_pressed(Key::O),
                    i.modifiers.command && i.key_pressed(Key::S),
                    i.modifiers.command && i.key_pressed(Key::N),
                    i.modifiers.command && i.key_pressed(Key::Z),
                    i.modifiers.command && i.key_pressed(Key::Y),
                    i.modifiers.command && i.key_pressed(Key::D),
                    i.key_pressed(Key::Escape),
                    i.key_pressed(Key::F9),
                    i.modifiers.command && i.key_pressed(Key::Equals),
                    i.modifiers.command && i.key_pressed(Key::Minus),
                    i.modifiers.command && i.key_pressed(Key::Num0),
                )
            });
        if ctrl_n {
            let _ = self.run_command(ctx, "file.new", "");
        } else if ctrl_o {
            let _ = self.run_command(ctx, "file.open", "");
        } else if ctrl_s {
            let _ = self.run_command(ctx, "file.save", "");
        } else if ctrl_z {
            let _ = self.run_command(ctx, "home.undo", "");
        } else if ctrl_y {
            let _ = self.run_command(ctx, "home.redo", "");
        } else if ctrl_d {
            let _ = self.run_command(ctx, "formulas.xray", "");
        } else if f9 {
            let _ = self.run_command(ctx, "formulas.recalc", "");
        } else if zoom_in {
            let _ = self.run_command(ctx, "view.zoom_in", "");
        } else if zoom_out {
            let _ = self.run_command(ctx, "view.zoom_out", "");
        } else if zoom_0 {
            let _ = self.run_command(ctx, "view.zoom_reset", "");
        } else if esc {
            self.model.close_panel();
            self.sync_formula_bar();
        }

        if self.screen == Screen::Grid && !self.formula_editing && !ctx.wants_keyboard_input() {
            let (up, dn, lt, rt) = ctx.input(|i| {
                (
                    i.key_pressed(Key::ArrowUp),
                    i.key_pressed(Key::ArrowDown),
                    i.key_pressed(Key::ArrowLeft),
                    i.key_pressed(Key::ArrowRight),
                )
            });
            let (mut r, mut c) = (self.selection.active_row, self.selection.active_col);
            let mut moved = false;
            if up {
                r = r.saturating_sub(1).max(1);
                moved = true;
            }
            if dn {
                r = (r + 1).min(MAX_ROWS);
                moved = true;
            }
            if lt {
                c = c.saturating_sub(1).max(1);
                moved = true;
            }
            if rt {
                c = (c + 1).min(MAX_COLS);
                moved = true;
            }
            if moved {
                self.selection = Selection::range(r, c, r, c);
                self.sync_formula_bar();
            }
        }
    }

    fn poll_control(&mut self, ctx: &Context) {
        let mut pending = Vec::new();
        if let Some(ctrl) = self.control.as_ref() {
            while let Ok(env) = ctrl.rx.try_recv() {
                pending.push(env);
            }
        }
        for env in pending {
            match env.req {
                ControlRequest::State => {
                    let addr = format!(
                        "{}{}",
                        col_index_to_label(self.selection.active_col).unwrap_or_default(),
                        self.selection.active_row
                    );
                    let screen = match self.screen {
                        Screen::Start => "start",
                        Screen::Grid => "grid",
                    };
                    let msg = format!(
                        "{{\"ok\":true,\"screen\":\"{screen}\",\"theme\":\"{}\",\"zoom\":{:.2},\"active_cell\":\"{addr}\",\"sheet\":\"{}\",\"sheets\":{}}}",
                        self.theme_mode.as_str(),
                        self.zoom,
                        self.model.sheet_name,
                        self.model.sheet_names.len()
                    );
                    let _ = env.reply.send(msg);
                }
                ControlRequest::Exec { command, arg } => {
                    let res = self.run_command(ctx, &command, &arg);
                    let _ = env.reply.send(res.to_json());
                    ctx.request_repaint();
                }
                ControlRequest::Screenshot { path } => {
                    self.pending_screenshot_reply = Some((PathBuf::from(path), env.reply));
                    ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::UserData::default()));
                    ctx.request_repaint();
                }
                ControlRequest::Click { x, y } => {
                    let pos = Pos2::new(x, y);
                    ctx.input_mut(|i| {
                        i.events.push(egui::Event::PointerMoved(pos));
                        i.events.push(egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers: egui::Modifiers::NONE,
                        });
                        i.events.push(egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers: egui::Modifiers::NONE,
                        });
                    });
                    let _ = env.reply.send("{\"ok\":true}".to_owned());
                    ctx.request_repaint();
                }
                ControlRequest::Key { key, ctrl } => {
                    let k = match key.to_ascii_lowercase().as_str() {
                        "enter" => Some(Key::Enter),
                        "escape" | "esc" => Some(Key::Escape),
                        "up" => Some(Key::ArrowUp),
                        "down" => Some(Key::ArrowDown),
                        "left" => Some(Key::ArrowLeft),
                        "right" => Some(Key::ArrowRight),
                        "z" => Some(Key::Z),
                        "y" => Some(Key::Y),
                        "n" => Some(Key::N),
                        "o" => Some(Key::O),
                        "s" => Some(Key::S),
                        "d" => Some(Key::D),
                        "f9" => Some(Key::F9),
                        _ => None,
                    };
                    if let Some(kk) = k {
                        let mods = if ctrl {
                            egui::Modifiers::COMMAND
                        } else {
                            egui::Modifiers::NONE
                        };
                        ctx.input_mut(|i| {
                            i.events.push(egui::Event::Key {
                                key: kk,
                                physical_key: Some(kk),
                                pressed: true,
                                repeat: false,
                                modifiers: mods,
                            });
                            i.events.push(egui::Event::Key {
                                key: kk,
                                physical_key: Some(kk),
                                pressed: false,
                                repeat: false,
                                modifiers: mods,
                            });
                        });
                        let _ = env.reply.send("{\"ok\":true}".to_owned());
                    } else {
                        let _ = env
                            .reply
                            .send("{\"ok\":false,\"error\":\"UNKNOWN_KEY\"}".to_owned());
                    }
                    ctx.request_repaint();
                }
                ControlRequest::Text { text } => {
                    ctx.input_mut(|i| i.events.push(egui::Event::Text(text)));
                    let _ = env.reply.send("{\"ok\":true}".to_owned());
                    ctx.request_repaint();
                }
            }
        }
    }

    fn process_screenshots(&mut self, ctx: &Context) {
        let images: Vec<std::sync::Arc<egui::ColorImage>> = ctx.input(|i| {
            i.raw
                .events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
                .collect()
        });
        for img in images {
            if let Some((path, reply)) = self.pending_screenshot_reply.take() {
                match save_color_image_png(&img, &path) {
                    Ok(()) => {
                        let _ = reply.send(format!(
                            "{{\"ok\":true,\"path\":\"{}\",\"w\":{},\"h\":{}}}",
                            path.display().to_string().replace('\\', "/"),
                            img.size[0],
                            img.size[1]
                        ));
                    }
                    Err(e) => {
                        let _ = reply.send(format!("{{\"ok\":false,\"error\":\"{e}\"}}"));
                    }
                }
            } else if let Some(path) = self.snapshot_path.take() {
                match save_color_image_png(&img, &path) {
                    Ok(()) => {
                        println!(
                            "[snapshot] saved {} ({}x{})",
                            path.display(),
                            img.size[0],
                            img.size[1]
                        );
                    }
                    Err(e) => {
                        eprintln!("[snapshot] failed: {e}");
                    }
                }
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }

        if self.snapshot_path.is_some() && !self.snapshot_requested {
            self.snapshot_warmup += 1;
            if self.snapshot_warmup >= 3 {
                self.snapshot_requested = true;
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::UserData::default()));
            }
            ctx.request_repaint();
        }
    }

    fn draw_start_screen(&mut self, ctx: &Context) {
        let t = self.tokens;
        egui::SidePanel::left("start_sidebar")
            .exact_width(228.0)
            .resizable(false)
            .frame(Frame::new().fill(t.bg_panel).inner_margin(Margin::same(18)))
            .show(ctx, |ui| {
                // Vector brand emblem
                let (mark, _) = ui.allocate_exact_size(Vec2::new(36.0, 36.0), Sense::hover());
                ui.painter().rect_filled(mark, 8.0, t.accent);
                icons::draw(ui.painter(), Icon::Table, mark.shrink(7.0), t.text_on_accent);
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("ClearGrid")
                        .size(22.0)
                        .strong()
                        .color(t.text_primary),
                );
                ui.label(
                    egui::RichText::new("v1.1  •  Native Rust Engine")
                        .size(11.5)
                        .color(t.text_secondary),
                );
                ui.add_space(22.0);

                if widgets::toggle_button(ui, &t, Icon::NewFile, "Создать книгу", 190.0, true)
                    .clicked()
                {
                    let _ = self.run_command(ctx, "file.new", "");
                }
                ui.add_space(6.0);
                if widgets::small_button(ui, &t, Icon::Open, "Открыть файл...", 190.0).clicked() {
                    let _ = self.run_command(ctx, "file.open", "");
                }
                ui.add_space(6.0);
                if widgets::small_button(
                    ui,
                    &t,
                    Icon::SunMoon,
                    match self.theme_mode {
                        ThemeMode::Light => "Тёмная тема",
                        ThemeMode::Dark => "Светлая тема",
                    },
                    190.0,
                )
                .clicked()
                {
                    let _ = self.run_command(ctx, "view.theme_toggle", "");
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(
                        egui::RichText::new("ECMA-376  •  502 fn  •  98.6% parity")
                            .size(10.5)
                            .color(t.text_secondary),
                    );
                });
            });

        CentralPanel::default()
            .frame(Frame::new().fill(t.bg_window).inner_margin(Margin::same(28)))
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("Начало работы")
                        .size(24.0)
                        .strong()
                        .color(t.text_primary),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Создайте новую таблицу или откройте существующий файл .xlsx / .cgrid")
                        .size(13.0)
                        .color(t.text_secondary),
                );
                ui.add_space(18.0);

                // Action cards row: Создать / Открыть / Демо
                ui.horizontal(|ui| {
                    if self.start_card(ui, Icon::NewFile, "Создать", "Пустая книга (1M × 16k)", true) {
                        let _ = self.run_command(ctx, "file.new", "");
                    }
                    ui.add_space(12.0);
                    if self.start_card(ui, Icon::Open, "Открыть", "Файлы .xlsx, .xltx, .cgrid", false) {
                        let _ = self.run_command(ctx, "file.open", "");
                    }
                    ui.add_space(12.0);
                    if self.start_card(ui, Icon::Table, "Демо-лист", "Открыть готовый пример", false) {
                        self.screen = Screen::Grid;
                        self.sync_formula_bar();
                    }
                });

                ui.add_space(28.0);
                ui.horizontal(|ui| {
                    let (ir, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    icons::draw(ui.painter(), Icon::Recent, ir, t.icon_muted);
                    ui.label(
                        egui::RichText::new("Недавние файлы")
                            .size(15.0)
                            .strong()
                            .color(t.text_primary),
                    );
                });
                ui.add_space(8.0);

                Frame::new()
                    .fill(t.bg_card)
                    .stroke(Stroke::new(1.0, t.border))
                    .corner_radius(6.0)
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        if self.model.recent_files.is_empty() {
                            ui.vertical_centered(|ui| {
                                ui.add_space(18.0);
                                ui.label(
                                    egui::RichText::new("Недавних файлов пока нет")
                                        .size(13.5)
                                        .color(t.text_primary),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new("Откройте .xlsx или .cgrid — он появится здесь")
                                        .size(12.0)
                                        .color(t.text_secondary),
                                );
                                ui.add_space(18.0);
                            });
                        } else {
                            let recent = self.model.recent_files.clone();
                            for entry in recent {
                                let resp = ui.add(
                                    egui::Button::new(
                                        egui::RichText::new(format!("{}   {}", entry.name, entry.subtitle))
                                            .size(12.5)
                                            .color(t.text_primary),
                                    )
                                    .fill(Color32::TRANSPARENT),
                                );
                                if resp.clicked() {
                                    if self.model.open_file(&entry.path).is_ok() {
                                        self.screen = Screen::Grid;
                                        self.sync_formula_bar();
                                    }
                                }
                            }
                        }
                    });
            });
    }

    fn start_card(&self, ui: &mut egui::Ui, icon: Icon, title: &str, sub: &str, primary: bool) -> bool {
        let t = self.tokens;
        let size = Vec2::new(210.0, 96.0);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let bg = if primary {
            if resp.hovered() { t.accent_hover } else { t.accent }
        } else if resp.hovered() {
            t.bg_hover
        } else {
            t.bg_card
        };
        let fg = if primary { t.text_on_accent } else { t.text_primary };
        let fg_sub = if primary { t.text_on_accent } else { t.text_secondary };
        ui.painter().rect_filled(rect, 8.0, bg);
        if !primary {
            ui.painter()
                .rect_stroke(rect, 8.0, Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
        }
        let icon_rect = Rect::from_min_size(Pos2::new(rect.left() + 14.0, rect.top() + 14.0), Vec2::splat(24.0));
        icons::draw(ui.painter(), icon, icon_rect, fg);
        ui.painter().text(
            Pos2::new(rect.left() + 14.0, rect.top() + 56.0),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(15.0),
            fg,
        );
        ui.painter().text(
            Pos2::new(rect.left() + 14.0, rect.top() + 76.0),
            Align2::LEFT_CENTER,
            sub,
            FontId::proportional(11.5),
            fg_sub,
        );
        resp.clicked()
    }

    fn draw_main_shell(&mut self, ctx: &Context) {
        let t = self.tokens;

        // 1. Menu Bar
        TopBottomPanel::top("menu_bar")
            .exact_height(28.0)
            .frame(Frame::new().fill(t.bg_panel).inner_margin(Margin::symmetric(8, 2)))
            .show(ctx, |ui| {
                ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                ui.visuals_mut().widgets.inactive.bg_fill = Color32::TRANSPARENT;
                ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
                ui.horizontal_centered(|ui| {
                    let (save_r, save_resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                    if save_resp.hovered() {
                        ui.painter().rect_filled(save_r, 3.0, t.bg_hover);
                    }
                    icons::draw(ui.painter(), Icon::Save, save_r.shrink(4.0), t.icon_primary);
                    if save_resp.on_hover_text("Save (Ctrl+S)").clicked() {
                        let _ = self.run_command(ctx, "file.save", "");
                    }
                    ui.separator();
                    ui.menu_button("File", |ui| {
                        if ui.button("Start Screen").clicked() {
                            let _ = self.run_command(ctx, "file.start", "");
                            ui.close_menu();
                        }
                        if ui.button("New  (Ctrl+N)").clicked() {
                            let _ = self.run_command(ctx, "file.new", "");
                            ui.close_menu();
                        }
                        if ui.button("Open...  (Ctrl+O)").clicked() {
                            let _ = self.run_command(ctx, "file.open", "");
                            ui.close_menu();
                        }
                        if ui.button("Save...  (Ctrl+S)").clicked() {
                            let _ = self.run_command(ctx, "file.save", "");
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Edit", |ui| {
                        if ui.button("Undo  (Ctrl+Z)").clicked() {
                            let _ = self.run_command(ctx, "home.undo", "");
                            ui.close_menu();
                        }
                        if ui.button("Redo  (Ctrl+Y)").clicked() {
                            let _ = self.run_command(ctx, "home.redo", "");
                            ui.close_menu();
                        }
                        if ui.button("Clear Cell").clicked() {
                            let _ = self.run_command(ctx, "home.clear", "");
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Formulas", |ui| {
                        if ui.button("Recalculate  (F9)").clicked() {
                            let _ = self.run_command(ctx, "formulas.recalc", "");
                            ui.close_menu();
                        }
                        if ui.button("X-Ray Trace  (Ctrl+D)").clicked() {
                            let _ = self.run_command(ctx, "formulas.xray", "");
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Review", |ui| {
                        if ui.button("Agent PR Diff").clicked() {
                            let _ = self.run_command(ctx, "review.pr_diff", "");
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("View", |ui| {
                        if ui.button("Toggle Theme").clicked() {
                            let _ = self.run_command(ctx, "view.theme_toggle", "");
                            ui.close_menu();
                        }
                        if ui.button("Reset Zoom  (100%)").clicked() {
                            let _ = self.run_command(ctx, "view.zoom_reset", "");
                            ui.close_menu();
                        }
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let risk = self.model.risk_report.risk_score;
                        let risk_col = if risk >= 50 {
                            t.danger
                        } else if risk > 0 {
                            t.warning
                        } else {
                            t.accent
                        };
                        Frame::new()
                            .fill(risk_col)
                            .corner_radius(4.0)
                            .inner_margin(Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(format!("RISK {risk}"))
                                        .size(11.0)
                                        .strong()
                                        .color(t.text_on_accent),
                                );
                            });
                        let fname = self
                            .model
                            .active_file
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .and_then(|n| n.to_str())
                            .unwrap_or("Untitled");
                        ui.label(
                            egui::RichText::new(fname)
                                .size(11.5)
                                .color(t.text_secondary),
                        );
                    });
                });
            });

        // 2. Ribbon tabs + unified widget strip
        let tabs = widgets::ribbon_tabs();
        TopBottomPanel::top("ribbon_tabs")
            .exact_height(26.0)
            .frame(Frame::new().fill(t.bg_panel).inner_margin(Margin::symmetric(8, 0)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    for (idx, (name, _)) in tabs.iter().enumerate() {
                        let active = self.active_ribbon_tab == idx;
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(72.0, 24.0), Sense::click());
                        let bg = if active {
                            t.bg_ribbon
                        } else if resp.hovered() {
                            t.bg_hover
                        } else {
                            Color32::TRANSPARENT
                        };
                        ui.painter().rect_filled(rect, 3.0, bg);
                        if active {
                            ui.painter().line_segment(
                                [
                                    Pos2::new(rect.left() + 8.0, rect.bottom() - 1.5),
                                    Pos2::new(rect.right() - 8.0, rect.bottom() - 1.5),
                                ],
                                Stroke::new(2.0, t.accent),
                            );
                        }
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            *name,
                            FontId::proportional(12.0),
                            if active { t.text_primary } else { t.text_secondary },
                        );
                        if resp.clicked() {
                            self.active_ribbon_tab = idx;
                        }
                    }
                });
            });

        let active_items: &'static [RibbonItemSpec] = tabs
            .get(self.active_ribbon_tab)
            .map(|(_, items)| *items)
            .unwrap_or(&[]);

        TopBottomPanel::top("ribbon_body")
            .exact_height(72.0)
            .frame(
                Frame::new()
                    .fill(t.bg_ribbon)
                    .inner_margin(Margin::symmetric(8, 6)),
            )
            .show(ctx, |ui| {
                let mut fired: Option<&'static str> = None;
                ui.horizontal_centered(|ui| {
                    for item in active_items {
                        let is_active = match item.command_id {
                            "home.bold" => self.bold_active,
                            "home.italic" => self.italic_active,
                            "data.filter" => self.filter_active,
                            "formulas.show" => self.show_formulas,
                            "review.protect" => self.protected,
                            "view.gridlines" => self.show_gridlines,
                            "view.headers" => self.show_headers,
                            "view.freeze" => self.freeze_panes,
                            "formulas.xray" => self.model.panel_kind == PanelKind::XRay,
                            "review.pr_diff" => self.model.panel_kind == PanelKind::PrDiff,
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
                            RibbonItemKind::Separator => widgets::ribbon_separator(ui, &t),
                        }
                    }
                });
                if let Some(cmd) = fired {
                    let _ = self.run_command(ctx, cmd, "");
                }
            });

        // 3. Formula Bar
        TopBottomPanel::top("formula_bar")
            .exact_height(32.0)
            .frame(
                Frame::new()
                    .fill(t.bg_panel)
                    .inner_margin(Margin::symmetric(8, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let active_addr = format!(
                        "{}{}",
                        col_index_to_label(self.selection.active_col).unwrap_or_default(),
                        self.selection.active_row
                    );
                    Frame::new()
                        .fill(t.bg_input)
                        .stroke(Stroke::new(1.0, t.border))
                        .corner_radius(3.0)
                        .inner_margin(Margin::symmetric(8, 2))
                        .show(ui, |ui| {
                            ui.set_min_width(58.0);
                            ui.label(
                                egui::RichText::new(active_addr)
                                    .size(12.0)
                                    .strong()
                                    .color(t.text_primary),
                            );
                        });

                    let (fx_rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    icons::draw(ui.painter(), Icon::Function, fx_rect, t.icon_muted);

                    let te = egui::TextEdit::singleline(&mut self.formula_text)
                        .desired_width(ui.available_width())
                        .font(FontId::monospace(12.5))
                        .margin(Margin::symmetric(6, 3));
                    let resp = ui.add(te);
                    if resp.gained_focus() {
                        self.formula_editing = true;
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        self.commit_formula_bar();
                        let next_r = (self.selection.active_row + 1).min(MAX_ROWS);
                        self.selection = Selection::range(next_r, self.selection.active_col, next_r, self.selection.active_col);
                        self.sync_formula_bar();
                    }
                });
            });

        // 7. Status Bar (bottom-most)
        let (r0, c0, r1, c1) = self.selection.bounds();
        let (count, num_count, sum) = self.model.selection_stats(r0, c0, r1, c1);
        TopBottomPanel::bottom("status_bar")
            .exact_height(24.0)
            .frame(Frame::new().fill(t.bg_panel).inner_margin(Margin::symmetric(10, 2)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        egui::RichText::new(&self.model.status_msg)
                            .size(11.0)
                            .color(t.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let zoom_pct = (self.zoom * 100.0).round() as i32;
                        if ui.small_button("+").clicked() {
                            let _ = self.run_command(ctx, "view.zoom_in", "");
                        }
                        ui.label(
                            egui::RichText::new(format!("{zoom_pct}%"))
                                .size(11.0)
                                .color(t.text_primary),
                        );
                        if ui.small_button("-").clicked() {
                            let _ = self.run_command(ctx, "view.zoom_out", "");
                        }
                        ui.separator();
                        if num_count > 0 {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Avg: {:.2}   Sum: {:.2}   Count: {count}",
                                    sum / num_count as f64,
                                    sum
                                ))
                                .size(11.0)
                                .color(t.text_secondary),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new(format!("Cells: {}", self.model.raw_cells.len()))
                                    .size(11.0)
                                    .color(t.text_secondary),
                            );
                        }
                    });
                });
            });

        // 6. Sheet Tabs Bar with `+`
        TopBottomPanel::bottom("sheet_tabs")
            .exact_height(28.0)
            .frame(Frame::new().fill(t.bg_header).inner_margin(Margin::symmetric(8, 2)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let names = self.model.sheet_names.clone();
                    let active_idx = self.model.sheet_idx;
                    for (idx, name) in names.iter().enumerate() {
                        let active = idx == active_idx;
                        let bg = if active { t.bg_grid } else { Color32::TRANSPARENT };
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(82.0, 22.0), Sense::click());
                        ui.painter().rect_filled(rect, 3.0, bg);
                        if active {
                            ui.painter().line_segment(
                                [
                                    Pos2::new(rect.left() + 6.0, rect.bottom() - 1.0),
                                    Pos2::new(rect.right() - 6.0, rect.bottom() - 1.0),
                                ],
                                Stroke::new(2.0, t.accent),
                            );
                        }
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            name,
                            FontId::proportional(11.5),
                            if active { t.text_primary } else { t.text_secondary },
                        );
                        if resp.clicked() {
                            self.model.select_sheet(idx);
                            self.sync_formula_bar();
                        }
                    }
                    let (plus_r, plus_resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                    if plus_resp.hovered() {
                        ui.painter().rect_filled(plus_r, 3.0, t.bg_hover);
                    }
                    icons::draw(ui.painter(), Icon::Plus, plus_r.shrink(4.0), t.icon_primary);
                    if plus_resp.on_hover_text("Add Sheet").clicked() {
                        let _ = self.run_command(ctx, "home.sheet_add", "");
                    }
                });
            });

        // 5. Optional X-Ray / PR-diff bottom drawer
        if self.model.panel_kind != PanelKind::None {
            let kind = self.model.panel_kind;
            let title = self.model.panel_title.clone();
            let lines = self.model.panel_lines.clone();
            TopBottomPanel::bottom("drawer")
                .exact_height(148.0)
                .frame(Frame::new().fill(t.bg_card).inner_margin(Margin::same(10)))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(title).size(12.5).strong().color(t.text_primary));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Close").clicked() {
                                self.model.close_panel();
                            }
                            if kind == PanelKind::PrDiff {
                                if ui.small_button("Reject").clicked() {
                                    self.model.reject_active_branch();
                                    self.sync_formula_bar();
                                }
                                if ui.small_button("Accept").clicked() {
                                    self.model.accept_active_branch();
                                    self.sync_formula_bar();
                                }
                            }
                        });
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for line in lines {
                            ui.label(egui::RichText::new(line).monospace().size(11.5).color(t.text_primary));
                        }
                    });
                });
        }

        // 4. Virtualized Spreadsheet Grid
        CentralPanel::default()
            .frame(Frame::new().fill(t.bg_grid).inner_margin(Margin::ZERO))
            .show(ctx, |ui| {
                self.draw_grid(ui);
            });
    }

    fn draw_grid(&mut self, ui: &mut egui::Ui) {
        let t = self.tokens;
        let rect = ui.max_rect();
        let resp = ui.allocate_rect(rect, Sense::click());
        let painter = ui.painter_at(rect);

        let rh_w = if self.show_headers { ROW_HEADER_W } else { 0.0 };
        let ch_h = if self.show_headers { COL_HEADER_H } else { 0.0 };
        let z = self.zoom.clamp(0.5, 2.0);
        let grid_origin = Pos2::new(rect.left() + rh_w, rect.top() + ch_h);
        let grid_w = (rect.width() - rh_w).max(1.0);
        let grid_h = (rect.height() - ch_h).max(1.0);

        // Mouse wheel scroll
        if resp.hovered() || ui.rect_contains_pointer(rect) {
            let delta = ui.input(|i| i.smooth_scroll_delta);
            self.scroll_y = (self.scroll_y - delta.y / z).max(0.0);
            self.scroll_x = (self.scroll_x - delta.x / z).max(0.0);
        }

        let vis_w = (grid_w / z) as u64 + 1;
        let vis_h = (grid_h / z) as u64 + 1;
        let Some((r_first, r_last)) = self.rows.visible_range(self.scroll_y as u64, vis_h) else {
            return;
        };
        let Some((c_first, c_last)) = self.cols.visible_range(self.scroll_x as u64, vis_w) else {
            return;
        };

        // Background
        painter.rect_filled(rect, 0.0, t.bg_grid);
        if self.show_headers {
            painter.rect_filled(Rect::from_min_size(rect.min, Vec2::new(rect.width(), ch_h)), 0.0, t.bg_header);
            painter.rect_filled(Rect::from_min_size(rect.min, Vec2::new(rh_w, rect.height())), 0.0, t.bg_header);
        }

        let font = FontId::proportional((12.5 * z).clamp(9.0, 22.0));
        let hfont = FontId::proportional((11.5 * z).clamp(9.0, 18.0));

        // Rows, gridlines, and cell values
        for row in r_first..=r_last {
            let ry = grid_origin.y + (self.rows.offset_of(row) as f32 - self.scroll_y) * z;
            let rh = self.rows.size_of(row) as f32 * z;
            if ry > rect.bottom() {
                break;
            }
            if self.show_gridlines {
                painter.line_segment(
                    [Pos2::new(rect.left(), ry + rh), Pos2::new(rect.right(), ry + rh)],
                    Stroke::new(1.0, t.grid_line),
                );
            }
            if self.show_headers {
                painter.text(
                    Pos2::new(rect.left() + rh_w * 0.5, ry + rh * 0.5),
                    Align2::CENTER_CENTER,
                    row.to_string(),
                    hfont.clone(),
                    t.text_secondary,
                );
            }
            for col in c_first..=c_last {
                let cx = grid_origin.x + (self.cols.offset_of(col) as f32 - self.scroll_x) * z;
                let cw = self.cols.size_of(col) as f32 * z;
                if cx > rect.right() {
                    break;
                }
                let disp = if self.show_formulas {
                    self.model.raw_of(row, col).to_owned()
                } else {
                    self.model.display_of(row, col)
                };
                if !disp.is_empty() {
                    let clip = Rect::from_min_size(Pos2::new(cx + 4.0, ry), Vec2::new((cw - 8.0).max(1.0), rh));
                    let cp = painter.with_clip_rect(clip);
                    cp.text(
                        Pos2::new(cx + 6.0, ry + rh * 0.5),
                        Align2::LEFT_CENTER,
                        disp,
                        font.clone(),
                        t.text_primary,
                    );
                }
            }
        }

        // Vertical lines & column headers
        for col in c_first..=c_last {
            let cx = grid_origin.x + (self.cols.offset_of(col) as f32 - self.scroll_x) * z;
            let cw = self.cols.size_of(col) as f32 * z;
            if cx > rect.right() {
                break;
            }
            if self.show_gridlines {
                painter.line_segment(
                    [Pos2::new(cx + cw, rect.top()), Pos2::new(cx + cw, rect.bottom())],
                    Stroke::new(1.0, t.grid_line),
                );
            }
            if self.show_headers {
                let label = col_index_to_label(col).unwrap_or_default();
                painter.text(
                    Pos2::new(cx + cw * 0.5, rect.top() + ch_h * 0.5),
                    Align2::CENTER_CENTER,
                    label,
                    hfont.clone(),
                    t.text_secondary,
                );
            }
        }

        if self.show_headers {
            painter.line_segment(
                [Pos2::new(rect.left(), grid_origin.y), Pos2::new(rect.right(), grid_origin.y)],
                Stroke::new(1.0, t.border),
            );
            painter.line_segment(
                [Pos2::new(grid_origin.x, rect.top()), Pos2::new(grid_origin.x, rect.bottom())],
                Stroke::new(1.0, t.border),
            );
        }

        // Selection box
        let (r0, c0, r1, c1) = self.selection.bounds();
        let sx = grid_origin.x + (self.cols.offset_of(c0) as f32 - self.scroll_x) * z;
        let sy = grid_origin.y + (self.rows.offset_of(r0) as f32 - self.scroll_y) * z;
        let sw = (self.cols.offset_of(c1) + u64::from(self.cols.size_of(c1)) - self.cols.offset_of(c0)) as f32 * z;
        let sh = (self.rows.offset_of(r1) + u64::from(self.rows.size_of(r1)) - self.rows.offset_of(r0)) as f32 * z;
        let sel_rect = Rect::from_min_size(Pos2::new(sx, sy), Vec2::new(sw, sh));
        if sel_rect.right() > grid_origin.x && sel_rect.bottom() > grid_origin.y {
            painter.rect_filled(sel_rect, 0.0, t.accent_soft);
            painter.rect_stroke(sel_rect, 0.0, Stroke::new(2.0, t.accent), egui::StrokeKind::Inside);
        }

        // Click to select cell
        if resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                if pos.x > grid_origin.x && pos.y > grid_origin.y {
                    let gx = (self.scroll_x + (pos.x - grid_origin.x) / z) as u64;
                    let gy = (self.scroll_y + (pos.y - grid_origin.y) / z) as u64;
                    if let (Some(row), Some(col)) = (self.rows.hit_test(gy), self.cols.hit_test(gx)) {
                        if self.formula_editing {
                            self.commit_formula_bar();
                        }
                        self.selection = Selection::range(row, col, row, col);
                        self.sync_formula_bar();
                    }
                }
            }
        }
    }
}

impl CommandHandler for ClearGridApp {
    fn execute(&mut self, id: &str, _arg: &str) -> DispatchResult {
        match id {
            "file.start" => {
                self.screen = Screen::Start;
                DispatchResult::Ok("Start screen".to_owned())
            }
            "file.new" => {
                self.model.reset_blank();
                self.selection = Selection::range(1, 1, 1, 1);
                self.screen = Screen::Grid;
                self.sync_formula_bar();
                DispatchResult::Ok("New workbook".to_owned())
            }
            "file.open" => {
                self.open_file_dialog();
                DispatchResult::Ok("Open dialog".to_owned())
            }
            "file.save" => {
                self.save_file_dialog();
                DispatchResult::Ok("Save dialog".to_owned())
            }
            "home.undo" => {
                self.model.undo();
                self.sync_formula_bar();
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "home.redo" => {
                self.model.redo();
                self.sync_formula_bar();
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "home.clear" => {
                self.model
                    .set_cell_raw(self.selection.active_row, self.selection.active_col, "");
                self.sync_formula_bar();
                DispatchResult::Ok("Cleared cell".to_owned())
            }
            "home.bold" => {
                self.bold_active = !self.bold_active;
                DispatchResult::Ok(format!("Bold={}", self.bold_active))
            }
            "home.italic" => {
                self.italic_active = !self.italic_active;
                DispatchResult::Ok(format!("Italic={}", self.italic_active))
            }
            "home.autosum" => {
                let r = self.selection.active_row;
                let c = self.selection.active_col;
                let col_l = col_index_to_label(c).unwrap_or_else(|_| "A".to_owned());
                let f = format!("=SUM({col_l}1:{col_l}{})", r.saturating_sub(1).max(1));
                self.model.set_cell_raw(r, c, &f);
                self.sync_formula_bar();
                DispatchResult::Ok(f)
            }
            "home.sheet_add" => {
                self.model.add_sheet();
                DispatchResult::Ok(format!("Added {}", self.model.sheet_name))
            }
            "data.filter" => {
                self.filter_active = !self.filter_active;
                DispatchResult::Ok(format!("Filter={}", self.filter_active))
            }
            "formulas.recalc" => {
                self.model.recalculate_volatile();
                DispatchResult::Ok("Recalculated".to_owned())
            }
            "formulas.xray" => {
                self.model
                    .toggle_xray(self.selection.active_row, self.selection.active_col);
                DispatchResult::Ok("Toggled X-Ray".to_owned())
            }
            "formulas.show" => {
                self.show_formulas = !self.show_formulas;
                DispatchResult::Ok(format!("ShowFormulas={}", self.show_formulas))
            }
            "review.pr_diff" => {
                self.model.toggle_pr_diff();
                DispatchResult::Ok("Toggled PR Diff".to_owned())
            }
            "review.accept" => {
                self.model.accept_active_branch();
                self.sync_formula_bar();
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "review.reject" => {
                self.model.reject_active_branch();
                self.sync_formula_bar();
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "review.risk" => {
                self.model.recalculate_and_audit();
                DispatchResult::Ok(format!("Risk={}", self.model.risk_report.risk_score))
            }
            "review.protect" => {
                self.protected = !self.protected;
                DispatchResult::Ok(format!("Protect={}", self.protected))
            }
            "view.zoom_in" => {
                self.zoom = (self.zoom + 0.1).min(2.0);
                DispatchResult::Ok(format!("Zoom={}%", (self.zoom * 100.0).round() as i32))
            }
            "view.zoom_out" => {
                self.zoom = (self.zoom - 0.1).max(0.5);
                DispatchResult::Ok(format!("Zoom={}%", (self.zoom * 100.0).round() as i32))
            }
            "view.zoom_reset" => {
                self.zoom = 1.0;
                DispatchResult::Ok("Zoom=100%".to_owned())
            }
            "view.gridlines" => {
                self.show_gridlines = !self.show_gridlines;
                DispatchResult::Ok(format!("Gridlines={}", self.show_gridlines))
            }
            "view.headers" => {
                self.show_headers = !self.show_headers;
                DispatchResult::Ok(format!("Headers={}", self.show_headers))
            }
            "view.freeze" => {
                self.freeze_panes = !self.freeze_panes;
                DispatchResult::Ok(format!("Freeze={}", self.freeze_panes))
            }
            other => DispatchResult::Ok(format!("queued:{other}")),
        }
    }
}

impl eframe::App for ClearGridApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.poll_control(ctx);
        self.handle_shortcuts(ctx);
        self.process_screenshots(ctx);

        match self.screen {
            Screen::Start => self.draw_start_screen(ctx),
            Screen::Grid => self.draw_main_shell(ctx),
        }

        if let Some(target) = self.bench_frames {
            if self.bench_start.is_none() {
                self.bench_start = Some(Instant::now());
            }
            self.screen = Screen::Grid;
            self.bench_done += 1;
            self.scroll_y = (self.scroll_y + 48.0) % (20_000.0 * DEFAULT_ROW_H as f32);
            if self.bench_done >= target {
                let secs = self.bench_start.map(|t| t.elapsed().as_secs_f64()).unwrap_or(1.0);
                let fps = self.bench_done as f64 / secs.max(1e-6);
                let ms = (secs * 1000.0) / self.bench_done as f64;
                println!(
                    "[desktop-bench] frames={} elapsed={:.3}s avg_frame={:.2}ms fps={:.1}",
                    self.bench_done, secs, ms, fps
                );
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else {
                ctx.request_repaint();
            }
        }
    }
}
