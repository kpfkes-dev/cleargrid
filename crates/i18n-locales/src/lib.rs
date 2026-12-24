#![forbid(unsafe_code)]

//! ClearGrid `i18n-locales`: bidirectional formula localization, CLDR separators, RTL, UI packs.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Ltr,
    Rtl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Separators {
    pub decimal: char,
    pub thousands: char,
    pub argument: char,
    pub array_column: char,
    pub array_row: char,
}

#[derive(Debug, Clone, Copy)]
pub struct LocaleSpec {
    pub code: &'static str,
    pub direction: Direction,
    pub separators: Separators,
    pub ui: &'static [(&'static str, &'static str)],
    pub functions: &'static [(&'static str, &'static str)],
}

const SUPPORTED_CODES: &[&str] = &["en", "ru", "uk", "de", "fr", "es", "ar", "ja", "zh"];

const EN_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "Home"),
    ("tab_insert", "Insert"),
    ("tab_formulas", "Formulas"),
    ("tab_data", "Data"),
    ("tab_review", "Review"),
    ("tab_view", "View"),
    ("command_palette", "Command Palette"),
    ("ready", "Ready"),
];

const RU_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "Главная"),
    ("tab_insert", "Вставка"),
    ("tab_formulas", "Формулы"),
    ("tab_data", "Данные"),
    ("tab_review", "Рецензирование"),
    ("tab_view", "Вид"),
    ("command_palette", "Палитра команд"),
    ("ready", "Готово"),
];

const UK_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "Головна"),
    ("tab_insert", "Вставка"),
    ("tab_formulas", "Формули"),
    ("tab_data", "Дані"),
    ("tab_review", "Рецензування"),
    ("tab_view", "Вигляд"),
    ("command_palette", "Палітра команд"),
    ("ready", "Готово"),
];

const DE_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "Start"),
    ("tab_insert", "Einfügen"),
    ("tab_formulas", "Formeln"),
    ("tab_data", "Daten"),
    ("tab_review", "Prüfen"),
    ("tab_view", "Ansicht"),
    ("command_palette", "Befehlspalette"),
    ("ready", "Bereit"),
];

const FR_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "Accueil"),
    ("tab_insert", "Insertion"),
    ("tab_formulas", "Formules"),
    ("tab_data", "Données"),
    ("tab_review", "Révision"),
    ("tab_view", "Affichage"),
    ("command_palette", "Palette de commandes"),
    ("ready", "Prêt"),
];

const ES_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "Inicio"),
    ("tab_insert", "Insertar"),
    ("tab_formulas", "Fórmulas"),
    ("tab_data", "Datos"),
    ("tab_review", "Revisar"),
    ("tab_view", "Vista"),
    ("command_palette", "Paleta de comandos"),
    ("ready", "Listo"),
];

const AR_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "الرئيسية"),
    ("tab_insert", "إدراج"),
    ("tab_formulas", "الصيغ"),
    ("tab_data", "البيانات"),
    ("tab_review", "مراجعة"),
    ("tab_view", "عرض"),
    ("command_palette", "لوحة الأوامر"),
    ("ready", "جاهز"),
];

const JA_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "ホーム"),
    ("tab_insert", "挿入"),
    ("tab_formulas", "数式"),
    ("tab_data", "データ"),
    ("tab_review", "校閲"),
    ("tab_view", "表示"),
    ("command_palette", "コマンドパレット"),
    ("ready", "準備完了"),
];

const ZH_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "开始"),
    ("tab_insert", "插入"),
    ("tab_formulas", "公式"),
    ("tab_data", "数据"),
    ("tab_review", "审阅"),
    ("tab_view", "视图"),
    ("command_palette", "命令面板"),
    ("ready", "就绪"),
];

const RU_FNS: &[(&str, &str)] = &[
    ("SUM", "СУММ"),
    ("AVERAGE", "СРЗНАЧ"),
    ("COUNT", "СЧЁТ"),
    ("COUNTA", "СЧЁТЗ"),
    ("IF", "ЕСЛИ"),
    ("IFERROR", "ЕСЛИОШИБКА"),
    ("AND", "И"),
    ("OR", "ИЛИ"),
    ("NOT", "НЕ"),
    ("VLOOKUP", "ВПР"),
    ("HLOOKUP", "ГПР"),
    ("XLOOKUP", "ПРОСМОТРX"),
    ("INDEX", "ИНДЕКС"),
    ("MATCH", "ПОИСКПОЗ"),
    ("SUMIF", "СУММЕСЛИ"),
    ("COUNTIF", "СЧЁТЕСЛИ"),
    ("REGEXTEST", "РЕГТЕСТ"),
    ("REGEXEXTRACT", "РЕГИЗВЛЕЧЬ"),
    ("REGEXREPLACE", "РЕГЗАМЕНИТЬ"),
];

const DE_FNS: &[(&str, &str)] = &[
    ("SUM", "SUMME"),
    ("AVERAGE", "MITTELWERT"),
    ("COUNT", "ANZAHL"),
    ("IF", "WENN"),
    ("IFERROR", "WENNFEHLER"),
    ("AND", "UND"),
    ("OR", "ODER"),
    ("NOT", "NICHT"),
    ("VLOOKUP", "SVERWEIS"),
    ("HLOOKUP", "WVERWEIS"),
    ("XLOOKUP", "XVERWEIS"),
    ("INDEX", "INDEX"),
    ("MATCH", "VERGLEICH"),
];

const FR_FNS: &[(&str, &str)] = &[
    ("SUM", "SOMME"),
    ("AVERAGE", "MOYENNE"),
    ("COUNT", "NB"),
    ("IF", "SI"),
    ("IFERROR", "SIERREUR"),
    ("AND", "ET"),
    ("OR", "OU"),
    ("NOT", "NON"),
    ("VLOOKUP", "RECHERCHEV"),
    ("HLOOKUP", "RECHERCHEH"),
    ("XLOOKUP", "RECHERCHEX"),
];

const ES_FNS: &[(&str, &str)] = &[
    ("SUM", "SUMA"),
    ("AVERAGE", "PROMEDIO"),
    ("COUNT", "CONTAR"),
    ("IF", "SI"),
    ("IFERROR", "SI.ERROR"),
    ("AND", "Y"),
    ("OR", "O"),
    ("NOT", "NO"),
    ("VLOOKUP", "BUSCARV"),
    ("HLOOKUP", "BUSCARH"),
    ("XLOOKUP", "BUSCARX"),
];

const DOT_COMMA_SEP: Separators = Separators {
    decimal: '.',
    thousands: ',',
    argument: ',',
    array_column: ',',
    array_row: ';',
};

const COMMA_SPACE_SEP: Separators = Separators {
    decimal: ',',
    thousands: ' ',
    argument: ';',
    array_column: '\\',
    array_row: ';',
};

const COMMA_DOT_SEP: Separators = Separators {
    decimal: ',',
    thousands: '.',
    argument: ';',
    array_column: '\\',
    array_row: ';',
};

pub fn supported_locales() -> &'static [&'static str] {
    SUPPORTED_CODES
}

pub fn locale_spec(code: &str) -> LocaleSpec {
    match code.to_ascii_lowercase().as_str() {
        "ru" => LocaleSpec {
            code: "ru",
            direction: Direction::Ltr,
            separators: COMMA_SPACE_SEP,
            ui: RU_UI,
            functions: RU_FNS,
        },
        "uk" => LocaleSpec {
            code: "uk",
            direction: Direction::Ltr,
            separators: COMMA_SPACE_SEP,
            ui: UK_UI,
            functions: &[],
        },
        "de" => LocaleSpec {
            code: "de",
            direction: Direction::Ltr,
            separators: COMMA_DOT_SEP,
            ui: DE_UI,
            functions: DE_FNS,
        },
        "fr" => LocaleSpec {
            code: "fr",
            direction: Direction::Ltr,
            separators: COMMA_SPACE_SEP,
            ui: FR_UI,
            functions: FR_FNS,
        },
        "es" => LocaleSpec {
            code: "es",
            direction: Direction::Ltr,
            separators: COMMA_DOT_SEP,
            ui: ES_UI,
            functions: ES_FNS,
        },
        "ar" => LocaleSpec {
            code: "ar",
            direction: Direction::Rtl,
            separators: DOT_COMMA_SEP,
            ui: AR_UI,
            functions: &[],
        },
        "ja" => LocaleSpec {
            code: "ja",
            direction: Direction::Ltr,
            separators: DOT_COMMA_SEP,
            ui: JA_UI,
            functions: &[],
        },
        "zh" => LocaleSpec {
            code: "zh",
            direction: Direction::Ltr,
            separators: DOT_COMMA_SEP,
            ui: ZH_UI,
            functions: &[],
        },
        _ => LocaleSpec {
            code: "en",
            direction: Direction::Ltr,
            separators: DOT_COMMA_SEP,
            ui: EN_UI,
            functions: &[],
        },
    }
}

pub fn is_rtl(code: &str) -> bool {
    locale_spec(code).direction == Direction::Rtl
}

pub fn ui_lookup(code: &str, key: &str) -> Option<&'static str> {
    let spec = locale_spec(code);
    spec.ui.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

pub fn ui_key_parity_gaps(code: &str) -> Vec<&'static str> {
    let spec = locale_spec(code);
    EN_UI
        .iter()
        .filter(|(ek, _)| !spec.ui.iter().any(|(k, _)| k == ek))
        .map(|(ek, _)| *ek)
        .collect()
}

pub fn localize_formula(canonical: &str, locale: &str) -> String {
    let spec = locale_spec(locale);
    if spec.code == "en" {
        return canonical.to_owned();
    }
    transform_formula(canonical, spec, true)
}

pub fn canonicalize_formula(localized: &str, locale: &str) -> String {
    let spec = locale_spec(locale);
    if spec.code == "en" {
        return localized.to_owned();
    }
    transform_formula(localized, spec, false)
}

fn transform_formula(input: &str, spec: LocaleSpec, to_local: bool) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len() + 8);
    let mut i = 0;
    let mut brace_depth = 0usize;

    let src_dec = if to_local { '.' } else { spec.separators.decimal };
    let dst_dec = if to_local { spec.separators.decimal } else { '.' };
    let src_arg = if to_local { ',' } else { spec.separators.argument };
    let dst_arg = if to_local { spec.separators.argument } else { ',' };
    let src_arr = if to_local { ',' } else { spec.separators.array_column };
    let dst_arr = if to_local { spec.separators.array_column } else { ',' };

    while i < chars.len() {
        let c = chars[i];

        // Double-quoted string literal (preserve verbatim including `""` escapes).
        if c == '"' {
            out.push(c);
            i += 1;
            while i < chars.len() {
                let sc = chars[i];
                out.push(sc);
                i += 1;
                if sc == '"' {
                    if i < chars.len() && chars[i] == '"' {
                        out.push('"');
                        i += 1;
                    } else {
                        break;
                    }
                }
            }
            continue;
        }

        // Single-quoted sheet name (preserve verbatim including `''` escapes).
        if c == '\'' {
            out.push(c);
            i += 1;
            while i < chars.len() {
                let sc = chars[i];
                out.push(sc);
                i += 1;
                if sc == '\'' {
                    if i < chars.len() && chars[i] == '\'' {
                        out.push('\'');
                        i += 1;
                    } else {
                        break;
                    }
                }
            }
            continue;
        }

        if c == '{' {
            brace_depth += 1;
            out.push(c);
            i += 1;
            continue;
        }
        if c == '}' {
            brace_depth = brace_depth.saturating_sub(1);
            out.push(c);
            i += 1;
            continue;
        }

        // Number token: swap decimal separator inside numeric literals.
        if c.is_ascii_digit() {
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == src_dec) {
                if chars[i] == src_dec {
                    // Only treat as decimal separator when followed by a digit (avoids swallowing arg separator).
                    if i + 1 < chars.len() && chars[i + 1].is_ascii_digit() {
                        out.push(dst_dec);
                    } else {
                        break;
                    }
                } else {
                    out.push(chars[i]);
                }
                i += 1;
            }
            continue;
        }

        // Identifiers (including Unicode Cyrillic/Latin function names).
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '.') {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            let is_fn_call = i < chars.len() && chars[i] == '(';
            if is_fn_call {
                let mapped = if to_local {
                    spec.functions
                        .iter()
                        .find(|(en, _)| en.eq_ignore_ascii_case(&ident))
                        .map(|(_, loc)| (*loc).to_owned())
                        .unwrap_or(ident)
                } else {
                    let up = ident.to_uppercase();
                    spec.functions
                        .iter()
                        .find(|(_, loc)| loc.to_uppercase() == up)
                        .map(|(en, _)| (*en).to_owned())
                        .unwrap_or(ident)
                };
                out.push_str(&mapped);
            } else {
                out.push_str(&ident);
            }
            continue;
        }

        if brace_depth > 0 && c == src_arr {
            out.push(dst_arr);
            i += 1;
            continue;
        }
        if brace_depth == 0 && c == src_arg {
            out.push(dst_arg);
            i += 1;
            continue;
        }

        out.push(c);
        i += 1;
    }

    out
}

/// Formats a number with locale-specific decimal point and thousands grouping separator.
pub fn format_number_locale(raw: f64, decimals: usize, locale: &str) -> String {
    let spec = locale_spec(locale);
    let n = if raw == 0.0 { 0.0 } else { raw };
    let negative = n.is_sign_negative();
    let formatted = format!("{:.decimals$}", n.abs());
    let (int_part, frac_part) = match formatted.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (formatted.as_str(), None),
    };

    let mut grouped = String::with_capacity(int_part.len() + int_part.len() / 3);
    for (idx, ch) in int_part.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            grouped.push(spec.separators.thousands);
        }
        grouped.push(ch);
    }
    let grouped_int: String = grouped.chars().rev().collect();

    let mut out = String::new();
    if negative {
        out.push('-');
    }
    out.push_str(&grouped_int);
    if let Some(frac) = frac_part {
        if !frac.is_empty() {
            out.push(spec.separators.decimal);
            out.push_str(frac);
        }
    }
    out
}
