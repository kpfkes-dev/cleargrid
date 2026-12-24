#![forbid(unsafe_code)]

mod renderer;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use engine_core::{col_index_to_label, CellValue};
use functions_core::eval_with_core_functions;
use renderer::{GpuRenderer, QuadVertex, TextVertex};
use ui_grid::{AxisLayout, FormulaBar, FormulaBarMode, Selection, MAX_COLS, MAX_ROWS};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

const FORMULA_BAR_H: f32 = 34.0;
const COL_HEADER_H: f32 = 24.0;
const ROW_HEADER_W: f32 = 58.0;
const DEFAULT_ROW_H: u32 = 24;
const DEFAULT_COL_W: u32 = 100;

struct CellData {
    raw: String,
    display: String,
}

struct AppState {
    window: Option<Arc<Window>>,
    renderer: Option<GpuRenderer>,
    rows: AxisLayout,
    cols: AxisLayout,
    scroll_x: u64,
    scroll_y: u64,
    selection: Selection,
    cursor_pos: (f64, f64),
    formula_bar: FormulaBar,
    cells: BTreeMap<(u32, u32), CellData>,
    quads: Vec<QuadVertex>,
    texts: Vec<TextVertex>,
    bench_frames: Option<u32>,
    bench_done: u32,
    bench_start: Option<Instant>,
}

impl AppState {
    fn new(bench_frames: Option<u32>) -> Self {
        let mut cells = BTreeMap::new();
        let seed: &[(u32, u32, &str)] = &[
            (1, 1, "ClearGrid"),
            (1, 2, "Native Rust"),
            (1, 3, "Status"),
            (2, 1, "Rows"),
            (2, 2, "1048576"),
            (2, 3, "Virtualized"),
            (3, 1, "Cols"),
            (3, 2, "16384"),
            (3, 3, "Virtualized"),
            (4, 1, "Demo Formula"),
            (4, 2, "=SUM(10,20,30)"),
            (4, 3, "=ROUND(3.14159,2)"),
        ];
        for &(r, c, raw) in seed {
            let display = eval_display(raw);
            cells.insert(
                (r, c),
                CellData {
                    raw: raw.to_owned(),
                    display,
                },
            );
        }

        let mut formula_bar = FormulaBar::new();
        let init_raw = cells
            .get(&(1, 1))
            .map(|c| c.raw.as_str())
            .unwrap_or("");
        formula_bar.begin_enter(init_raw);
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
            formula_bar,
            cells,
            quads: Vec::with_capacity(2048),
            texts: Vec::with_capacity(4096),
            bench_frames,
            bench_done: 0,
            bench_start: None,
        }
    }

    fn sync_formula_bar_to_active(&mut self) {
        let key = (self.selection.active_row, self.selection.active_col);
        let raw = self.cells.get(&key).map(|c| c.raw.clone()).unwrap_or_default();
        self.formula_bar.begin_enter(&raw);
        self.formula_bar.set_mode(FormulaBarMode::Ready);
    }

    fn commit_formula_bar(&mut self) {
        let raw = self.formula_bar.commit();
        let key = (self.selection.active_row, self.selection.active_col);
        if raw.is_empty() {
            self.cells.remove(&key);
        } else {
            let display = eval_display(&raw);
            self.cells.insert(key, CellData { raw, display });
        }
    }

    fn ensure_active_visible(&mut self, vw: f32, vh: f32) {
        let grid_w = (vw - ROW_HEADER_W).max(1.0) as u64;
        let grid_h = (vh - FORMULA_BAR_H - COL_HEADER_H).max(1.0) as u64;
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
        let vw = r.config.width as f32 / r.scale_factor;
        let vh = r.config.height as f32 / r.scale_factor;
        let grid_top = FORMULA_BAR_H + COL_HEADER_H;
        let grid_w = (vw - ROW_HEADER_W).max(1.0);
        let grid_h = (vh - grid_top).max(1.0);

        self.quads.clear();
        self.texts.clear();

        let col_bg_bar = [0.95, 0.96, 0.97, 1.0];
        let col_header_bg = [0.92, 0.93, 0.95, 1.0];
        let col_line = [0.83, 0.85, 0.88, 1.0];
        let col_accent = [0.06, 0.49, 0.32, 1.0]; // ClearGrid green
        let col_sel_fill = [0.06, 0.49, 0.32, 0.10];
        let col_text = [0.12, 0.14, 0.17, 1.0];
        let col_muted = [0.35, 0.39, 0.44, 1.0];
        let col_white = [1.0, 1.0, 1.0, 1.0];

        // Formula bar background
        r.push_rect(&mut self.quads, 0.0, 0.0, vw, FORMULA_BAR_H, col_bg_bar);
        r.push_rect(&mut self.quads, 0.0, FORMULA_BAR_H - 1.0, vw, 1.0, col_line);
        // Active cell address box + formula input box
        r.push_rect(&mut self.quads, 6.0, 5.0, 74.0, FORMULA_BAR_H - 10.0, col_white);
        r.push_rect(&mut self.quads, 88.0, 5.0, (vw - 96.0).max(40.0), FORMULA_BAR_H - 10.0, col_white);

        let active_label = format!(
            "{}{}",
            col_index_to_label(self.selection.active_col).unwrap_or_else(|_| "?".into()),
            self.selection.active_row
        );
        r.push_text(&mut self.texts, &active_label, 12.0, 22.0, 78.0, col_text);
        let fb_prefix = if self.formula_bar.mode() == FormulaBarMode::Edit { "fx [EDIT] " } else { "fx  " };
        let fb_text = format!("{fb_prefix}{}", self.formula_bar.text());
        r.push_text(&mut self.texts, &fb_text, 94.0, 22.0, vw - 12.0, col_text);

        // Visible tracks from ui-grid AxisLayout
        let Some((r_first, r_last)) = self.rows.visible_range(self.scroll_y, grid_h as u64 + 1) else {
            return;
        };
        let Some((c_first, c_last)) = self.cols.visible_range(self.scroll_x, grid_w as u64 + 1) else {
            return;
        };

        // Headers background
        r.push_rect(&mut self.quads, 0.0, FORMULA_BAR_H, vw, COL_HEADER_H, col_header_bg);
        r.push_rect(&mut self.quads, 0.0, FORMULA_BAR_H, ROW_HEADER_W, vh - FORMULA_BAR_H, col_header_bg);

        // Grid cells, lines & text
        for row in r_first..=r_last {
            let ry = grid_top + (self.rows.offset_of(row) as f32 - self.scroll_y as f32);
            let rh = self.rows.size_of(row) as f32;
            if rh <= 0.0 || ry > vh {
                continue;
            }
            // Horizontal grid line
            r.push_rect(&mut self.quads, 0.0, ry + rh - 1.0, vw, 1.0, col_line);
            // Row header label
            let rlabel = row.to_string();
            r.push_text(&mut self.texts, &rlabel, 8.0, ry + rh * 0.72, ROW_HEADER_W - 4.0, col_muted);

            for col in c_first..=c_last {
                let cx = ROW_HEADER_W + (self.cols.offset_of(col) as f32 - self.scroll_x as f32);
                let cw = self.cols.size_of(col) as f32;
                if cw <= 0.0 || cx > vw {
                    continue;
                }
                if let Some(cell) = self.cells.get(&(row, col)) {
                    r.push_text(&mut self.texts, &cell.display, cx + 6.0, ry + rh * 0.72, cx + cw - 4.0, col_text);
                }
            }
        }

        // Vertical grid lines & column header labels
        for col in c_first..=c_last {
            let cx = ROW_HEADER_W + (self.cols.offset_of(col) as f32 - self.scroll_x as f32);
            let cw = self.cols.size_of(col) as f32;
            if cw <= 0.0 || cx > vw {
                continue;
            }
            r.push_rect(&mut self.quads, cx + cw - 1.0, FORMULA_BAR_H, 1.0, vh - FORMULA_BAR_H, col_line);
            let clabel = col_index_to_label(col).unwrap_or_default();
            r.push_text(&mut self.texts, &clabel, cx + 8.0, FORMULA_BAR_H + 17.0, cx + cw - 4.0, col_muted);
        }

        // Header divider lines
        r.push_rect(&mut self.quads, 0.0, grid_top - 1.0, vw, 1.0, col_line);
        r.push_rect(&mut self.quads, ROW_HEADER_W - 1.0, FORMULA_BAR_H, 1.0, vh - FORMULA_BAR_H, col_line);

        // Active cell selection rectangle
        let (r0, c0, r1, c1) = self.selection.bounds();
        let sx = ROW_HEADER_W + (self.cols.offset_of(c0) as f32 - self.scroll_x as f32);
        let sy = grid_top + (self.rows.offset_of(r0) as f32 - self.scroll_y as f32);
        let sw = (self.cols.offset_of(c1) + u64::from(self.cols.size_of(c1)) - self.cols.offset_of(c0)) as f32;
        let sh = (self.rows.offset_of(r1) + u64::from(self.rows.size_of(r1)) - self.rows.offset_of(r0)) as f32;
        if sx + sw > ROW_HEADER_W && sy + sh > grid_top {
            r.push_rect(&mut self.quads, sx, sy, sw, sh, col_sel_fill);
            let b = 2.0;
            r.push_rect(&mut self.quads, sx, sy, sw, b, col_accent);
            r.push_rect(&mut self.quads, sx, sy + sh - b, sw, b, col_accent);
            r.push_rect(&mut self.quads, sx, sy, b, sh, col_accent);
            r.push_rect(&mut self.quads, sx + sw - b, sy, b, sh, col_accent);
        }

        match r.render(&self.quads, &self.texts) {
            Ok(()) => {}
            Err(wgpu::SurfaceError::Lost) => r.resize(r.config.width, r.config.height, r.scale_factor),
            Err(wgpu::SurfaceError::OutOfMemory) => std::process::exit(1),
            Err(_) => {}
        }
    }
}

fn eval_display(raw: &str) -> String {
    if !raw.starts_with('=') {
        return raw.to_owned();
    }
    match eval_with_core_functions(raw) {
        CellValue::Number(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", n as i64)
            } else {
                format!("{n}")
            }
        }
        CellValue::Text(s) => s,
        CellValue::Bool(true) => "TRUE".to_owned(),
        CellValue::Bool(false) => "FALSE".to_owned(),
        CellValue::Error(e) => e.as_str().to_owned(),
        CellValue::Empty => String::new(),
        CellValue::Array { .. } => "#SPILL!".to_owned(),
        CellValue::Image(img) => img.alt_text,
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
        let renderer = GpuRenderer::new(window.clone()).expect("init wgpu renderer");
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
                let hit = self.renderer.as_ref().and_then(|r| {
                    let sf = f64::from(r.scale_factor);
                    let lx = self.cursor_pos.0 / sf;
                    let ly = self.cursor_pos.1 / sf;
                    let grid_top = f64::from(FORMULA_BAR_H + COL_HEADER_H);
                    if lx > f64::from(ROW_HEADER_W) && ly > grid_top {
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
                let editing = self.formula_bar.mode() == FormulaBarMode::Edit;
                match event.logical_key {
                    Key::Named(NamedKey::F2) => {
                        let cur = self.formula_bar.text().to_owned();
                        self.formula_bar.begin_edit(&cur);
                    }
                    Key::Named(NamedKey::Escape) => {
                        self.formula_bar.cancel();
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
                let dims = self
                    .renderer
                    .as_ref()
                    .map(|r| (r.config.width as f32 / r.scale_factor, r.config.height as f32 / r.scale_factor));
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
                            "[gpu-bench] frames={} elapsed={:.3}s avg_frame={:.2}ms fps={:.1}",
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

    let event_loop = EventLoop::new().expect("create event loop");
    let mut app = AppState::new(bench_frames);
    let _ = event_loop.run_app(&mut app);
}
