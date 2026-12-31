#![forbid(unsafe_code)]

use engine_core::CellValue;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectedEncoding {
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Utf8,
    Legacy8Bit,
}

impl DetectedEncoding {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Utf8Bom => "utf8-bom",
            Self::Utf16Le => "utf16-le",
            Self::Utf16Be => "utf16-be",
            Self::Utf8 => "utf8",
            Self::Legacy8Bit => "legacy-8bit",
        }
    }
}

pub fn detect_encoding(bytes: &[u8]) -> DetectedEncoding {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        DetectedEncoding::Utf8Bom
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        DetectedEncoding::Utf16Le
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        DetectedEncoding::Utf16Be
    } else if std::str::from_utf8(bytes).is_ok() {
        DetectedEncoding::Utf8
    } else {
        DetectedEncoding::Legacy8Bit
    }
}

/// Splits a CSV sample into up to `max_records` logical records, keeping newlines inside quoted spans intact.
fn sample_csv_records(sample: &str, max_records: usize) -> Vec<String> {
    let mut records = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = sample.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            cur.push(c);
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    cur.push(chars.next().unwrap());
                } else {
                    in_quotes = false;
                }
            }
        } else if c == '"' {
            in_quotes = true;
            cur.push(c);
        } else if c == '\r' || c == '\n' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            if !cur.trim().is_empty() {
                records.push(std::mem::take(&mut cur));
                if records.len() >= max_records {
                    return records;
                }
            } else {
                cur.clear();
            }
        } else {
            cur.push(c);
        }
    }
    if !cur.trim().is_empty() && records.len() < max_records {
        records.push(cur);
    }
    records
}

/// Auto-detects the most consistent delimiter (`,`, `;`, `\t`, `|`) outside quoted spans.
pub fn detect_delimiter(sample: &str) -> char {
    let candidates = [',', ';', '\t', '|'];
    let lines = sample_csv_records(sample, 20);
    if lines.is_empty() {
        return ',';
    }
    let mut best_delim = ',';
    let mut best_score = 0usize;

    for &d in &candidates {
        let counts: Vec<usize> = lines.iter().map(|l| count_unquoted(l, d)).collect();
        let min_c = *counts.iter().min().unwrap_or(&0);
        let max_c = *counts.iter().max().unwrap_or(&0);
        if min_c == 0 {
            continue;
        }
        // Favor delimiters with high count and consistent column counts across lines.
        let consistency_bonus = if min_c == max_c { 100 } else { 0 };
        let score = min_c * 10 + consistency_bonus;
        if score > best_score {
            best_score = score;
            best_delim = d;
        }
    }
    best_delim
}

fn count_unquoted(line: &str, delim: char) -> usize {
    let mut in_quotes = false;
    let mut count = 0usize;
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            if in_quotes {
                if chars.get(i + 1) == Some(&'"') {
                    i += 2;
                    continue;
                }
                in_quotes = false;
            } else if i == 0 || chars[i - 1] == delim {
                // Quotes only delimit a field when they open it.
                in_quotes = true;
            }
        } else if !in_quotes && c == delim {
            count += 1;
        }
        i += 1;
    }
    count
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CsvError {
    UnclosedQuote,
    TrailingCharsAfterQuote,
}

impl std::fmt::Display for CsvError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnclosedQuote => write!(f, "unclosed quoted field at EOF"),
            Self::TrailingCharsAfterQuote => {
                write!(f, "unexpected characters after closing quote")
            }
        }
    }
}

impl std::error::Error for CsvError {}

/// Strict RFC-4180 CSV parser that rejects trailing characters after a closing quote
/// (`"x"junk`) and unclosed quotes at EOF.
pub fn parse_csv_strict(input: &str, delim: char) -> Result<Vec<Vec<String>>, CsvError> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut after_quote = false;
    let mut chars = input.chars().peekable();
    let mut saw_any = false;

    while let Some(c) = chars.next() {
        saw_any = true;
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                    after_quote = true;
                }
            } else {
                field.push(c);
            }
        } else if after_quote {
            if c == delim {
                row.push(std::mem::take(&mut field));
                after_quote = false;
            } else if c == '\r' {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                saw_any = false;
                after_quote = false;
            } else if c == '\n' {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                saw_any = false;
                after_quote = false;
            } else {
                return Err(CsvError::TrailingCharsAfterQuote);
            }
        } else if c == '"' && field.is_empty() {
            in_quotes = true;
        } else if c == delim {
            row.push(std::mem::take(&mut field));
        } else if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
            saw_any = false;
        } else if c == '\n' {
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
            saw_any = false;
        } else {
            field.push(c);
        }
    }

    if in_quotes {
        return Err(CsvError::UnclosedQuote);
    }
    if saw_any || !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}

/// RFC-4180 CSV parser supporting quoted fields, `""` escapes, embedded newlines, and trailing empties.
pub fn parse_csv(input: &str, delim: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();
    let mut saw_any = false;

    while let Some(c) = chars.next() {
        saw_any = true;
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' && field.is_empty() {
            in_quotes = true;
        } else if c == delim {
            row.push(std::mem::take(&mut field));
        } else if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
            saw_any = false;
        } else if c == '\n' {
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
            saw_any = false;
        } else {
            field.push(c);
        }
    }

    if saw_any || !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

pub fn parse_csv_line(line: &str, delim: char) -> Vec<String> {
    if line.is_empty() {
        return Vec::new();
    }
    parse_csv(line, delim).into_iter().next().unwrap_or_default()
}

pub fn parse_fixed_width(input: &str, widths: &[usize]) -> Vec<Vec<String>> {
    input
        .lines()
        .map(|line| {
            let chars: Vec<char> = line.chars().collect();
            let mut offset = 0usize;
            let mut row = Vec::with_capacity(widths.len());
            for &w in widths {
                let end = (offset + w).min(chars.len());
                let slice: String = if offset < chars.len() {
                    chars[offset..end].iter().collect()
                } else {
                    String::new()
                };
                row.push(slice.trim_end().to_owned());
                offset = end;
            }
            row
        })
        .collect()
}

fn has_leading_zero_number(s: &str) -> bool {
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    let bytes = digits.as_bytes();
    bytes.len() >= 2 && bytes[0] == b'0' && bytes[1].is_ascii_digit()
}

/// Infers typed `CellValue` from a raw CSV field string.
/// Preserves identifiers with leading zeros (e.g. `007`, `0123`) as text
/// while keeping standard numbers (`0`, `-0.0`, `0.5`, `42`, `3.14`) numeric.
pub fn infer_csv_value(raw: &str) -> CellValue {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return CellValue::Empty;
    }
    if trimmed.eq_ignore_ascii_case("TRUE") {
        return CellValue::Bool(true);
    }
    if trimmed.eq_ignore_ascii_case("FALSE") {
        return CellValue::Bool(false);
    }
    if has_leading_zero_number(trimmed) {
        return CellValue::Text(raw.to_owned());
    }
    if let Ok(n) = trimmed.parse::<f64>()
        && n.is_finite() {
            return CellValue::number(n);
        }
    CellValue::Text(raw.to_owned())
}
