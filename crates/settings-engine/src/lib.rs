#![forbid(unsafe_code)]

//! ClearGrid `settings-engine`: app config, workbook calc/display flags, OS-native keybinds.

use engine_core::DateSystem;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CalcMode {
    #[default]
    Automatic,
    AutomaticExceptTables,
    Manual,
}

impl CalcMode {
    pub const fn as_xml(self) -> &'static str {
        match self {
            Self::Automatic => "auto",
            Self::AutomaticExceptTables => "autoNoTable",
            Self::Manual => "manual",
        }
    }

    pub fn from_xml(raw: &str) -> Self {
        match raw {
            "autoNoTable" => Self::AutomaticExceptTables,
            "manual" => Self::Manual,
            _ => Self::Automatic,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RefStyle {
    #[default]
    A1,
    R1C1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorkbookSettings {
    pub calc_mode: CalcMode,
    pub iterative: bool,
    pub max_iter: u32,
    pub max_change: f64,
    pub ref_style: RefStyle,
    pub date_system: DateSystem,
    pub precision_as_displayed: bool,
}

impl Default for WorkbookSettings {
    fn default() -> Self {
        Self {
            calc_mode: CalcMode::Automatic,
            iterative: false,
            max_iter: 100,
            max_change: 0.001,
            ref_style: RefStyle::A1,
            date_system: DateSystem::Date1900,
            precision_as_displayed: false,
        }
    }
}

impl WorkbookSettings {
    pub fn to_ooxml_fragment(&self) -> String {
        let d1904 = if self.date_system == DateSystem::Date1904 { "1" } else { "0" };
        let iter = if self.iterative { "1" } else { "0" };
        let ref_mode = match self.ref_style {
            RefStyle::A1 => "A1",
            RefStyle::R1C1 => "R1C1",
        };
        let prec = if self.precision_as_displayed { "1" } else { "0" };
        format!(
            "<workbookPr date1904=\"{d1904}\"/><calcPr calcMode=\"{}\" iterate=\"{iter}\" iterateCount=\"{}\" iterateDelta=\"{}\" refMode=\"{ref_mode}\" fullPrecision=\"{prec}\"/>",
            self.calc_mode.as_xml(),
            self.max_iter.clamp(1, 32_767),
            if self.max_change > 0.0 { self.max_change } else { 0.001 }
        )
    }

    pub fn from_ooxml_fragment(xml: &str) -> Self {
        let mut s = Self::default();
        if extract_attr(xml, "date1904").as_deref() == Some("1") {
            s.date_system = DateSystem::Date1904;
        }
        if let Some(m) = extract_attr(xml, "calcMode") {
            s.calc_mode = CalcMode::from_xml(&m);
        }
        if let Some(it) = extract_attr(xml, "iterate") {
            s.iterative = it == "1" || it.eq_ignore_ascii_case("true");
        }
        if let Some(cnt) = extract_attr(xml, "iterateCount").and_then(|v| v.parse::<u32>().ok()) {
            s.max_iter = cnt.clamp(1, 32_767);
        }
        if let Some(delta) = extract_attr(xml, "iterateDelta").and_then(|v| v.parse::<f64>().ok()) {
            if delta > 0.0 {
                s.max_change = delta;
            }
        }
        if extract_attr(xml, "refMode").as_deref() == Some("R1C1") {
            s.ref_style = RefStyle::R1C1;
        }
        if extract_attr(xml, "fullPrecision").as_deref() == Some("1") {
            s.precision_as_displayed = true;
        }
        s
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSettings {
    pub locale: String,
    pub theme: ThemeMode,
    pub default_font: String,
    pub default_font_size: u8,
    pub default_sheet_count: u8,
    pub autosave_enabled: bool,
    pub autosave_interval_secs: u32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            locale: "en".to_owned(),
            theme: ThemeMode::System,
            default_font: "Carlito".to_owned(),
            default_font_size: 11,
            default_sheet_count: 1,
            autosave_enabled: true,
            autosave_interval_secs: 60,
        }
    }
}

pub fn clamp_font_size(size: u32) -> u8 {
    size.clamp(6, 72) as u8
}

pub fn clamp_sheet_count(count: u32) -> u8 {
    count.clamp(1, 255) as u8
}

pub fn clamp_autosave_secs(secs: u32) -> u32 {
    secs.clamp(10, 3600)
}

impl AppSettings {
    pub fn normalize(&mut self) {
        self.default_font_size = clamp_font_size(u32::from(self.default_font_size));
        self.default_sheet_count = clamp_sheet_count(u32::from(self.default_sheet_count));
        self.autosave_interval_secs = clamp_autosave_secs(self.autosave_interval_secs);
    }

    pub fn to_kv(&self) -> String {
        format!(
            "locale={}\ntheme={}\ndefault_font={}\ndefault_font_size={}\ndefault_sheet_count={}\nautosave_enabled={}\nautosave_interval_secs={}\n",
            self.locale,
            self.theme.as_str(),
            self.default_font,
            self.default_font_size,
            self.default_sheet_count,
            self.autosave_enabled,
            self.autosave_interval_secs,
        )
    }

    pub fn from_kv(raw: &str) -> Self {
        let mut s = Self::default();
        for line in raw.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            match k.trim() {
                "locale" => s.locale = v.trim().to_owned(),
                "theme" => s.theme = ThemeMode::parse(v.trim()),
                "default_font" => s.default_font = v.trim().to_owned(),
                "default_font_size" => {
                    if let Ok(n) = v.trim().parse::<u32>() {
                        s.default_font_size = clamp_font_size(n);
                    }
                }
                "default_sheet_count" => {
                    if let Ok(n) = v.trim().parse::<u32>() {
                        s.default_sheet_count = clamp_sheet_count(n);
                    }
                }
                "autosave_enabled" => s.autosave_enabled = v.trim().eq_ignore_ascii_case("true"),
                "autosave_interval_secs" => {
                    if let Ok(n) = v.trim().parse::<u32>() {
                        s.autosave_interval_secs = clamp_autosave_secs(n);
                    }
                }
                _ => {}
            }
        }
        s.normalize();
        s
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Linux,
    MacOs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    EditCell,
    ToggleAbsRef,
    RecalcNow,
    AutoSum,
    FillDown,
    FillRight,
    CreateTable,
    ToggleFilter,
    InsertDate,
    InsertTime,
    ToggleFormulas,
    SelectCol,
    SelectRow,
    CommandPalette,
}

impl KeyAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "EditCell" => Some(Self::EditCell),
            "ToggleAbsRef" => Some(Self::ToggleAbsRef),
            "RecalcNow" => Some(Self::RecalcNow),
            "AutoSum" => Some(Self::AutoSum),
            "FillDown" => Some(Self::FillDown),
            "FillRight" => Some(Self::FillRight),
            "CreateTable" => Some(Self::CreateTable),
            "ToggleFilter" => Some(Self::ToggleFilter),
            "InsertDate" => Some(Self::InsertDate),
            "InsertTime" => Some(Self::InsertTime),
            "ToggleFormulas" => Some(Self::ToggleFormulas),
            "SelectCol" => Some(Self::SelectCol),
            "SelectRow" => Some(Self::SelectRow),
            "CommandPalette" => Some(Self::CommandPalette),
            _ => None,
        }
    }
}

pub fn shortcut_for(action: KeyAction, platform: Platform) -> String {
    let base = match action {
        KeyAction::EditCell => "F2",
        KeyAction::ToggleAbsRef => "F4",
        KeyAction::RecalcNow => "F9",
        KeyAction::AutoSum => "Alt+=",
        KeyAction::FillDown => "Ctrl+D",
        KeyAction::FillRight => "Ctrl+R",
        KeyAction::CreateTable => "Ctrl+T",
        KeyAction::ToggleFilter => "Ctrl+Shift+L",
        KeyAction::InsertDate => "Ctrl+;",
        KeyAction::InsertTime => "Ctrl+Shift+;",
        KeyAction::ToggleFormulas => "Ctrl+~",
        KeyAction::SelectCol => "Ctrl+Space",
        KeyAction::SelectRow => "Shift+Space",
        KeyAction::CommandPalette => "Ctrl+K",
    };
    if platform == Platform::MacOs {
        base.replace("Ctrl+", "Cmd+")
    } else {
        base.to_owned()
    }
}

fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let pos = tag.find(&needle)?;
    let rest = &tag[pos + needle.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}
