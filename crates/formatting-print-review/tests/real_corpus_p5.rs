#![forbid(unsafe_code)]

use engine_core::CellValue;
use formatting_print_review::{format_value, format_value_with_date_system};

#[test]
fn date1904_and_case_insensitive_tokens_match_038() {
    let d1 = CellValue::number(17816.607951388887); // 1952-10-11 14:35:27 (1904 system)
    let cases = [
        ("d-m-y", "11-10-52"),
        ("dd-mm-yy", "11-10-52"),
        ("ddd-mmm-yyy", "Sat-Oct-1952"),
        ("dddd-mmmm-yyyy", "Saturday-October-1952"),
        ("D-M-Y", "11-10-52"),
        ("DD-MM-YY", "11-10-52"),
        ("DDD-MMM-YYY", "Sat-Oct-1952"),
        ("DDDD-MMMM-YYYY", "Saturday-October-1952"),
        ("h:m:s", "14:35:27"),
        ("hh:mm:ss a/p", "02:35:27 p"),
        ("h:m:s.000 A/P", "2:35:27.000 P"),
        ("hh:mm:ss.000 am/pm", "02:35:27.000 PM"),
        ("d-m-y h:m:s", "11-10-52 14:35:27"),
        ("H:M:S", "14:35:27"),
        ("HH:MM:SS A/P", "02:35:27 P"),
        ("H:M:S.00 a/p", "2:35:27.00 p"),
        ("HH:MM:SS.000 AM/PM", "02:35:27.000 PM"),
        ("dddd-mmmm-yyyy H:M:S am/pm", "Saturday-October-1952 2:35:27 PM"),
        ("h:m", "14:35"),
        (r"d \d\a\y\s h", "11 days 14"),
        (r#"d "days" h"#, "11 days 14"),
        (r"d \d\a\y\s h a/p", "11 days 2 p"),
        (r#"d "days" h am/pm"#, "11 days 2 PM"),
    ];
    for (fmt, expected) in cases {
        let got = format_value_with_date_system(&d1, fmt, true).text;
        assert_eq!(got, expected, "fmt={fmt:?}");
    }

    let d2 = CellValue::number(36_191.170_208_437_5); // 2003-02-01 04:05:06.009 (1904 system)
    assert_eq!(format_value_with_date_system(&d2, "d-m-y", true).text, "1-2-03");
    assert_eq!(format_value_with_date_system(&d2, "h:m:s.00", true).text, "4:5:6.01");
    assert_eq!(
        format_value_with_date_system(&d2, "hh:mm:ss.000 am/pm", true).text,
        "04:05:06.009 AM"
    );

    // 44196 in 1904 system == 2025-01-01
    assert_eq!(
        format_value_with_date_system(&CellValue::number(44196.0), "dd-mm-yyyy", true).text,
        "01-01-2025"
    );
    // 1900 system differs by 4 years + 1 day
    assert_eq!(
        format_value(&CellValue::number(44196.0), "dd-mm-yyyy").text,
        "31-12-2020"
    );
}

#[test]
fn numeric_optional_hash_leading_comma_and_trailing_decimal_match_044() {
    let cases = [
        (12.3, "###.##", "12.3"),
        (12.3, "#.##", "12.3"),
        (12.3, "$###.##", "$12.3"),
        (12.34, "$#.#", "$12.3"),
        (12.3, "$###.00", "$12.30"),
        (-12.3, "$###.##", "-$12.3"),
        (1234567.0, ",#", ",1234567"),
        (1234567.0, ",0", ",1234567"),
        (-1234567.0, ",#", "-,1234567"),
        (1234567.0, "#,##.#", "1,234,567."),
        (1234567.0, "#,.#,", "1.2"),
        (-1234567.0, "#,.#,", "-1.2"),
        (1234567.0, "?,???????", " 1,234,567"),
        (1.1, "|?.??|", "|1.1 |"),
        (-1.1, "|?.??|", "-|1.1 |"),
    ];
    for (val, fmt, expected) in cases {
        let got = format_value(&CellValue::number(val), fmt).text;
        assert_eq!(got, expected, "val={val} fmt={fmt:?}");
    }
}
