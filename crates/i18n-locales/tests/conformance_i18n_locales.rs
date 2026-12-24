#![forbid(unsafe_code)]

use i18n_locales::{
    canonicalize_formula, format_number_locale, is_rtl, localize_formula, ui_key_parity_gaps,
    ui_lookup, supported_locales,
};

#[test]
fn bidirectional_formula_translation_and_quote_safety() {
    let cases = [
        ("=SUM(A1:A5,1.5)", "ru", "=СУММ(A1:A5;1,5)"),
        (
            "=IF(A1>1.2,\"SUM(1,2)\",AVERAGE(B1,B2))",
            "ru",
            "=ЕСЛИ(A1>1,2;\"SUM(1,2)\";СРЗНАЧ(B1;B2))",
        ),
        ("=VLOOKUP(A1,B1:C5,2,FALSE)", "ru", "=ВПР(A1;B1:C5;2;FALSE)"),
        ("=XLOOKUP(A1,B1:B5,C1:C5)", "ru", "=ПРОСМОТРX(A1;B1:B5;C1:C5)"),
        ("=COUNT(A1:A10)", "ru", "=СЧЁТ(A1:A10)"),
        ("=SUM({1,2;3,4})", "ru", "=СУММ({1\\2;3\\4})"),
        ("=SUM('SUM,1'!A1,2.5)", "ru", "=СУММ('SUM,1'!A1;2,5)"),
        ("=REGEXTEST(A1,\"a\")", "ru", "=РЕГТЕСТ(A1;\"a\")"),
        ("=SUM(A1:A5,2.5)", "de", "=SUMME(A1:A5;2,5)"),
        ("=IF(A1=1,2,3)", "de", "=WENN(A1=1;2;3)"),
        ("=SUM(1.5,2.5)", "fr", "=SOMME(1,5;2,5)"),
        ("=SUM(1.5,2.5)", "es", "=SUMA(1,5;2,5)"),
        ("=SUM(1.5,2.5)", "uk", "=SUM(1,5;2,5)"),
        ("=SUM(1.5,2.5)", "en", "=SUM(1.5,2.5)"),
    ];
    for (canonical, loc, localized) in cases {
        assert_eq!(localize_formula(canonical, loc), localized, "localize {loc}: {canonical}");
        assert_eq!(canonicalize_formula(localized, loc), canonical, "canonicalize {loc}: {localized}");
    }
}

#[test]
fn rtl_ui_parity_and_number_formatting() {
    assert!(!is_rtl("en"));
    assert!(!is_rtl("ru"));
    assert!(is_rtl("ar"));

    for loc in supported_locales() {
        let gaps = ui_key_parity_gaps(loc);
        assert!(gaps.is_empty(), "locale {loc} missing UI keys: {gaps:?}");
    }

    assert_eq!(ui_lookup("en", "tab_home"), Some("Home"));
    assert_eq!(ui_lookup("ru", "tab_home"), Some("Главная"));
    assert_eq!(ui_lookup("uk", "tab_home"), Some("Головна"));
    assert_eq!(ui_lookup("de", "tab_home"), Some("Start"));
    assert_eq!(ui_lookup("ar", "tab_home"), Some("الرئيسية"));

    assert_eq!(format_number_locale(1_234_567.89, 2, "en"), "1,234,567.89");
    assert_eq!(format_number_locale(1_234_567.89, 2, "ru"), "1 234 567,89");
    assert_eq!(format_number_locale(1_234_567.89, 2, "de"), "1.234.567,89");
    assert_eq!(format_number_locale(-0.0, 2, "en"), "0.00");
}
