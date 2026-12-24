#![forbid(unsafe_code)]

mod app_model;
mod renderer;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use app_model::{DesktopModel, PanelKind};
use engine_core::col_index_to_label;
use renderer::FrameRenderer;
use ui_grid::{AxisLayout, FormulaBar, FormulaBarMode, Selection, MAX_COLS, MAX_ROWS};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

const FORMULA_BAR_H: f32 = 34.0;
const COL_HEADER_H: f32 = 24.0;
const STATUS_BAR_H: f32 = 24.0;
const DRAWER_H: f32 = 168.0;
const ROW_HEADER_W: f32 = 58.0;
const DEFAULT_ROW_H: u32 = 24;
const DEFAULT_COL_W: u32 = 100;

struct AppState {
    window: Option<Arc<Window>>,
    renderer: Option<FrameRenderer>,
    rows: AxisLayout,
    cols: AxisLayout,
    scroll_x: u64,
    scroll_y: u64,
    selection: Selection,
    cursor_pos: (f64, f64),
    modifiers: ModifiersState,
    formula_bar: FormulaBar,
    model: DesktopModel,
    bench_frames: Option<u32>,
    bench_done: u32,
    bench_start: Option<Instant>,
}

impl AppState {
    fn new(bench_frames: Option<u32>, initial_file: Option<PathBuf>) -> Self {
        let mut model = DesktopModel::new();
        if let Some(path) = initial_file {
            if let Err(e) = model.open_file(&path) {
                model.status_msg = format!("Open error: {e}");
            }
        }
        let mut formula_bar = FormulaBar::new();
        formula_bar.begin_enter(model.raw_of(1, 1));
        formula_bar.set_mode(FormulaBarMode::Ready);

        Self {
            window: None,
            renderer: None,
            rows: AxisLayout::new(MAX_ROWS, DEFAULT_ROW_H),
            cols: AxisLayout::new(MAX_COLS, DEFAULT_COL_W),
            scroll_x: 0,
            scroll_y: 0,
            selection: Selection::range(1, 1, 1, 1),
            cursor_pos: (0.0, 0.0),
            modifiers: ModifiersState::empty(),
            formula_bar,
            model,
            bench_frames,
            bench_done: 0,
            bench_start: None,
        }
    }

    fn sync_formula_bar_to_active(&mut self) {
        let raw = self
            .model
            .raw_of(self.selection.active_row, self.selection.active_col)
            .to_owned();
        self.formula_bar.begin_enter(&raw);
        self.formula_bar.set_mode(FormulaBarMode::Ready);
    }

    fn commit_formula_bar(&mut self) {
        let raw = self.formula_bar.commit();
        self.model
            .set_cell_raw(self.selection.active_row, self.selection.active_col, &raw);
    }

    fn ensure_active_visible(&mut self, vw: f32, vh: f32) {
        let grid_w = (vw - ROW_HEADER_W).max(1.0) as u64;
        let grid_h = (vh - FORMULA_BAR_H - COL_HEADER_H - STATUS_BAR_H).max(1.0) as u64;
        let r_top = self.rows.offset_of(self.selection.active_row);
        let r_bot = r_top + u64::from(self.rows.size_of(self.selection.active_row));
        if r_top < self.scroll_y {
            self.scroll_y = r_top;
        } else if r_bot > self.scroll_y + grid_h {
            self.scroll_y = r_bot.saturating_sub(grid_h);
        }
        let c_left = self.cols.offset_of(self.selection.active_col);
        let c_right = c_left + u64::from(self.cols.size_of(self.selection.active_col));
        if c_left < self.scroll_x {
            self.scroll_x = c_left;
        } else if c_right > self.scroll_x + grid_w {
            self.scroll_x = c_right.saturating_sub(grid_w);
        }
    }

    fn redraw(&mut self) {
        let Some(r) = self.renderer.as_mut() else {
            return;
        };
        let (vw, vh) = r.logical_size();
        let grid_top = FORMULA_BAR_H + COL_HEADER_H;
        let drawer_h = if self.model.panel_kind != PanelKind::None {
            DRAWER_H
        } else {
            0.0
        };
        let status_top = (vh - STATUS_BAR_H).max(grid_top);
        let drawer_top = (status_top - drawer_h).max(grid_top);
        let grid_w = (vw - ROW_HEADER_W).max(1.0);
        let grid_h = (drawer_top - grid_top).max(1.0);

        let col_bg_bar = 0x00F2_F4_F7;
        let col_header_bg = 0x00EB_ED_F2;
        let col_line = 0x00D4_D9_E0;
        let col_accent = 0x000F_7D_52;
        let col_text = 0x001F_24_2B;
        let col_muted = 0x0059_63_70;
        let col_white = 0x00FF_FF_FF;

        let risk_score = self.model.risk_report.risk_score;
        let risk_bg = if risk_score >= 50 {
            0x00C6_28_28
        } else if risk_score > 0 {
            0x00B2_6A_00
        } else {
            col_accent
        };
        let risk_label = format!("RISK {risk_score}");

        let active_label = format!(
            "{}{}",
            col_index_to_label(self.selection.active_col).unwrap_or_else(|_| "?".into()),
            self.selection.active_row
        );
        let fb_prefix = if self.formula_bar.mode() == FormulaBarMode::Edit {
            "fx [EDIT] "
        } else {
            "fx  "
        };
        let fb_text = format!("{fb_prefix}{}", self.formula_bar.text());
        let status_text = self.model.status_msg.clone();
        let panel_kind = self.model.panel_kind;
        let panel_title = self.model.panel_title.clone();
        let panel_lines = self.model.panel_lines.clone();

        let Some((r_first, r_last)) = self.rows.visible_range(self.scroll_y, grid_h as u64 + 1) else {
            return;
        };
        let Some((c_first, c_last)) = self.cols.visible_range(self.scroll_x, grid_w as u64 + 1) else {
            return;
        };

        let rows = &self.rows;
        let cols = &self.cols;
        let model = &self.model;
        let scroll_x = self.scroll_x;
        let scroll_y = self.scroll_y;
        let sel_bounds = self.selection.bounds();

        let _ = r.draw(|c| {
            // Formula bar + Risk badge
            let badge_w = 82.0;
            c.fill_rect(0.0, 0.0, vw, FORMULA_BAR_H, col_bg_bar, 255);
            c.fill_rect(0.0, FORMULA_BAR_H - 1.0, vw, 1.0, col_line, 255);
            c.fill_rect(6.0, 5.0, 74.0, FORMULA_BAR_H - 10.0, col_white, 255);
            c.fill_rect(88.0, 5.0, (vw - 96.0 - badge_w - 8.0).max(40.0), FORMULA_BAR_H - 10.0, col_white, 255);
            c.fill_rect(vw - badge_w - 6.0, 5.0, badge_w, FORMULA_BAR_H - 10.0, risk_bg, 255);
            c.draw_text(&active_label, 12.0, 22.0, 78.0, col_text);
            c.draw_text(&fb_text, 94.0, 22.0, vw - badge_w - 16.0, col_text);
            c.draw_text(&risk_label, vw - badge_w + 4.0, 22.0, vw - 8.0, col_white);

            // Headers background
            c.fill_rect(0.0, FORMULA_BAR_H, vw, COL_HEADER_H, col_header_bg, 255);
            c.fill_rect(0.0, FORMULA_BAR_H, ROW_HEADER_W, drawer_top - FORMULA_BAR_H, col_header_bg, 255);

            // Rows, horizontal lines, row headers & live cell text
            for row in r_first..=r_last {
                let ry = grid_top + (rows.offset_of(row) as f32 - scroll_y as f32);
                let rh = rows.size_of(row) as f32;
                if rh <= 0.0 || ry > drawer_top {
                    continue;
                }
                c.fill_rect(0.0, ry + rh - 1.0, vw, 1.0, col_line, 255);
                let rlabel = row.to_string();
                c.draw_text(&rlabel, 8.0, ry + rh * 0.72, ROW_HEADER_W - 4.0, col_muted);

                for col in c_first..=c_last {
                    let cx = ROW_HEADER_W + (cols.offset_of(col) as f32 - scroll_x as f32);
                    let cw = cols.size_of(col) as f32;
                    if cw <= 0.0 || cx > vw {
                        continue;
                    }
                    let disp = model.display_of(row, col);
                    if !disp.is_empty() {
                        c.draw_text(&disp, cx + 6.0, ry + rh * 0.72, cx + cw - 4.0, col_text);
                    }
                }
            }

            // Vertical lines & column headers
            for col in c_first..=c_last {
                let cx = ROW_HEADER_W + (cols.offset_of(col) as f32 - scroll_x as f32);
                let cw = cols.size_of(col) as f32;
                if cw <= 0.0 || cx > vw {
                    continue;
                }
                c.fill_rect(cx + cw - 1.0, FORMULA_BAR_H, 1.0, drawer_top - FORMULA_BAR_H, col_line, 255);
                let clabel = col_index_to_label(col).unwrap_or_default();
                c.draw_text(&clabel, cx + 8.0, FORMULA_BAR_H + 17.0, cx + cw - 4.0, col_muted);
            }

            // Header dividers
            c.fill_rect(0.0, grid_top - 1.0, vw, 1.0, col_line, 255);
            c.fill_rect(ROW_HEADER_W - 1.0, FORMULA_BAR_H, 1.0, drawer_top - FORMULA_BAR_H, col_line, 255);

            // Selection rectangle
            let (r0, c0, r1, c1) = sel_bounds;
            let sx = ROW_HEADER_W + (cols.offset_of(c0) as f32 - scroll_x as f32);
            let sy = grid_top + (rows.offset_of(r0) as f32 - scroll_y as f32);
            let sw = (cols.offset_of(c1) + u64::from(cols.size_of(c1)) - cols.offset_of(c0)) as f32;
            let sh = (rows.offset_of(r1) + u64::from(rows.size_of(r1)) - rows.offset_of(r0)) as f32;
            if sx + sw > ROW_HEADER_W && sy + sh > grid_top && sy < drawer_top {
                c.fill_rect(sx, sy, sw, sh, col_accent, 26);
                let b = 2.0;
                c.fill_rect(sx, sy, sw, b, col_accent, 255);
                c.fill_rect(sx, sy + sh - b, sw, b, col_accent, 255);
                c.fill_rect(sx, sy, b, sh, col_accent, 255);
                c.fill_rect(sx + sw - b, sy, b, sh, col_accent, 255);
            }

            // Multi-line X-Ray / PR-diff drawer
            if panel_kind != PanelKind::None {
                c.fill_rect(0.0, drawer_top, vw, drawer_h, 0x00F8_FA_FC, 255);
                c.fill_rect(0.0, drawer_top, vw, 2.0, col_accent, 255);
                c.fill_rect(0.0, drawer_top + 2.0, vw, 28.0, col_header_bg, 255);
                c.draw_text(&panel_title, 12.0, drawer_top + 21.0, vw - 220.0, col_text);
                if panel_kind == PanelKind::PrDiff {
                    // Accept button: [vw - 200, drawer_top + 4, 88, 22]
                    c.fill_rect(vw - 200.0, drawer_top + 4.0, 88.0, 22.0, col_accent, 255);
                    c.draw_text("Accept", vw - 180.0, drawer_top + 20.0, vw - 114.0, col_white);
                    // Reject button: [vw - 102, drawer_top + 4, 88, 22]
                    c.fill_rect(vw - 102.0, drawer_top + 4.0, 88.0, 22.0, 0x00C6_28_28, 255);
                    c.draw_text("Reject", vw - 82.0, drawer_top + 20.0, vw - 16.0, col_white);
                }
                for (i, line) in panel_lines.iter().take(7).enumerate() {
                    let ly = drawer_top + 48.0 + (i as f32) * 18.0;
                    if ly < status_top - 4.0 {
                        c.draw_text(line, 14.0, ly, vw - 14.0, col_text);
                    }
                }
            }

            // Status bar
            c.fill_rect(0.0, status_top, vw, STATUS_BAR_H, col_bg_bar, 255);
            c.fill_rect(0.0, status_top, vw, 1.0, col_line, 255);
            c.draw_text(&status_text, 10.0, status_top + 16.0, vw - 10.0, col_muted);
        });
    }
}

impl ApplicationHandler for AppState {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("ClearGrid")
            .with_inner_size(LogicalSize::new(1100.0, 680.0));
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        let renderer = FrameRenderer::new(window.clone()).expect("init softbuffer renderer");
        self.window = Some(window.clone());
        self.renderer = Some(renderer);
        if self.bench_frames.is_some() {
            self.bench_start = Some(Instant::now());
        }
        window.request_redraw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::DroppedFile(path) => {
                if let Err(e) = self.model.open_file(&path) {
                    self.model.status_msg = format!("Open error: {e}");
                }
                self.sync_formula_bar_to_active();
                if let Some(w) = self.window.as_ref() {
                    w.request_redraw();
                }
            }
            WindowEvent::Resized(size) => {
                if let (Some(r), Some(w)) = (self.renderer.as_mut(), self.window.as_ref()) {
                    r.resize(size.width, size.height, w.scale_factor() as f32);
                    w.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -(y * 72.0) as i64,
                    MouseScrollDelta::PixelDelta(p) => -p.y as i64,
                };
                self.scroll_y = (self.scroll_y as i64 + dy).max(0) as u64;
                if let Some(w) = self.window.as_ref() {
                    w.request_redraw();
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                // Check PR-diff drawer Accept / Reject buttons first.
                let btn_action = self.renderer.as_ref().and_then(|r| {
                    if self.model.panel_kind != PanelKind::PrDiff {
                        return None;
                    }
                    let (vw, vh) = r.logical_size();
                    let sf = f64::from(r.scale_factor);
                    let lx = (self.cursor_pos.0 / sf) as f32;
                    let ly = (self.cursor_pos.1 / sf) as f32;
                    let status_top = (vh - STATUS_BAR_H).max(FORMULA_BAR_H + COL_HEADER_H);
                    let drawer_top = (status_top - DRAWER_H).max(FORMULA_BAR_H + COL_HEADER_H);
                    if ly >= drawer_top + 4.0 && ly <= drawer_top + 26.0 {
                        if lx >= vw - 200.0 && lx <= vw - 112.0 {
                            return Some("accept");
                        }
                        if lx >= vw - 102.0 && lx <= vw - 14.0 {
                            return Some("reject");
                        }
                    }
                    None
                });
                if let Some(act) = btn_action {
                    if act == "accept" {
                        self.model.accept_active_branch();
                    } else {
                        self.model.reject_active_branch();
                    }
                    self.sync_formula_bar_to_active();
                    if let Some(w) = self.window.as_ref() {
                        w.request_redraw();
                    }
                    return;
                }
                let hit = self.renderer.as_ref().and_then(|r| {
                    let (_, vh) = r.logical_size();
                    let drawer_h = if self.model.panel_kind != PanelKind::None { DRAWER_H } else { 0.0 };
                    let drawer_top = vh - STATUS_BAR_H - drawer_h;
                    let sf = f64::from(r.scale_factor);
                    let lx = self.cursor_pos.0 / sf;
                    let ly = self.cursor_pos.1 / sf;
                    let grid_top = f64::from(FORMULA_BAR_H + COL_HEADER_H);
                    if lx > f64::from(ROW_HEADER_W) && ly > grid_top && ly < f64::from(drawer_top) {
                        let gx = self.scroll_x + (lx - f64::from(ROW_HEADER_W)) as u64;
                        let gy = self.scroll_y + (ly - grid_top) as u64;
                        if let (Some(row), Some(col)) = (self.rows.hit_test(gy), self.cols.hit_test(gx)) {
                            return Some((row, col));
                        }
                    }
                    None
                });
                if let Some((row, col)) = hit {
                    if self.formula_bar.mode() == FormulaBarMode::Edit {
                        self.commit_formula_bar();
                    }
                    self.selection = Selection::range(row, col, row, col);
                    self.sync_formula_bar_to_active();
                    if let Some(w) = self.window.as_ref() {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_pos = (position.x, position.y);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let ctrl = self.modifiers.control_key() || self.modifiers.super_key();
                let editing = self.formula_bar.mode() == FormulaBarMode::Edit;
                if ctrl {
                    if let Key::Character(ref ch) = event.logical_key {
                        match ch.as_str().to_ascii_lowercase().as_str() {
                            "z" => {
                                self.model.undo();
                                self.sync_formula_bar_to_active();
                            }
                            "y" => {
                                self.model.redo();
                                self.sync_formula_bar_to_active();
                            }
                            "s" => {
                                let picked = rfd::FileDialog::new()
                                    .add_filter("ClearGrid / Excel", &["xlsx", "cgrid"])
                                    .set_file_name(
                                        self.model
                                            .active_file
                                            .as_ref()
                                            .and_then(|p| p.file_name())
                                            .and_then(|n| n.to_str())
                                            .unwrap_or("workbook.cgrid"),
                                    )
                                    .save_file();
                                if let Some(target) = picked {
                                    if let Err(e) = self.model.save_file(&target) {
                                        self.model.status_msg = format!("Save error: {e}");
                                    }
                                }
                            }
                            "o" => {
                                let picked = rfd::FileDialog::new()
                                    .add_filter("Spreadsheets", &["xlsx", "xltx", "cgrid"])
                                    .pick_file();
                                if let Some(target) = picked {
                                    if let Err(e) = self.model.open_file(&target) {
                                        self.model.status_msg = format!("Open error: {e}");
                                    }
                                    self.sync_formula_bar_to_active();
                                }
                            }
                            "d" => self.model.toggle_xray(self.selection.active_row, self.selection.active_col),
                            "b" => self.model.toggle_pr_diff(),
                            _ => {}
                        }
                        if let Some(w) = self.window.as_ref() {
                            w.request_redraw();
                        }
                        return;
                    }
                }
                match event.logical_key {
                    Key::Named(NamedKey::F2) => {
                        let cur = self.formula_bar.text().to_owned();
                        self.formula_bar.begin_edit(&cur);
                    }
                    Key::Named(NamedKey::F5) => self.model.recalculate_volatile(),
                    Key::Named(NamedKey::Escape) => {
                        self.formula_bar.cancel();
                        self.model.close_panel();
                        self.sync_formula_bar_to_active();
                    }
                    Key::Named(NamedKey::Enter) => {
                        if editing {
                            self.commit_formula_bar();
                        }
                        let next_r = (self.selection.active_row + 1).min(MAX_ROWS);
                        self.selection = Selection::range(next_r, self.selection.active_col, next_r, self.selection.active_col);
                        self.sync_formula_bar_to_active();
                    }
                    Key::Named(NamedKey::Backspace) if editing => {
                        let mut cur = self.formula_bar.text().to_owned();
                        cur.pop();
                        self.formula_bar.begin_edit(&cur);
                    }
                    Key::Named(NamedKey::ArrowDown) if !editing => {
                        let nr = (self.selection.active_row + 1).min(MAX_ROWS);
                        self.selection = Selection::range(nr, self.selection.active_col, nr, self.selection.active_col);
                        self.sync_formula_bar_to_active();
                    }
                    Key::Named(NamedKey::ArrowUp) if !editing => {
                        let nr = self.selection.active_row.saturating_sub(1).max(1);
                        self.selection = Selection::range(nr, self.selection.active_col, nr, self.selection.active_col);
                        self.sync_formula_bar_to_active();
                    }
                    Key::Named(NamedKey::ArrowRight) if !editing => {
                        let nc = (self.selection.active_col + 1).min(MAX_COLS);
                        self.selection = Selection::range(self.selection.active_row, nc, self.selection.active_row, nc);
                        self.sync_formula_bar_to_active();
                    }
                    Key::Named(NamedKey::ArrowLeft) if !editing => {
                        let nc = self.selection.active_col.saturating_sub(1).max(1);
                        self.selection = Selection::range(self.selection.active_row, nc, self.selection.active_row, nc);
                        self.sync_formula_bar_to_active();
                    }
                    Key::Character(ref ch) if !editing && self.model.panel_kind == PanelKind::PrDiff && ch.eq_ignore_ascii_case("a") => {
                        self.model.accept_active_branch();
                        self.sync_formula_bar_to_active();
                    }
                    Key::Character(ref ch) if !editing && self.model.panel_kind == PanelKind::PrDiff && ch.eq_ignore_ascii_case("r") => {
                        self.model.reject_active_branch();
                        self.sync_formula_bar_to_active();
                    }
                    Key::Character(ref ch) => {
                        let mut cur = if editing {
                            self.formula_bar.text().to_owned()
                        } else {
                            String::new()
                        };
                        cur.push_str(ch.as_str());
                        self.formula_bar.begin_edit(&cur);
                    }
                    _ => {}
                }
                let dims = self.renderer.as_ref().map(|r| r.logical_size());
                if let Some((vw, vh)) = dims {
                    self.ensure_active_visible(vw, vh);
                }
                if let Some(w) = self.window.as_ref() {
                    w.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                self.redraw();
                if let Some(target) = self.bench_frames {
                    self.bench_done += 1;
                    self.scroll_y = (self.scroll_y + 48) % (20_000 * u64::from(DEFAULT_ROW_H));
                    if self.bench_done >= target {
                        let secs = self.bench_start.map(|t| t.elapsed().as_secs_f64()).unwrap_or(1.0);
                        let fps = self.bench_done as f64 / secs.max(1e-6);
                        let ms = (secs * 1000.0) / self.bench_done as f64;
                        println!(
                            "[desktop-bench] frames={} elapsed={:.3}s avg_frame={:.2}ms fps={:.1}",
                            self.bench_done, secs, ms, fps
                        );
                        event_loop.exit();
                    } else if let Some(w) = self.window.as_ref() {
                        w.request_redraw();
                    }
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bench_frames = args
        .iter()
        .position(|a| a == "--bench-scroll")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse::<u32>().ok())
        .or_else(|| {
            if args.iter().any(|a| a == "--bench-scroll") {
                Some(240)
            } else {
                None
            }
        });
    let initial_file = args
        .iter()
        .skip(1)
        .find(|a| !a.starts_with("--") && !a.chars().all(|c| c.is_ascii_digit()))
        .map(PathBuf::from);

    let event_loop = EventLoop::new().expect("create event loop");
    let mut app = AppState::new(bench_frames, initial_file);
    let _ = event_loop.run_app(&mut app);
}
