#![forbid(unsafe_code)]

use engine_core::DateSystem;
use settings_engine::{
    shortcut_for, AppSettings, CalcMode, KeyAction, Platform, RefStyle, ThemeMode,
    WorkbookSettings,
};

#[test]
fn workbook_settings_xml_round_trip() {
    let wb = WorkbookSettings {
        calc_mode: CalcMode::Manual,
        iterative: true,
        max_iter: 250,
        max_change: 0.0005,
        ref_style: RefStyle::R1C1,
        date_system: DateSystem::Date1904,
        precision_as_displayed: true,
    };
    let xml = wb.to_ooxml_fragment();
    let parsed = WorkbookSettings::from_ooxml_fragment(&xml);
    assert_eq!(parsed, wb);
    assert_eq!(CalcMode::from_xml("autoNoTable"), CalcMode::AutomaticExceptTables);
    assert_eq!(CalcMode::from_xml("bogus"), CalcMode::Automatic);
}

#[test]
fn app_settings_clamping_and_persistence() {
    let mut app = AppSettings {
        locale: "ru".into(),
        theme: ThemeMode::Dark,
        default_font: "Caladea".into(),
        default_font_size: 200,
        default_sheet_count: 0,
        autosave_enabled: false,
        autosave_interval_secs: 5,
    };
    app.normalize();
    assert_eq!(app.default_font_size, 72);
    assert_eq!(app.default_sheet_count, 1);
    assert_eq!(app.autosave_interval_secs, 10);

    let serialized = app.to_kv();
    let loaded = AppSettings::from_kv(&serialized);
    assert_eq!(loaded, app);
}

#[test]
fn os_native_shortcut_mapping() {
    assert_eq!(shortcut_for(KeyAction::EditCell, Platform::Windows), "F2");
    assert_eq!(shortcut_for(KeyAction::FillDown, Platform::Windows), "Ctrl+D");
    assert_eq!(shortcut_for(KeyAction::FillDown, Platform::Linux), "Ctrl+D");
    assert_eq!(shortcut_for(KeyAction::FillDown, Platform::MacOs), "Cmd+D");
    assert_eq!(shortcut_for(KeyAction::ToggleFilter, Platform::MacOs), "Cmd+Shift+L");
    assert_eq!(shortcut_for(KeyAction::CommandPalette, Platform::MacOs), "Cmd+K");
    assert_eq!(shortcut_for(KeyAction::SelectRow, Platform::MacOs), "Shift+Space");
}
