use super::*;
use xlsx_io::{xml_escape, xml_unescape};

impl StudioState {
    pub(super) fn validate_cell_value(
        &self,
        sheet: &str,
        r: u32,
        c: u32,
        val: &str,
    ) -> Result<(), (DataValidationDto, String)> {
        let Some(ex) = self.extras.get(sheet) else {
            return Ok(());
        };
        if val.is_empty() || val.starts_with('=') {
            return Ok(());
        }
        let matching = ex.data_validations.iter().find(|dv| {
            parse_range(&dv.range)
                .map(|(r0, c0, r1, c1)| r >= r0 && r <= r1 && c >= c0 && c <= c1)
                .unwrap_or(false)
        });
        let Some(rule) = matching else {
            return Ok(());
        };
        let default_err = |msg: String| Err((rule.clone(), if rule.error_message.is_empty() { msg } else { rule.error_message.clone() }));
        match rule.kind.as_str() {
            "list" => {
                let items = self.resolve_dv_list_items(sheet, &rule.formula1);
                if items.is_empty() || items.iter().any(|it| it == val) {
                    Ok(())
                } else {
                    default_err(format!("Value must be one of: {}", items.join(", ")))
                }
            }
            "whole" => {
                let trimmed = val.trim();
                let Ok(n) = trimmed.parse::<i64>() else {
                    return default_err("Value must be a whole number.".to_owned());
                };
                if check_dv_operator(n as f64, &rule.operator, &rule.formula1, &rule.formula2) {
                    Ok(())
                } else {
                    default_err(format!("Whole number must be {} {}{}.", rule.operator.replace('_', " "), rule.formula1, if matches!(rule.operator.as_str(), "between" | "not_between") { format!(" and {}", rule.formula2) } else { String::new() }))
                }
            }
            "decimal" => {
                let Some(n) = parse_numeric_text(val) else {
                    return default_err("Value must be a decimal number.".to_owned());
                };
                if check_dv_operator(n, &rule.operator, &rule.formula1, &rule.formula2) {
                    Ok(())
                } else {
                    default_err(format!("Number must be {} {}{}.", rule.operator.replace('_', " "), rule.formula1, if matches!(rule.operator.as_str(), "between" | "not_between") { format!(" and {}", rule.formula2) } else { String::new() }))
                }
            }
            "date" => {
                let Some(d) = parse_date_like_to_ord(val) else {
                    return default_err("Value must be a valid date (YYYY-MM-DD).".to_owned());
                };
                let f1 = parse_date_like_to_ord(&rule.formula1).map(|x| x as f64);
                let f2 = parse_date_like_to_ord(&rule.formula2).map(|x| x as f64);
                if check_dv_operator_nums(d as f64, &rule.operator, f1, f2) {
                    Ok(())
                } else {
                    default_err(format!("Date must be {} {}{}.", rule.operator.replace('_', " "), rule.formula1, if matches!(rule.operator.as_str(), "between" | "not_between") { format!(" and {}", rule.formula2) } else { String::new() }))
                }
            }
            "text_length" => {
                let len = val.chars().count() as f64;
                if check_dv_operator(len, &rule.operator, &rule.formula1, &rule.formula2) {
                    Ok(())
                } else {
                    default_err(format!("Text length must be {} {}{}.", rule.operator.replace('_', " "), rule.formula1, if matches!(rule.operator.as_str(), "between" | "not_between") { format!(" and {}", rule.formula2) } else { String::new() }))
                }
            }
            _ => Ok(()),
        }
    }

    fn resolve_dv_list_items(&self, sheet: &str, formula1: &str) -> Vec<String> {
        let trimmed = formula1.trim().trim_matches('"');
        if trimmed.is_empty() {
            return Vec::new();
        }
        if let Some((r0, c0, r1, c1)) = parse_range(trimmed) {
            if let Some(ex) = self.extras.get(sheet) {
                let mut out = Vec::new();
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        let (disp, _, _, _) = self.format_display(sheet, (r, c));
                        if !disp.is_empty() {
                            out.push(disp);
                        } else if let Some(raw) = ex.raw_cells.get(&(r, c)) {
                            if !raw.is_empty() {
                                out.push(raw.clone());
                            }
                        }
                    }
                }
                if !out.is_empty() {
                    return out;
                }
            }
        }
        trimmed
            .split(',')
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect()
    }
}

pub(super) fn extract_xml_attr(raw: &str, attr: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut search = 0usize;
    while let Some(off) = raw[search..].find(attr) {
        let abs = search + off;
        let before_ok = abs == 0
            || matches!(
                bytes[abs - 1],
                b' ' | b'\t' | b'\n' | b'\r' | b'<' | b'/'
            );
        let after = abs + attr.len();
        if before_ok {
            if let Some(rest) = raw[after..].strip_prefix('=') {
                let rest = rest.trim_start();
                let mut chars = rest.chars();
                if let Some(quote) = chars.next() {
                    if quote == '"' || quote == '\'' {
                        let val = &rest[1..];
                        if let Some(end) = val.find(quote) {
                            return Some(val[..end].to_owned());
                        }
                    }
                }
            }
        }
        search = abs + attr.len();
    }
    None
}

pub(super) fn parse_numeric_text(s: &str) -> Option<f64> {
    let clean = s
        .trim()
        .trim_start_matches('$')
        .trim_end_matches('%')
        .replace(',', "")
        .replace(' ', "");
    if clean.is_empty() {
        return None;
    }
    let n = clean.parse::<f64>().ok()?;
    if n.is_finite() { Some(n) } else { None }
}

pub(super) fn format_plain_number(n: f64) -> String {
    if !n.is_finite() {
        return "#NUM!".to_owned();
    }
    let v = if n == 0.0 { 0.0 } else { n };
    if (v - v.round()).abs() < 1e-12 && v.abs() < 1e15 {
        format!("{:.0}", v.round())
    } else {
        let s = format!("{:.12}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

pub(super) fn matches_filter_condition(
    cond: &FilterConditionDto,
    val_opt: Option<&CellValue>,
    display: &str,
    avg: f64,
    top10_cutoff: f64,
) -> bool {
    let op = cond.op.as_str();
    let d_low = display.to_lowercase();
    let v_low = cond.value.to_lowercase();
    let num = match val_opt {
        Some(CellValue::Number(n)) if n.is_finite() => Some(*n),
        _ => parse_numeric_text(display),
    };
    match op {
        "eq" => {
            if let (Some(a), Some(b)) = (num, parse_numeric_text(&cond.value)) {
                (a - b).abs() < 1e-9
            } else {
                d_low == v_low
            }
        }
        "neq" => {
            if let (Some(a), Some(b)) = (num, parse_numeric_text(&cond.value)) {
                (a - b).abs() >= 1e-9
            } else {
                d_low != v_low
            }
        }
        "begins" => d_low.starts_with(&v_low),
        "ends" => d_low.ends_with(&v_low),
        "contains" => d_low.contains(&v_low),
        "not_contains" => !d_low.contains(&v_low),
        "gt" => match (num, parse_numeric_text(&cond.value)) {
            (Some(a), Some(b)) => a > b,
            _ => false,
        },
        "gte" => match (num, parse_numeric_text(&cond.value)) {
            (Some(a), Some(b)) => a >= b,
            _ => false,
        },
        "lt" => match (num, parse_numeric_text(&cond.value)) {
            (Some(a), Some(b)) => a < b,
            _ => false,
        },
        "lte" => match (num, parse_numeric_text(&cond.value)) {
            (Some(a), Some(b)) => a <= b,
            _ => false,
        },
        "between" => match (num, parse_numeric_text(&cond.value), parse_numeric_text(&cond.value2)) {
            (Some(x), Some(a), Some(b)) => {
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                x >= lo && x <= hi
            }
            _ => false,
        },
        "top10" => num.map(|x| x >= top10_cutoff - 1e-12).unwrap_or(false),
        "above_avg" => num.map(|x| x > avg).unwrap_or(false),
        "below_avg" => num.map(|x| x < avg).unwrap_or(false),
        _ => true,
    }
}

pub(super) fn check_dv_operator(x: f64, operator: &str, f1: &str, f2: &str) -> bool {
    check_dv_operator_nums(x, operator, parse_numeric_text(f1), parse_numeric_text(f2))
}

pub(super) fn check_dv_operator_nums(x: f64, operator: &str, f1: Option<f64>, f2: Option<f64>) -> bool {
    match operator {
        "between" => match (f1, f2) {
            (Some(a), Some(b)) => {
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                x >= lo && x <= hi
            }
            (Some(a), None) => x >= a,
            _ => true,
        },
        "not_between" => match (f1, f2) {
            (Some(a), Some(b)) => {
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                x < lo || x > hi
            }
            _ => true,
        },
        "equal" => f1.map(|a| (x - a).abs() < 1e-9).unwrap_or(true),
        "not_equal" => f1.map(|a| (x - a).abs() >= 1e-9).unwrap_or(true),
        "greater_than" => f1.map(|a| x > a).unwrap_or(true),
        "less_than" => f1.map(|a| x < a).unwrap_or(true),
        "greater_or_equal" => f1.map(|a| x >= a).unwrap_or(true),
        "less_or_equal" => f1.map(|a| x <= a).unwrap_or(true),
        _ => true,
    }
}

pub(super) fn parse_date_like_to_ord(s: &str) -> Option<i64> {
    let t = s.trim();
    if let Ok(n) = t.parse::<i64>() {
        return Some(n);
    }
    let parts: Vec<&str> = t.split(['-', '/', '.']).collect();
    if parts.len() == 3 {
        let (y, m, d) = if parts[0].len() == 4 {
            (parts[0].parse::<i64>().ok()?, parts[1].parse::<u32>().ok()?, parts[2].parse::<u32>().ok()?)
        } else {
            (parts[2].parse::<i64>().ok()?, parts[0].parse::<u32>().ok()?, parts[1].parse::<u32>().ok()?)
        };
        if (1..=12).contains(&m) && (1..=31).contains(&d) {
            return Some(y * 10000 + (m as i64) * 100 + (d as i64));
        }
    }
    None
}

pub(super) fn clear_dv_for_bounds(rules: &mut Vec<DataValidationDto>, r0: u32, c0: u32, r1: u32, c1: u32) {
    let mut updated = Vec::new();
    for rule in rules.drain(..) {
        let Some((a, b, c, d)) = parse_range(&rule.range) else {
            continue;
        };
        let overlaps = a <= r1 && c >= r0 && b <= c1 && d >= c0;
        if !overlaps {
            updated.push(rule);
            continue;
        }
        // If fully contained, drop completely.
        if a >= r0 && c <= r1 && b >= c0 && d <= c1 {
            continue;
        }
        // Otherwise split remaining sub-rectangles cleanly (top/bottom/left/right strips).
        if a < r0 {
            let mut r = rule.clone();
            r.range = range_a1(a, b, r0 - 1, d);
            updated.push(r);
        }
        if c > r1 {
            let mut r = rule.clone();
            r.range = range_a1(r1 + 1, b, c, d);
            updated.push(r);
        }
        let mid_r0 = a.max(r0);
        let mid_r1 = c.min(r1);
        if b < c0 {
            let mut r = rule.clone();
            r.range = range_a1(mid_r0, b, mid_r1, c0 - 1);
            updated.push(r);
        }
        if d > c1 {
            let mut r = rule.clone();
            r.range = range_a1(mid_r0, c1 + 1, mid_r1, d);
            updated.push(r);
        }
    }
    *rules = updated;
}

fn is_list_formula_or_ref(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() || t.starts_with('"') {
        return true;
    }
    if t.starts_with('=')
        || t.contains(':')
        || t.contains('!')
        || t.contains('(')
        || t.contains('$')
        || t.contains('+')
    {
        return true;
    }
    !t.contains(',') && !t.chars().any(char::is_whitespace)
}

fn find_tag_end(s: &str, start: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = start;
    let mut quote = 0u8;
    while i < bytes.len() {
        let b = bytes[i];
        if quote != 0 {
            if b == quote {
                quote = 0;
            }
        } else if b == b'"' || b == b'\'' {
            quote = b;
        } else if b == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn local_tag_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn find_open_tag_by_local_name(xml: &str, from: usize, local: &str) -> Option<(usize, usize, String, bool)> {
    let bytes = xml.as_bytes();
    let mut i = from;
    while let Some(off) = xml[i..].find('<') {
        let start = i + off;
        let next = bytes.get(start + 1).copied()?;
        if next == b'/' || next == b'?' || next == b'!' {
            i = start + 1;
            continue;
        }
        let name_start = start + 1;
        let mut name_end = name_start;
        while name_end < bytes.len()
            && !bytes[name_end].is_ascii_whitespace()
            && bytes[name_end] != b'>'
            && bytes[name_end] != b'/'
        {
            name_end += 1;
        }
        let full_name = &xml[name_start..name_end];
        if local_tag_name(full_name) == local {
            let tag_end = find_tag_end(xml, start)?;
            let self_closing = xml[name_end..tag_end].trim_end().ends_with('/');
            return Some((start, tag_end, full_name.to_owned(), self_closing));
        }
        i = name_end.max(start + 1);
    }
    None
}

pub(super) fn serialize_data_validations_xml(rules: &[DataValidationDto]) -> Option<String> {
    if rules.is_empty() {
        return None;
    }
    let mut xml = format!("<dataValidations count=\"{}\">", rules.len());
    for r in rules {
        let typ = match r.kind.as_str() {
            "whole" => "whole",
            "decimal" => "decimal",
            "date" => "date",
            "text_length" => "textLength",
            _ => "list",
        };
        let op = match r.operator.as_str() {
            "not_between" => "notBetween",
            "equal" => "equal",
            "not_equal" => "notEqual",
            "greater_than" => "greaterThan",
            "less_than" => "lessThan",
            "greater_or_equal" => "greaterThanOrEqual",
            "less_or_equal" => "lessThanOrEqual",
            _ => "between",
        };
        let blank = if r.allow_blank { "1" } else { "0" };
        let show_dd = if r.show_dropdown { "0" } else { "1" }; // OOXML inverted: showDropDown="1" hides it
        xml.push_str(&format!(
            "<dataValidation type=\"{typ}\" operator=\"{op}\" allowBlank=\"{blank}\" showDropDown=\"{show_dd}\" showErrorMessage=\"1\" errorTitle=\"{}\" error=\"{}\" sqref=\"{}\">",
            xml_escape(&r.error_title),
            xml_escape(&r.error_message),
            xml_escape(&r.range),
        ));
        let f1 = if typ == "list" && !is_list_formula_or_ref(&r.formula1) {
            format!("\"{}\"", r.formula1)
        } else {
            r.formula1.clone()
        };
        if !f1.is_empty() {
            xml.push_str(&format!("<formula1>{}</formula1>", xml_escape(&f1)));
        }
        if !r.formula2.is_empty() {
            xml.push_str(&format!("<formula2>{}</formula2>", xml_escape(&r.formula2)));
        }
        xml.push_str("</dataValidation>");
    }
    xml.push_str("</dataValidations>");
    Some(xml)
}

pub(super) fn extract_tag_text(raw: &str, tag: &str) -> Option<String> {
    let (_, tag_end, full_name, self_closing) = find_open_tag_by_local_name(raw, 0, tag)?;
    if self_closing {
        return None;
    }
    let body_start = tag_end + 1;
    let close = format!("</{full_name}>");
    let body_end = raw[body_start..].find(&close)? + body_start;
    Some(xml_unescape(&raw[body_start..body_end]))
}

pub(super) fn parse_data_validations_xml(xml: &str) -> Vec<DataValidationDto> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while let Some((start, tag_end, full_name, self_closing)) =
        find_open_tag_by_local_name(xml, pos, "dataValidation")
    {
        let open_tag = &xml[start..=tag_end];
        let end = if self_closing {
            tag_end + 1
        } else {
            let close = format!("</{full_name}>");
            match xml[tag_end + 1..].find(&close) {
                Some(e) => tag_end + 1 + e + close.len(),
                None => break,
            }
        };
        let chunk = &xml[start..end];
        let kind = match extract_xml_attr(open_tag, "type").as_deref() {
            Some("whole") => "whole",
            Some("decimal") => "decimal",
            Some("date") => "date",
            Some("textLength") => "text_length",
            _ => "list",
        }
        .to_owned();
        let operator = match extract_xml_attr(open_tag, "operator").as_deref() {
            Some("notBetween") => "not_between",
            Some("equal") => "equal",
            Some("notEqual") => "not_equal",
            Some("greaterThan") => "greater_than",
            Some("lessThan") => "less_than",
            Some("greaterThanOrEqual") => "greater_or_equal",
            Some("lessThanOrEqual") => "less_or_equal",
            _ => "between",
        }
        .to_owned();
        let range = extract_xml_attr(open_tag, "sqref").unwrap_or_default();
        if !range.is_empty() {
            let show_dropdown = extract_xml_attr(open_tag, "showDropDown")
                .map(|v| v != "1" && !v.eq_ignore_ascii_case("true"))
                .unwrap_or(true);
            let allow_blank = extract_xml_attr(open_tag, "allowBlank")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(true);
            let formula1 = extract_tag_text(chunk, "formula1")
                .map(|s| s.trim_matches('"').to_owned())
                .unwrap_or_default();
            let formula2 = extract_tag_text(chunk, "formula2").unwrap_or_default();
            let error_title = extract_xml_attr(open_tag, "errorTitle")
                .map(|s| xml_unescape(&s))
                .unwrap_or_default();
            let error_message = extract_xml_attr(open_tag, "error")
                .map(|s| xml_unescape(&s))
                .unwrap_or_default();
            out.push(DataValidationDto {
                range,
                kind,
                operator,
                formula1,
                formula2,
                show_dropdown,
                error_title,
                error_message,
                allow_blank,
            });
        }
        pos = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_closing_dv_followed_by_normal_rule_parses_as_two_rules() {
        let xml = r#"<dataValidations count="2">
            <dataValidation type="whole" sqref="A1" allowBlank="1" errorTitle="A &amp; B"/>
            <dataValidation type="list" sqref="B1:B5"><formula1>"Red,Green,Blue"</formula1></dataValidation>
        </dataValidations>"#;
        let rules = parse_data_validations_xml(xml);
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].range, "A1");
        assert_eq!(rules[0].kind, "whole");
        assert_eq!(rules[0].error_title, "A & B");
        assert_eq!(rules[0].formula1, "");
        assert_eq!(rules[1].range, "B1:B5");
        assert_eq!(rules[1].kind, "list");
        assert_eq!(rules[1].formula1, "Red,Green,Blue");
    }

    #[test]
    fn namespaced_dv_and_formula_with_attributes_parse_cleanly() {
        let xml = r#"<x:dataValidations count="2">
            <x:dataValidation type="list" sqref="C1:C10" errorTitle="Don&apos;t" error="Pick &lt;one&gt;">
                <x:formula1 xml:space="preserve">"Alpha,Beta"</x:formula1>
            </x:dataValidation>
            <x:dataValidation type="whole" operator="between" sqref="D1:D5">
                <x:formula1 xml:space="preserve">10</x:formula1>
                <x:formula2 xml:space="preserve">20</x:formula2>
            </x:dataValidation>
        </x:dataValidations>"#;
        let rules = parse_data_validations_xml(xml);
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].range, "C1:C10");
        assert_eq!(rules[0].formula1, "Alpha,Beta");
        assert_eq!(rules[0].error_title, "Don't");
        assert_eq!(rules[0].error_message, "Pick <one>");
        assert_eq!(rules[1].range, "D1:D5");
        assert_eq!(rules[1].operator, "between");
        assert_eq!(rules[1].formula1, "10");
        assert_eq!(rules[1].formula2, "20");
    }

    #[test]
    fn list_formula1_serialization_preserves_formulas_and_refs() {
        let make_rule = |f1: &str| DataValidationDto {
            range: "A1:A5".to_owned(),
            kind: "list".to_owned(),
            operator: "between".to_owned(),
            formula1: f1.to_owned(),
            formula2: String::new(),
            show_dropdown: true,
            error_title: "Can't".to_owned(),
            error_message: String::new(),
            allow_blank: true,
        };
        let xml = serialize_data_validations_xml(&[
            make_rule("Approved,Pending,Review"),
            make_rule("=INDIRECT(B1)"),
            make_rule("INDIRECT(B1)"),
            make_rule("Sheet2!$A$1:$A$5"),
            make_rule("Sheet2!A1"),
            make_rule("StatusList"),
            make_rule("A1"),
            make_rule("\"Yes,No\""),
        ])
        .unwrap();
        assert!(xml.contains("errorTitle=\"Can&apos;t\""));
        assert!(xml.contains("<formula1>&quot;Approved,Pending,Review&quot;</formula1>"));
        assert!(xml.contains("<formula1>=INDIRECT(B1)</formula1>"));
        assert!(xml.contains("<formula1>INDIRECT(B1)</formula1>"));
        assert!(xml.contains("<formula1>Sheet2!$A$1:$A$5</formula1>"));
        assert!(xml.contains("<formula1>Sheet2!A1</formula1>"));
        assert!(xml.contains("<formula1>StatusList</formula1>"));
        assert!(xml.contains("<formula1>A1</formula1>"));
        assert!(xml.contains("<formula1>&quot;Yes,No&quot;</formula1>"));
        let reparsed = parse_data_validations_xml(&xml);
        assert_eq!(reparsed.len(), 8);
        assert_eq!(reparsed[0].error_title, "Can't");
        assert_eq!(reparsed[0].formula1, "Approved,Pending,Review");
        assert_eq!(reparsed[1].formula1, "=INDIRECT(B1)");
        assert_eq!(reparsed[3].formula1, "Sheet2!$A$1:$A$5");
        assert_eq!(reparsed[5].formula1, "StatusList");
    }
}
