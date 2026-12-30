#![forbid(unsafe_code)]

//! Design tokens for ClearGrid light & dark themes with automated WCAG 2.x contrast verification.
//! Text pairs enforce >= 4.5:1; icon / non-text UI pairs enforce >= 3.0:1.

use egui::Color32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

impl ThemeMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Tokens {
    pub mode: ThemeMode,
    // Surfaces
    pub bg_window: Color32,
    pub bg_panel: Color32,
    pub bg_ribbon: Color32,
    pub bg_input: Color32,
    pub bg_grid: Color32,
    pub bg_header: Color32,
    pub bg_hover: Color32,
    pub bg_active: Color32,
    pub bg_card: Color32,
    // Lines
    pub border: Color32,
    pub grid_line: Color32,
    // Typography
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_grid: Color32,
    pub text_on_accent: Color32,
    // Icons & Accents
    pub icon_primary: Color32,
    pub icon_muted: Color32,
    pub icon_blue: Color32,
    pub icon_amber: Color32,
    pub icon_danger: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_soft: Color32,
    pub danger: Color32,
    pub warning: Color32,
}

impl Tokens {
    pub const fn light() -> Self {
        Self {
            mode: ThemeMode::Light,
            bg_window: Color32::from_rgb(0xF3, 0xF3, 0xF3),
            bg_panel: Color32::from_rgb(0xF3, 0xF3, 0xF3),
            bg_ribbon: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            bg_input: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            bg_grid: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            bg_header: Color32::from_rgb(0xF7, 0xF7, 0xF7),
            bg_hover: Color32::from_rgb(0xEB, 0xEB, 0xEB),
            bg_active: Color32::from_rgb(0xDF, 0xF0, 0xE6),
            bg_card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            border: Color32::from_rgb(0xDC, 0xDC, 0xDC),
            grid_line: Color32::from_rgb(0xE1, 0xE3, 0xE6),
            text_primary: Color32::from_rgb(0x20, 0x22, 0x25),
            text_secondary: Color32::from_rgb(0x55, 0x5B, 0x63),
            text_grid: Color32::from_rgb(0x1B, 0x1D, 0x20),
            text_on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            icon_primary: Color32::from_rgb(0x2C, 0x31, 0x37),
            icon_muted: Color32::from_rgb(0x5E, 0x65, 0x6E),
            icon_blue: Color32::from_rgb(0x1A, 0x5E, 0xAE),
            icon_amber: Color32::from_rgb(0x9E, 0x62, 0x00),
            icon_danger: Color32::from_rgb(0xB8, 0x28, 0x1E),
            accent: Color32::from_rgb(0x10, 0x74, 0x3E),
            accent_hover: Color32::from_rgb(0x0B, 0x5D, 0x31),
            accent_soft: Color32::from_rgba_premultiplied(1, 10, 5, 22),
            danger: Color32::from_rgb(0xB8, 0x28, 0x1E),
            warning: Color32::from_rgb(0x9A, 0x57, 0x00),
        }
    }

    pub const fn dark() -> Self {
        Self {
            mode: ThemeMode::Dark,
            bg_window: Color32::from_rgb(0x1C, 0x1E, 0x22),
            bg_panel: Color32::from_rgb(0x1C, 0x1E, 0x22),
            bg_ribbon: Color32::from_rgb(0x2B, 0x2E, 0x33),
            bg_input: Color32::from_rgb(0x16, 0x18, 0x1B),
            bg_grid: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            bg_header: Color32::from_rgb(0x26, 0x29, 0x2E),
            bg_hover: Color32::from_rgb(0x3A, 0x3E, 0x45),
            bg_active: Color32::from_rgb(0x1F, 0x40, 0x30),
            bg_card: Color32::from_rgb(0x27, 0x2A, 0x2F),
            border: Color32::from_rgb(0x3F, 0x43, 0x4B),
            grid_line: Color32::from_rgb(0xDC, 0xE1, 0xE8),
            text_primary: Color32::from_rgb(0xF0, 0xF2, 0xF5),
            text_secondary: Color32::from_rgb(0xB4, 0xBA, 0xC4),
            text_grid: Color32::from_rgb(0x1B, 0x1D, 0x20),
            text_on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            icon_primary: Color32::from_rgb(0xDD, 0xE2, 0xE9),
            icon_muted: Color32::from_rgb(0x9E, 0xA6, 0xB2),
            icon_blue: Color32::from_rgb(0x6B, 0xAA, 0xF5),
            icon_amber: Color32::from_rgb(0xEC, 0xAE, 0x3C),
            icon_danger: Color32::from_rgb(0xEC, 0x6E, 0x66),
            accent: Color32::from_rgb(0x16, 0x7A, 0x46),
            accent_hover: Color32::from_rgb(0x1C, 0x8E, 0x52),
            accent_soft: Color32::from_rgba_premultiplied(2, 14, 8, 34),
            danger: Color32::from_rgb(0xC6, 0x2E, 0x26),
            warning: Color32::from_rgb(0x9E, 0x5C, 0x00),
        }
    }

    pub const fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self::light(),
            ThemeMode::Dark => Self::dark(),
        }
    }

    /// Apply these tokens to the global `egui::Context` visuals so native widgets match.
    pub fn apply(&self, ctx: &egui::Context) {
        let mut visuals = match self.mode {
            ThemeMode::Light => egui::Visuals::light(),
            ThemeMode::Dark => egui::Visuals::dark(),
        };
        visuals.window_fill = self.bg_card;
        visuals.window_stroke = egui::Stroke::new(1.0_f32, self.border);
        visuals.window_corner_radius = 8.0.into();
        visuals.window_shadow = egui::Shadow {
            offset: [0, 3],
            blur: 10,
            spread: 0,
            color: Color32::from_black_alpha(if matches!(self.mode, ThemeMode::Light) { 20 } else { 64 }),
        };
        visuals.popup_shadow = egui::Shadow {
            offset: [0, 2],
            blur: 6,
            spread: 0,
            color: Color32::from_black_alpha(if matches!(self.mode, ThemeMode::Light) { 18 } else { 52 }),
        };
        visuals.panel_fill = self.bg_window;
        visuals.faint_bg_color = self.bg_ribbon;
        visuals.extreme_bg_color = self.bg_input;
        visuals.selection.bg_fill = self.accent;
        visuals.selection.stroke = egui::Stroke::new(1.0_f32, self.text_on_accent);
        visuals.widgets.noninteractive.bg_fill = self.bg_window;
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, self.border);
        visuals.widgets.noninteractive.corner_radius = 4.0.into();
        visuals.widgets.inactive.bg_fill = self.bg_ribbon;
        visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, self.border);
        visuals.widgets.inactive.corner_radius = 4.0.into();
        visuals.widgets.inactive.expansion = 0.0;
        visuals.widgets.hovered.bg_fill = self.bg_hover;
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.hovered.corner_radius = 4.0.into();
        visuals.widgets.hovered.expansion = 0.0;
        visuals.widgets.active.bg_fill = self.bg_active;
        visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.active.corner_radius = 4.0.into();
        visuals.widgets.active.expansion = 0.0;
        visuals.widgets.open.corner_radius = 4.0.into();
        visuals.widgets.open.expansion = 0.0;
        ctx.set_visuals(visuals);
    }
}

/// WCAG 2.x relative luminance for an sRGB `Color32` (0.0 ..= 1.0).
#[allow(dead_code)]
pub fn relative_luminance(c: Color32) -> f64 {
    fn ch(v: u8) -> f64 {
        let s = f64::from(v) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
}

/// WCAG 2.x contrast ratio between two opaque colors (1.0 ..= 21.0).
#[allow(dead_code)]
pub fn contrast_ratio(a: Color32, b: Color32) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_theme(t: Tokens, name: &str) {
        let text_pairs: &[(&str, Color32, Color32)] = &[
            ("primary/window", t.text_primary, t.bg_window),
            ("primary/panel", t.text_primary, t.bg_panel),
            ("primary/ribbon", t.text_primary, t.bg_ribbon),
            ("grid/bg_grid", t.text_grid, t.bg_grid),
            ("primary/header", t.text_primary, t.bg_header),
            ("primary/card", t.text_primary, t.bg_card),
            ("primary/active", t.text_primary, t.bg_active),
            ("secondary/window", t.text_secondary, t.bg_window),
            ("secondary/panel", t.text_secondary, t.bg_panel),
            ("secondary/ribbon", t.text_secondary, t.bg_ribbon),
            ("secondary/header", t.text_secondary, t.bg_header),
            ("secondary/card", t.text_secondary, t.bg_card),
            ("on_accent/accent", t.text_on_accent, t.accent),
            ("on_accent/danger", t.text_on_accent, t.danger),
            ("on_accent/warning", t.text_on_accent, t.warning),
        ];
        for &(label, fg, bg) in text_pairs {
            let r = contrast_ratio(fg, bg);
            assert!(
                r >= 4.5,
                "[{name}] WCAG text pair '{label}' failed: {r:.2}:1 < 4.5:1"
            );
        }

        let icon_pairs: &[(&str, Color32, Color32)] = &[
            ("icon_primary/ribbon", t.icon_primary, t.bg_ribbon),
            ("icon_primary/panel", t.icon_primary, t.bg_panel),
            ("icon_primary/card", t.icon_primary, t.bg_card),
            ("icon_primary/hover", t.icon_primary, t.bg_hover),
            ("icon_muted/ribbon", t.icon_muted, t.bg_ribbon),
            ("icon_muted/panel", t.icon_muted, t.bg_panel),
            ("accent/window", t.accent, t.bg_window),
            ("accent/grid", t.accent, t.bg_grid),
            ("icon_blue/ribbon", t.icon_blue, t.bg_ribbon),
            ("icon_blue/panel", t.icon_blue, t.bg_panel),
            ("icon_blue/card", t.icon_blue, t.bg_card),
            ("icon_amber/ribbon", t.icon_amber, t.bg_ribbon),
            ("icon_amber/panel", t.icon_amber, t.bg_panel),
            ("icon_amber/card", t.icon_amber, t.bg_card),
            ("icon_danger/ribbon", t.icon_danger, t.bg_ribbon),
            ("icon_danger/panel", t.icon_danger, t.bg_panel),
            ("icon_danger/card", t.icon_danger, t.bg_card),
        ];
        for &(label, fg, bg) in icon_pairs {
            let r = contrast_ratio(fg, bg);
            assert!(
                r >= 3.0,
                "[{name}] WCAG icon pair '{label}' failed: {r:.2}:1 < 3.0:1"
            );
        }
    }

    #[test]
    fn light_theme_meets_wcag_aa() {
        check_theme(Tokens::light(), "light");
    }

    #[test]
    fn dark_theme_meets_wcag_aa() {
        check_theme(Tokens::dark(), "dark");
    }
}
