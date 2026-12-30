#![forbid(unsafe_code)]

//! Second extended ECMA-376 function pack: Complex numbers, ERF/ERFC, Engineering,
//! Financial depreciation & cashflows, Distributions, Math, Text, and Dynamic Array shaping.

use std::f64::consts::PI;

use engine_core::{CellError, CellValue};

use crate::helpers::{as_bool, as_number, as_text, collect_numbers, first_error, flatten_values};

pub fn dispatch(name: &str, args: &[CellValue]) -> Option<CellValue> {
    if let Some(e) = first_error(args) {
        return Some(CellValue::Error(e));
    }
    let res = match name {
        // --- Engineering: Complex Numbers ---
        "COMPLEX" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let re = match as_number(&args[0]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let im = match as_number(&args[1]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let suffix = args.get(2).and_then(|a| as_text(a).ok()).unwrap_or_else(|| "i".to_owned());
            if suffix != "i" && suffix != "j" {
                return Some(CellValue::Error(CellError::Value));
            }
            CellValue::Text(format_complex(re, im, &suffix))
        }
        "IMREAL" => match parse_complex_arg(args.first()) {
            Ok((re, _, _)) => CellValue::number(re),
            Err(e) => CellValue::Error(e),
        },
        "IMAGINARY" => match parse_complex_arg(args.first()) {
            Ok((_, im, _)) => CellValue::number(im),
            Err(e) => CellValue::Error(e),
        },
        "IMABS" => match parse_complex_arg(args.first()) {
            Ok((re, im, _)) => CellValue::number((re * re + im * im).sqrt()),
            Err(e) => CellValue::Error(e),
        },
        "IMARGUMENT" => match parse_complex_arg(args.first()) {
            Ok((re, im, _)) => {
                if re == 0.0 && im == 0.0 {
                    CellValue::Error(CellError::Div0)
                } else {
                    CellValue::number(im.atan2(re))
                }
            }
            Err(e) => CellValue::Error(e),
        },
        "IMCONJUGATE" => match parse_complex_arg(args.first()) {
            Ok((re, im, s)) => CellValue::Text(format_complex(re, -im, &s)),
            Err(e) => CellValue::Error(e),
        },
        "IMSUM" => {
            let mut re_sum = 0.0;
            let mut im_sum = 0.0;
            let mut sfx = "i".to_owned();
            for a in args {
                match parse_complex_arg(Some(a)) {
                    Ok((r, i, s)) => { re_sum += r; im_sum += i; sfx = s; }
                    Err(e) => return Some(CellValue::Error(e)),
                }
            }
            CellValue::Text(format_complex(re_sum, im_sum, &sfx))
        }
        "IMSUB" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            match (parse_complex_arg(Some(&args[0])), parse_complex_arg(Some(&args[1]))) {
                (Ok((r1, i1, s)), Ok((r2, i2, _))) => CellValue::Text(format_complex(r1 - r2, i1 - i2, &s)),
                (Err(e), _) | (_, Err(e)) => CellValue::Error(e),
            }
        }
        "IMPRODUCT" => {
            let (mut rr, mut ri, mut sfx) = (1.0, 0.0, "i".to_owned());
            for a in args {
                match parse_complex_arg(Some(a)) {
                    Ok((r, i, s)) => {
                        let nr = rr * r - ri * i;
                        let ni = rr * i + ri * r;
                        rr = nr;
                        ri = ni;
                        sfx = s;
                    }
                    Err(e) => return Some(CellValue::Error(e)),
                }
            }
            CellValue::Text(format_complex(rr, ri, &sfx))
        }
        "ERF" | "ERF.PRECISE" => {
            if args.is_empty() { return Some(CellValue::Error(CellError::Value)); }
            let lo = match as_number(&args[0]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            if let Some(up_arg) = args.get(1) {
                let hi = match as_number(up_arg) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
                CellValue::number(erf(hi) - erf(lo))
            } else {
                CellValue::number(erf(lo))
            }
        }
        "ERFC" | "ERFC.PRECISE" => {
            let x = match args.first().map(as_number) { Some(Ok(v)) => v, _ => return Some(CellValue::Error(CellError::Value)) };
            CellValue::number(1.0 - erf(x))
        }
        "DELTA" => {
            let a = match args.first().map(as_number) { Some(Ok(v)) => v, _ => return Some(CellValue::Error(CellError::Value)) };
            let b = args.get(1).and_then(|v| as_number(v).ok()).unwrap_or(0.0);
            CellValue::number(if a == b { 1.0 } else { 0.0 })
        }
        "GESTEP" => {
            let a = match args.first().map(as_number) { Some(Ok(v)) => v, _ => return Some(CellValue::Error(CellError::Value)) };
            let step = args.get(1).and_then(|v| as_number(v).ok()).unwrap_or(0.0);
            CellValue::number(if a >= step { 1.0 } else { 0.0 })
        }

        // --- Financial ---
        "DOLLARDE" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let frac_dollar = match as_number(&args[0]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let fraction = match as_number(&args[1]) { Ok(v) => v.floor(), Err(e) => return Some(CellValue::Error(e)) };
            if fraction < 1.0 { return Some(CellValue::Error(CellError::Num)); }
            let sign = if frac_dollar < 0.0 { -1.0 } else { 1.0 };
            let abs_v = frac_dollar.abs();
            let int_part = abs_v.floor();
            let frac_part = abs_v - int_part;
            let digits = 10.0_f64.powf(fraction.log10().ceil().max(1.0));
            CellValue::number(sign * (int_part + (frac_part * digits) / fraction))
        }
        "DOLLARFR" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let dec_dollar = match as_number(&args[0]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let fraction = match as_number(&args[1]) { Ok(v) => v.floor(), Err(e) => return Some(CellValue::Error(e)) };
            if fraction < 1.0 { return Some(CellValue::Error(CellError::Num)); }
            let sign = if dec_dollar < 0.0 { -1.0 } else { 1.0 };
            let abs_v = dec_dollar.abs();
            let int_part = abs_v.floor();
            let frac_part = abs_v - int_part;
            let digits = 10.0_f64.powf(fraction.log10().ceil().max(1.0));
            CellValue::number(sign * (int_part + (frac_part * fraction) / digits))
        }
        "FVSCHEDULE" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let mut principal = match as_number(&args[0]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let rates = match collect_numbers(&args[1..2], false) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            for r in rates {
                principal *= 1.0 + r;
            }
            CellValue::number(principal)
        }
        "ISPMT" => {
            if args.len() < 4 { return Some(CellValue::Error(CellError::Value)); }
            let (rate, per, nper, pv) = match (
                as_number(&args[0]), as_number(&args[1]), as_number(&args[2]), as_number(&args[3])
            ) {
                (Ok(a), Ok(b), Ok(c), Ok(d)) => (a, b, c, d),
                _ => return Some(CellValue::Error(CellError::Value)),
            };
            if nper == 0.0 { return Some(CellValue::Error(CellError::Div0)); }
            CellValue::number(pv * rate * (per / nper - 1.0))
        }
        "DDB" => {
            if args.len() < 4 { return Some(CellValue::Error(CellError::Value)); }
            let (cost, salvage, life, period) = match (
                as_number(&args[0]), as_number(&args[1]), as_number(&args[2]), as_number(&args[3])
            ) {
                (Ok(a), Ok(b), Ok(c), Ok(d)) => (a, b, c, d),
                _ => return Some(CellValue::Error(CellError::Value)),
            };
            let factor = args.get(4).and_then(|v| as_number(v).ok()).unwrap_or(2.0);
            if cost < 0.0 || salvage < 0.0 || life <= 0.0 || period <= 0.0 || period > life || factor <= 0.0 {
                return Some(CellValue::Error(CellError::Num));
            }
            let rate = factor / life;
            let mut book = cost;
            let mut dep = 0.0;
            let p_end = period.floor() as usize;
            for _ in 0..p_end {
                dep = (book * rate).min((book - salvage).max(0.0));
                book -= dep;
            }
            CellValue::number(dep)
        }
        "DB" => {
            if args.len() < 4 { return Some(CellValue::Error(CellError::Value)); }
            let (cost, salvage, life, period) = match (
                as_number(&args[0]), as_number(&args[1]), as_number(&args[2]), as_number(&args[3])
            ) {
                (Ok(a), Ok(b), Ok(c), Ok(d)) => (a, b, c, d),
                _ => return Some(CellValue::Error(CellError::Value)),
            };
            let month = args.get(4).and_then(|v| as_number(v).ok()).unwrap_or(12.0).floor();
            if cost <= 0.0 || salvage < 0.0 || life <= 0.0 || period <= 0.0 || !(1.0..=12.0).contains(&month) {
                return Some(CellValue::Error(CellError::Num));
            }
            let rate = ((1.0 - (salvage / cost).powf(1.0 / life)) * 1000.0).round() / 1000.0;
            let mut total_dep = 0.0;
            let mut dep = 0.0;
            let p_end = period.ceil() as usize;
            for i in 1..=p_end {
                if i == 1 {
                    dep = cost * rate * month / 12.0;
                } else if i as f64 == life + 1.0 {
                    dep = (cost - total_dep) * rate * (12.0 - month) / 12.0;
                } else {
                    dep = (cost - total_dep) * rate;
                }
                total_dep += dep;
            }
            CellValue::number(dep)
        }
        "MIRR" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let vals = match collect_numbers(&args[0..1], false) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let fin_rate = match as_number(&args[1]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let reinv_rate = match as_number(&args[2]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let n = vals.len();
            if n < 2 { return Some(CellValue::Error(CellError::Div0)); }
            let mut pv_neg = 0.0;
            let mut fv_pos = 0.0;
            for (i, &cf) in vals.iter().enumerate() {
                if cf < 0.0 {
                    pv_neg += cf / (1.0 + fin_rate).powi(i as i32);
                } else {
                    fv_pos += cf * (1.0 + reinv_rate).powi((n - 1 - i) as i32);
                }
            }
            if pv_neg == 0.0 || fv_pos == 0.0 {
                return Some(CellValue::Error(CellError::Div0));
            }
            CellValue::number((-fv_pos / pv_neg).powf(1.0 / (n - 1) as f64) - 1.0)
        }
        "TBILLPRICE" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let (settle, mat, disc) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2])) {
                (Ok(a), Ok(b), Ok(c)) => (a, b, c),
                _ => return Some(CellValue::Error(CellError::Value)),
            };
            let dsm = mat - settle;
            if dsm <= 0.0 || dsm > 365.0 || disc <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            CellValue::number(100.0 * (1.0 - disc * dsm / 360.0))
        }
        "TBILLYIELD" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let (settle, mat, pr) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2])) {
                (Ok(a), Ok(b), Ok(c)) => (a, b, c),
                _ => return Some(CellValue::Error(CellError::Value)),
            };
            let dsm = mat - settle;
            if dsm <= 0.0 || dsm > 365.0 || pr <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            CellValue::number(((100.0 - pr) / pr) * (360.0 / dsm))
        }

        // --- Math & Distributions ---
        "SERIESSUM" => {
            if args.len() < 4 { return Some(CellValue::Error(CellError::Value)); }
            let (x, n, m) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2])) {
                (Ok(a), Ok(b), Ok(c)) => (a, b, c),
                _ => return Some(CellValue::Error(CellError::Value)),
            };
            let coeffs = match collect_numbers(&args[3..4], false) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let sum: f64 = coeffs.iter().enumerate().map(|(i, &a)| a * x.powf(n + i as f64 * m)).sum();
            CellValue::number(sum)
        }
        "SUMX2MY2" => paired_sum(args, |x, y| x * x - y * y),
        "SUMX2PY2" => paired_sum(args, |x, y| x * x + y * y),
        "SUMXMY2" => paired_sum(args, |x, y| (x - y) * (x - y)),
        "LOGNORM.DIST" => {
            if args.len() < 4 { return Some(CellValue::Error(CellError::Value)); }
            let (x, mean, sd) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2])) {
                (Ok(a), Ok(b), Ok(c)) => (a, b, c),
                _ => return Some(CellValue::Error(CellError::Value)),
            };
            let cum = match as_bool(&args[3]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            if x <= 0.0 || sd <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            let z = (x.ln() - mean) / sd;
            let v = if cum {
                0.5 * (1.0 + erf(z / std::f64::consts::SQRT_2))
            } else {
                (-0.5 * z * z).exp() / (x * sd * (2.0 * PI).sqrt())
            };
            CellValue::number(v)
        }
        "WEIBULL.DIST" => {
            if args.len() < 4 { return Some(CellValue::Error(CellError::Value)); }
            let (x, alpha, beta) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2])) {
                (Ok(a), Ok(b), Ok(c)) => (a, b, c),
                _ => return Some(CellValue::Error(CellError::Value)),
            };
            let cum = match as_bool(&args[3]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            if x < 0.0 || alpha <= 0.0 || beta <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            let ratio = x / beta;
            let v = if cum {
                1.0 - (-ratio.powf(alpha)).exp()
            } else {
                (alpha / beta) * ratio.powf(alpha - 1.0) * (-ratio.powf(alpha)).exp()
            };
            CellValue::number(v)
        }
        "ARABIC" => {
            let s = match args.first().map(as_text) { Some(Ok(v)) => v, _ => return Some(CellValue::Error(CellError::Value)) };
            match parse_roman(&s) {
                Some(n) => CellValue::number(n as f64),
                None => CellValue::Error(CellError::Value),
            }
        }
        "ROMAN" => {
            let n = match args.first().map(as_number) { Some(Ok(v)) => v.floor() as i64, _ => return Some(CellValue::Error(CellError::Value)) };
            if !(0..=3999).contains(&n) { return Some(CellValue::Error(CellError::Value)); }
            CellValue::Text(format_roman(n as u32))
        }

        // --- Text & Dynamic Arrays ---
        "ARRAYTOTEXT" => {
            let vals = flatten_values(args);
            let mut parts = Vec::with_capacity(vals.len());
            for v in vals {
                match as_text(&v) {
                    Ok(s) => parts.push(s),
                    Err(e) => return Some(CellValue::Error(e)),
                }
            }
            CellValue::Text(parts.join(", "))
        }
        "VALUETOTEXT" => {
            let Some(v) = args.first() else { return Some(CellValue::Error(CellError::Value)); };
            let strict = args.get(1).and_then(|a| as_number(a).ok()).unwrap_or(0.0) != 0.0;
            match v {
                CellValue::Text(s) if strict => CellValue::Text(format!("\"{}\"", s.replace('"', "\"\""))),
                other => match as_text(other) {
                    Ok(s) => CellValue::Text(s),
                    Err(e) => CellValue::Error(e),
                },
            }
        }
        "DOLLAR" => {
            let num = match args.first().map(as_number) { Some(Ok(v)) => v, _ => return Some(CellValue::Error(CellError::Value)) };
            let dec = args.get(1).and_then(|v| as_number(v).ok()).unwrap_or(2.0).trunc().max(0.0) as usize;
            let zeros = "0".repeat(dec);
            let pattern = if dec == 0 {
                "$#,##0;($#,##0)".to_owned()
            } else {
                format!("$#,##0.{zeros};($#,##0.{zeros})")
            };
            CellValue::Text(formatting_print_review::format_value(&CellValue::number(num), &pattern).text)
        }
        "FIXED" => {
            let num = match args.first().map(as_number) { Some(Ok(v)) => v, _ => return Some(CellValue::Error(CellError::Value)) };
            let dec = args.get(1).and_then(|v| as_number(v).ok()).unwrap_or(2.0).trunc().max(0.0) as usize;
            let no_commas = match args.get(2) {
                Some(CellValue::Empty) | None => false,
                Some(v) => match as_bool(v) { Ok(b) => b, Err(e) => return Some(CellValue::Error(e)) },
            };
            let int_pat = if no_commas { "0" } else { "#,##0" };
            let pattern = if dec == 0 {
                int_pat.to_owned()
            } else {
                format!("{int_pat}.{}", "0".repeat(dec))
            };
            CellValue::Text(formatting_print_review::format_value(&CellValue::number(num), &pattern).text)
        }
        "REPT" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let text = match as_text(&args[0]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let n_f = match as_number(&args[1]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            if !n_f.is_finite() || n_f < 0.0 {
                return Some(CellValue::Error(CellError::Value));
            }
            let n_trunc = n_f.trunc();
            if text.is_empty() || n_trunc == 0.0 {
                return Some(CellValue::Text(String::new()));
            }
            let unit_len = text.encode_utf16().count() as u128;
            if n_trunc > 32_767.0 || unit_len.saturating_mul(n_trunc as u128) > 32_767 {
                return Some(CellValue::Error(CellError::Value));
            }
            CellValue::Text(text.repeat(n_trunc as usize))
        }
        "TOCOL" | "TOROW" => {
            let Some(arr) = args.first() else { return Some(CellValue::Error(CellError::Value)); };
            let vals = flatten_values(std::slice::from_ref(arr));
            let n = vals.len();
            if name == "TOCOL" {
                CellValue::Array { rows: n, cols: 1, values: vals }
            } else {
                CellValue::Array { rows: 1, cols: n, values: vals }
            }
        }
        "TAKE" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let (rows, cols, values) = as_matrix(&args[0]);
            let take_r = match as_number(&args[1]) { Ok(v) => v.trunc() as isize, Err(e) => return Some(CellValue::Error(e)) };
            if take_r == 0 { return Some(CellValue::Error(CellError::Calc)); }
            let count = take_r.unsigned_abs().min(rows);
            let start = if take_r > 0 { 0 } else { rows - count };
            let mut out = Vec::with_capacity(count * cols);
            for r in start..start + count {
                out.extend_from_slice(&values[r * cols..(r + 1) * cols]);
            }
            CellValue::Array { rows: count, cols, values: out }
        }
        "DROP" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let (rows, cols, values) = as_matrix(&args[0]);
            let drop_r = match as_number(&args[1]) { Ok(v) => v.trunc() as isize, Err(e) => return Some(CellValue::Error(e)) };
            let count = drop_r.unsigned_abs();
            if count >= rows { return Some(CellValue::Error(CellError::Calc)); }
            let (start, end) = if drop_r >= 0 { (count, rows) } else { (0, rows - count) };
            let mut out = Vec::with_capacity((end - start) * cols);
            for r in start..end {
                out.extend_from_slice(&values[r * cols..(r + 1) * cols]);
            }
            CellValue::Array { rows: end - start, cols, values: out }
        }
        _ => return None,
    };
    Some(res)
}

fn as_matrix(v: &CellValue) -> (usize, usize, Vec<CellValue>) {
    match v {
        CellValue::Array { rows, cols, values } => (*rows, *cols, values.clone()),
        other => (1, 1, vec![other.clone()]),
    }
}

fn paired_sum<F: Fn(f64, f64) -> f64>(args: &[CellValue], f: F) -> CellValue {
    if args.len() < 2 {
        return CellValue::Error(CellError::Value);
    }
    let xs = match collect_numbers(&args[0..1], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let ys = match collect_numbers(&args[1..2], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    if xs.len() != ys.len() {
        return CellValue::Error(CellError::Na);
    }
    CellValue::number(xs.iter().zip(ys.iter()).map(|(&a, &b)| f(a, b)).sum())
}

fn erf(x: f64) -> f64 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let ax = x.abs();
    if ax <= 2.2 {
        let x2 = ax * ax;
        let mut term = ax;
        let mut sum = term;
        for n in 1..60 {
            term *= -x2 / (n as f64);
            let add = term / (2 * n + 1) as f64;
            sum += add;
            if add.abs() < 1e-16 * sum.abs().max(1.0) { break; }
        }
        sign * (2.0 / PI.sqrt()) * sum
    } else {
        let mut cf = ax + 30.0;
        for k in (1..=60).rev() {
            cf = ax + (k as f64 * 0.5) / cf;
        }
        let erfc_val = (-ax * ax).exp() / (PI.sqrt() * cf);
        sign * (1.0 - erfc_val)
    }
}

fn parse_complex_arg(arg: Option<&CellValue>) -> Result<(f64, f64, String), CellError> {
    let v = arg.ok_or(CellError::Value)?;
    if let CellValue::Number(n) = v {
        return Ok((*n, 0.0, "i".to_owned()));
    }
    let s = as_text(v)?.trim().to_owned();
    if s.is_empty() {
        return Ok((0.0, 0.0, "i".to_owned()));
    }
    let suffix = if s.ends_with('j') {
        "j"
    } else if s.ends_with('i') {
        "i"
    } else {
        return s.parse::<f64>().map(|r| (r, 0.0, "i".to_owned())).map_err(|_| CellError::Num);
    };
    let core = &s[..s.len() - 1];
    if core.is_empty() || core == "+" {
        return Ok((0.0, 1.0, suffix.to_owned()));
    }
    if core == "-" {
        return Ok((0.0, -1.0, suffix.to_owned()));
    }
    // Find split between real and imaginary part (skip leading sign and exponent signs).
    let bytes = core.as_bytes();
    let mut split: Option<usize> = None;
    for i in 1..bytes.len() {
        if (bytes[i] == b'+' || bytes[i] == b'-') && !matches!(bytes[i - 1], b'e' | b'E') {
            split = Some(i);
        }
    }
    if let Some(idx) = split {
        let re = core[..idx].parse::<f64>().map_err(|_| CellError::Num)?;
        let im_s = &core[idx..];
        let im = match im_s {
            "+" => 1.0,
            "-" => -1.0,
            _ => im_s.parse::<f64>().map_err(|_| CellError::Num)?,
        };
        Ok((re, im, suffix.to_owned()))
    } else {
        let im = core.parse::<f64>().map_err(|_| CellError::Num)?;
        Ok((0.0, im, suffix.to_owned()))
    }
}

fn format_complex(re: f64, im: f64, suffix: &str) -> String {
    let re = if re.abs() < 1e-12 { 0.0 } else { re };
    let im = if im.abs() < 1e-12 { 0.0 } else { im };
    let fmt = |v: f64| {
        if v.fract() == 0.0 && v.abs() < 1e15 {
            format!("{}", v as i64)
        } else {
            format!("{v}")
        }
    };
    if im == 0.0 {
        return fmt(re);
    }
    let im_str = if im == 1.0 {
        suffix.to_owned()
    } else if im == -1.0 {
        format!("-{suffix}")
    } else {
        format!("{}{suffix}", fmt(im))
    };
    if re == 0.0 {
        im_str
    } else if im > 0.0 {
        format!("{}+{im_str}", fmt(re))
    } else {
        format!("{}{im_str}", fmt(re))
    }
}

fn parse_roman(s: &str) -> Option<i64> {
    let val = |c: char| match c.to_ascii_uppercase() {
        'I' => Some(1),
        'V' => Some(5),
        'X' => Some(10),
        'L' => Some(50),
        'C' => Some(100),
        'D' => Some(500),
        'M' => Some(1000),
        _ => None,
    };
    let s = s.trim();
    if s.is_empty() {
        return Some(0);
    }
    let vals: Vec<i64> = s.chars().map(val).collect::<Option<_>>()?;
    let mut sum = 0i64;
    for i in 0..vals.len() {
        if i + 1 < vals.len() && vals[i] < vals[i + 1] {
            sum -= vals[i];
        } else {
            sum += vals[i];
        }
    }
    Some(sum)
}

fn format_roman(mut n: u32) -> String {
    const TABLE: &[(u32, &str)] = &[
        (1000, "M"), (900, "CM"), (500, "D"), (400, "CD"),
        (100, "C"), (90, "XC"), (50, "L"), (40, "XL"),
        (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I"),
    ];
    let mut out = String::new();
    for &(v, sym) in TABLE {
        while n >= v {
            out.push_str(sym);
            n -= v;
        }
    }
    out
}
