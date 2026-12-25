#![forbid(unsafe_code)]

mod app;
mod app_model;
mod control;
mod dialogs;
mod fn_catalog;
mod formula_bar;
mod grid_editor;
mod grid_interact;
mod grid_paint;
mod icons;
mod ribbon;
mod sheet_chart;
mod snapshot;
mod theme;
mod widgets;

use std::path::PathBuf;

use app::{AppOptions, ClearGridApp, Screen};
use theme::ThemeMode;

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1).cloned())
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();

    let snapshot_path = arg_value(&args, "--snapshot").map(PathBuf::from);
    let control_port = arg_value(&args, "--control").and_then(|s| s.parse::<u16>().ok());
    let initial_tab = arg_value(&args, "--tab").and_then(|s| s.parse::<usize>().ok());
    let initial_dialog = arg_value(&args, "--dialog");
    let bench_frames = if args.iter().any(|a| a == "--bench-scroll") {
        Some(
            arg_value(&args, "--bench-scroll")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(240),
        )
    } else {
        None
    };

    let initial_theme = match arg_value(&args, "--theme").as_deref() {
        Some("dark") => ThemeMode::Dark,
        _ => ThemeMode::Light,
    };

    let initial_screen = if bench_frames.is_some() || initial_tab.is_some() || initial_dialog.is_some() {
        Screen::Grid
    } else {
        match arg_value(&args, "--screen").as_deref() {
            Some("grid") => Screen::Grid,
            _ => Screen::Start,
        }
    };

    let flag_takes_val = [
        "--snapshot",
        "--control",
        "--theme",
        "--screen",
        "--bench-scroll",
        "--tab",
        "--dialog",
        "--size",
    ];
    let (win_w, win_h) = arg_value(&args, "--size")
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
        })
        .unwrap_or((1180.0, 720.0));
    let mut initial_file: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        let a = &args[i];
        if flag_takes_val.contains(&a.as_str()) {
            i += 2;
            continue;
        }
        if !a.starts_with("--") {
            initial_file = Some(PathBuf::from(a));
            break;
        }
        i += 1;
    }

    let viewport = egui::ViewportBuilder::default()
        .with_title("ClearGrid")
        .with_inner_size([win_w, win_h])
        .with_min_inner_size([960.0, 560.0]);

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let opts = AppOptions {
        initial_screen,
        initial_theme,
        initial_file,
        snapshot_path,
        control_port,
        bench_frames,
        initial_tab: initial_tab.unwrap_or(1), // default to Home tab (index 1 after File)
        initial_dialog,
    };

    eframe::run_native(
        "ClearGrid",
        native_options,
        Box::new(|cc| Ok(Box::new(ClearGridApp::new(cc, opts)))),
    )
}
