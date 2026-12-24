#![forbid(unsafe_code)]

//! Extended ECMA-376 worksheet function pack: Bessel, Trig/Hyperbolic, Math,
//! Statistical Distributions, Text/Info, and Financial functions.

use std::f64::consts::PI;

use engine_core::{CellError, CellValue};

use crate::helpers::{as_bool, as_number, as_text, collect_numbers, first_error};

pub fn dispatch(name: &str, args: &[CellValue]) -> Option<CellValue> {
    if let Some(e) = first_error(args) {
        if name != "ERROR.TYPE" {
            return Some(CellValue::Error(e));
        }
    }
    let res = match name {
        // --- Trig / Hyperbolic / Math ---
        "DEGREES" => one_num(args, |x| x * 180.0 / PI),
        "RADIANS" => one_num(args, |x| x * PI / 180.0),
        "SINH" => one_num(args, f64::sinh),
        "COSH" => one_num(args, f64::cosh),
        "TANH" => one_num(args, f64::tanh),
        "ASINH" => one_num(args, f64::asinh),
        "ACOSH" => one_num_res(args, |x| if x < 1.0 { Err(CellError::Num) } else { Ok(x.acosh()) }),
        "ATANH" => one_num_res(args, |x| if x <= -1.0 || x >= 1.0 { Err(CellError::Num) } else { Ok(x.atanh()) }),
        "COT" => one_num_res(args, |x| {
            let t = x.tan();
            if t == 0.0 { Err(CellError::Div0) } else { Ok(1.0 / t) }
        }),
        "COTH" => one_num_res(args, |x| {
            let t = x.tanh();
            if t == 0.0 { Err(CellError::Div0) } else { Ok(1.0 / t) }
        }),
        "CSC" => one_num_res(args, |x| {
            let s = x.sin();
            if s == 0.0 { Err(CellError::Div0) } else { Ok(1.0 / s) }
        }),
        "CSCH" => one_num_res(args, |x| {
            let s = x.sinh();
            if s == 0.0 { Err(CellError::Div0) } else { Ok(1.0 / s) }
        }),
        "SEC" => one_num_res(args, |x| {
            let c = x.cos();
            if c == 0.0 { Err(CellError::Div0) } else { Ok(1.0 / c) }
        }),
        "SECH" => one_num(args, |x| 1.0 / x.cosh()),
        "ACOT" => one_num(args, |x| PI / 2.0 - x.atan()),
        "ACOTH" => one_num_res(args, |x| {
            if x.abs() <= 1.0 { Err(CellError::Num) } else { Ok(0.5 * ((x + 1.0) / (x - 1.0)).ln()) }
        }),
        "SQRTPI" => one_num_res(args, |x| if x < 0.0 { Err(CellError::Num) } else { Ok((x * PI).sqrt()) }),
        "EVEN" => one_num(args, |x| {
            let sign = if x < 0.0 { -1.0 } else { 1.0 };
            let mut n = x.abs().ceil();
            if n % 2.0 != 0.0 {
                n += 1.0;
            }
            sign * n
        }),
        "ODD" => one_num(args, |x| {
            if x == 0.0 {
                return 1.0;
            }
            let sign = if x < 0.0 { -1.0 } else { 1.0 };
            let mut n = x.abs().ceil();
            if n % 2.0 == 0.0 {
                n += 1.0;
            }
            sign * n
        }),
        "QUOTIENT" => two_num_res(args, |a, b| if b == 0.0 { Err(CellError::Div0) } else { Ok((a / b).trunc()) }),
        "MROUND" => two_num_res(args, |num, mult| {
            if mult == 0.0 {
                return Ok(0.0);
            }
            if num != 0.0 && num.signum() != mult.signum() {
                return Err(CellError::Num);
            }
            Ok((num / mult).round() * mult)
        }),
        "FACTDOUBLE" => one_num_res(args, |x| {
            let n = x.floor() as i64;
            if n < -1 || n > 300 {
                return Err(CellError::Num);
            }
            let mut prod = 1.0_f64;
            let mut k = n;
            while k > 1 {
                prod *= k as f64;
                k -= 2;
            }
            Ok(prod)
        }),
        "MULTINOMIAL" => {
            let nums = match collect_numbers(args, false) {
                Ok(v) => v,
                Err(e) => return Some(CellValue::Error(e)),
            };
            if nums.iter().any(|&v| v < 0.0) {
                return Some(CellValue::Error(CellError::Num));
            }
            let ints: Vec<u64> = nums.iter().map(|v| v.floor() as u64).collect();
            let total: u64 = ints.iter().sum();
            let mut log_res = ln_gamma(total as f64 + 1.0);
            for k in ints {
                log_res -= ln_gamma(k as f64 + 1.0);
            }
            CellValue::number(log_res.exp().round())
        }
        "PERMUT" => two_num_res(args, |n, k| {
            let (ni, ki) = (n.floor() as i64, k.floor() as i64);
            if ni < 0 || ki < 0 || ki > ni {
                return Err(CellError::Num);
            }
            Ok((ln_gamma(ni as f64 + 1.0) - ln_gamma((ni - ki) as f64 + 1.0)).exp().round())
        }),
        "PERMUTATIONA" => two_num_res(args, |n, k| {
            let (ni, ki) = (n.floor(), k.floor());
            if ni < 0.0 || ki < 0.0 {
                return Err(CellError::Num);
            }
            Ok(ni.powf(ki))
        }),
        "COMBINA" => two_num_res(args, |n, k| {
            let (ni, ki) = (n.floor() as i64, k.floor() as i64);
            if ni < 0 || ki < 0 || (ni == 0 && ki > 0) {
                return Err(CellError::Num);
            }
            if ki == 0 {
                return Ok(1.0);
            }
            let top = (ni + ki - 1) as f64;
            Ok((ln_gamma(top + 1.0) - ln_gamma(ki as f64 + 1.0) - ln_gamma((ni - 1) as f64 + 1.0)).exp().round())
        }),
        "GAMMALN" => one_num_res(args, |x| if x <= 0.0 { Err(CellError::Num) } else { Ok(ln_gamma(x)) }),
        "SUMSQ" => {
            let nums = match collect_numbers(args, true) {
                Ok(v) => v,
                Err(e) => return Some(CellValue::Error(e)),
            };
            CellValue::number(nums.iter().map(|v| v * v).sum())
        }
        "DEVSQ" => {
            let nums = match collect_numbers(args, false) {
                Ok(v) => v,
                Err(e) => return Some(CellValue::Error(e)),
            };
            if nums.is_empty() {
                return Some(CellValue::Error(CellError::Div0));
            }
            let mean = nums.iter().sum::<f64>() / nums.len() as f64;
            CellValue::number(nums.iter().map(|v| (v - mean).powi(2)).sum())
        }
        "AVEDEV" => {
            let nums = match collect_numbers(args, false) {
                Ok(v) => v,
                Err(e) => return Some(CellValue::Error(e)),
            };
            if nums.is_empty() {
                return Some(CellValue::Error(CellError::Div0));
            }
            let mean = nums.iter().sum::<f64>() / nums.len() as f64;
            CellValue::number(nums.iter().map(|v| (v - mean).abs()).sum::<f64>() / nums.len() as f64)
        }
        "GEOMEAN" => {
            let nums = match collect_numbers(args, false) {
                Ok(v) => v,
                Err(e) => return Some(CellValue::Error(e)),
            };
            if nums.is_empty() || nums.iter().any(|&v| v <= 0.0) {
                return Some(CellValue::Error(CellError::Num));
            }
            let log_sum: f64 = nums.iter().map(|v| v.ln()).sum();
            CellValue::number((log_sum / nums.len() as f64).exp())
        }
        "HARMEAN" => {
            let nums = match collect_numbers(args, false) {
                Ok(v) => v,
                Err(e) => return Some(CellValue::Error(e)),
            };
            if nums.is_empty() || nums.iter().any(|&v| v <= 0.0) {
                return Some(CellValue::Error(CellError::Num));
            }
            let inv_sum: f64 = nums.iter().map(|v| 1.0 / v).sum();
            CellValue::number(nums.len() as f64 / inv_sum)
        }
        "SKEW" => {
            let nums = match collect_numbers(args, false) {
                Ok(v) => v,
                Err(e) => return Some(CellValue::Error(e)),
            };
            let n = nums.len();
            if n < 3 {
                return Some(CellValue::Error(CellError::Div0));
            }
            let nf = n as f64;
            let mean = nums.iter().sum::<f64>() / nf;
            let s = (nums.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (nf - 1.0)).sqrt();
            if s == 0.0 {
                return Some(CellValue::Error(CellError::Div0));
            }
            let m3: f64 = nums.iter().map(|v| ((v - mean) / s).powi(3)).sum();
            CellValue::number(nf / ((nf - 1.0) * (nf - 2.0)) * m3)
        }
        "KURT" => {
            let nums = match collect_numbers(args, false) {
                Ok(v) => v,
                Err(e) => return Some(CellValue::Error(e)),
            };
            let n = nums.len();
            if n < 4 {
                return Some(CellValue::Error(CellError::Div0));
            }
            let nf = n as f64;
            let mean = nums.iter().sum::<f64>() / nf;
            let s = (nums.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (nf - 1.0)).sqrt();
            if s == 0.0 {
                return Some(CellValue::Error(CellError::Div0));
            }
            let m4: f64 = nums.iter().map(|v| ((v - mean) / s).powi(4)).sum();
            let term1 = nf * (nf + 1.0) / ((nf - 1.0) * (nf - 2.0) * (nf - 3.0)) * m4;
            let term2 = 3.0 * (nf - 1.0).powi(2) / ((nf - 2.0) * (nf - 3.0));
            CellValue::number(term1 - term2)
        }
        "FISHER" => one_num_res(args, |x| {
            if x <= -1.0 || x >= 1.0 { Err(CellError::Num) } else { Ok(0.5 * ((1.0 + x) / (1.0 - x)).ln()) }
        }),
        "FISHERINV" => one_num(args, |y| {
            let e = (2.0 * y).exp();
            (e - 1.0) / (e + 1.0)
        }),
        "STANDARDIZE" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let (x, m, s) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2])) {
                (Ok(a), Ok(b), Ok(c)) => (a, b, c),
                (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return Some(CellValue::Error(e)),
            };
            if s <= 0.0 { CellValue::Error(CellError::Num) } else { CellValue::number((x - m) / s) }
        }
        // --- Distributions ---
        "PHI" => one_num(args, std_norm_pdf),
        "GAUSS" => one_num(args, |z| std_norm_cdf(z) - 0.5),
        "NORM.S.DIST" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let z = match as_number(&args[0]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let cum = match as_bool(&args[1]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            CellValue::number(if cum { std_norm_cdf(z) } else { std_norm_pdf(z) })
        }
        "NORM.DIST" => {
            if args.len() < 4 { return Some(CellValue::Error(CellError::Value)); }
            let (x, m, s) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2])) {
                (Ok(a), Ok(b), Ok(c)) => (a, b, c),
                (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return Some(CellValue::Error(e)),
            };
            let cum = match as_bool(&args[3]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            if s <= 0.0 {
                return Some(CellValue::Error(CellError::Num));
            }
            let z = (x - m) / s;
            CellValue::number(if cum { std_norm_cdf(z) } else { std_norm_pdf(z) / s })
        }
        "NORM.S.INV" => one_num_res(args, std_norm_inv),
        "NORM.INV" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let (p, m, s) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2])) {
                (Ok(a), Ok(b), Ok(c)) => (a, b, c),
                (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return Some(CellValue::Error(e)),
            };
            if s <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            match std_norm_inv(p) {
                Ok(z) => CellValue::number(m + s * z),
                Err(e) => CellValue::Error(e),
            }
        }
        "EXPON.DIST" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let (x, lam) = match (as_number(&args[0]), as_number(&args[1])) {
                (Ok(a), Ok(b)) => (a, b),
                (Err(e), _) | (_, Err(e)) => return Some(CellValue::Error(e)),
            };
            let cum = match as_bool(&args[2]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            if x < 0.0 || lam <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            CellValue::number(if cum { 1.0 - (-lam * x).exp() } else { lam * (-lam * x).exp() })
        }
        "POISSON.DIST" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let (x, mean) = match (as_number(&args[0]), as_number(&args[1])) {
                (Ok(a), Ok(b)) => (a, b),
                (Err(e), _) | (_, Err(e)) => return Some(CellValue::Error(e)),
            };
            let cum = match as_bool(&args[2]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let k = x.floor() as i64;
            if k < 0 || mean <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            let pmf = |j: i64| (j as f64 * mean.ln() - mean - ln_gamma(j as f64 + 1.0)).exp();
            let v = if cum { (0..=k).map(pmf).sum() } else { pmf(k) };
            CellValue::number(v)
        }
        "BINOM.DIST" => {
            if args.len() < 4 { return Some(CellValue::Error(CellError::Value)); }
            let (s, t, p) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2])) {
                (Ok(a), Ok(b), Ok(c)) => (a, b, c),
                (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return Some(CellValue::Error(e)),
            };
            let cum = match as_bool(&args[3]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let (ki, ni) = (s.floor() as i64, t.floor() as i64);
            if ki < 0 || ni < 0 || ki > ni || !(0.0..=1.0).contains(&p) {
                return Some(CellValue::Error(CellError::Num));
            }
            let pmf = |j: i64| {
                if p == 0.0 { return if j == 0 { 1.0 } else { 0.0 }; }
                if p == 1.0 { return if j == ni { 1.0 } else { 0.0 }; }
                let log_c = ln_gamma(ni as f64 + 1.0) - ln_gamma(j as f64 + 1.0) - ln_gamma((ni - j) as f64 + 1.0);
                (log_c + j as f64 * p.ln() + (ni - j) as f64 * (1.0 - p).ln()).exp()
            };
            let v = if cum { (0..=ki).map(pmf).sum() } else { pmf(ki) };
            CellValue::number(v)
        }
        // --- Bessel & Engineering ---
        "BESSELJ" => two_num_res(args, |x, n| {
            let ni = n.floor() as i64;
            if ni < 0 { Err(CellError::Num) } else { Ok(bessel_j(ni as u32, x)) }
        }),
        "BESSELI" => two_num_res(args, |x, n| {
            let ni = n.floor() as i64;
            if ni < 0 { Err(CellError::Num) } else { Ok(bessel_i(ni as u32, x)) }
        }),
        "CONVERT" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let val = match as_number(&args[0]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let from = match as_text(&args[1]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let to = match as_text(&args[2]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            match convert_unit(val, &from, &to) {
                Some(v) => CellValue::number(v),
                None => CellValue::Error(CellError::Na),
            }
        }
        // --- Text & Info ---
        "EXACT" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            match (as_text(&args[0]), as_text(&args[1])) {
                (Ok(a), Ok(b)) => CellValue::Bool(a == b),
                (Err(e), _) | (_, Err(e)) => CellValue::Error(e),
            }
        }
        "CLEAN" => {
            let s = match args.first().map(as_text) { Some(Ok(v)) => v, _ => String::new() };
            CellValue::Text(s.chars().filter(|&c| (c as u32) >= 32).collect())
        }
        "CHAR" => one_num_res(args, |x| {
            let code = x.floor() as u32;
            if !(1..=255).contains(&code) { Err(CellError::Value) } else { Ok(code as f64) }
        }).into_char_or_self(),
        "CODE" => {
            let s = match args.first().map(as_text) { Some(Ok(v)) => v, _ => return Some(CellValue::Error(CellError::Value)) };
            match s.chars().next() {
                Some(c) => CellValue::number(c as u32 as f64),
                None => CellValue::Error(CellError::Value),
            }
        }
        "UNICODE" => {
            let s = match args.first().map(as_text) { Some(Ok(v)) => v, _ => return Some(CellValue::Error(CellError::Value)) };
            match s.chars().next() {
                Some(c) => CellValue::number(c as u32 as f64),
                None => CellValue::Error(CellError::Value),
            }
        }
        "UNICHAR" => {
            let n = match args.first().map(as_number) { Some(Ok(v)) => v.floor() as u32, _ => return Some(CellValue::Error(CellError::Value)) };
            match char::from_u32(n) {
                Some(c) => CellValue::Text(c.to_string()),
                None => CellValue::Error(CellError::Value),
            }
        }
        "TEXTBEFORE" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let (text, delim) = match (as_text(&args[0]), as_text(&args[1])) {
                (Ok(a), Ok(b)) => (a, b),
                (Err(e), _) | (_, Err(e)) => return Some(CellValue::Error(e)),
            };
            match text.find(&delim) {
                Some(pos) => CellValue::Text(text[..pos].to_owned()),
                None => CellValue::Error(CellError::Na),
            }
        }
        "TEXTAFTER" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let (text, delim) = match (as_text(&args[0]), as_text(&args[1])) {
                (Ok(a), Ok(b)) => (a, b),
                (Err(e), _) | (_, Err(e)) => return Some(CellValue::Error(e)),
            };
            match text.find(&delim) {
                Some(pos) => CellValue::Text(text[pos + delim.len()..].to_owned()),
                None => CellValue::Error(CellError::Na),
            }
        }
        "N" => match args.first() {
            Some(CellValue::Number(n)) => CellValue::number(*n),
            Some(CellValue::Bool(true)) => CellValue::number(1.0),
            Some(CellValue::Error(e)) => CellValue::Error(*e),
            _ => CellValue::number(0.0),
        },
        "T" => match args.first() {
            Some(CellValue::Text(s)) => CellValue::Text(s.clone()),
            Some(CellValue::Error(e)) => CellValue::Error(*e),
            _ => CellValue::Text(String::new()),
        },
        "ERROR.TYPE" => match args.first() {
            Some(CellValue::Error(CellError::Null)) => CellValue::number(1.0),
            Some(CellValue::Error(CellError::Div0)) => CellValue::number(2.0),
            Some(CellValue::Error(CellError::Value)) => CellValue::number(3.0),
            Some(CellValue::Error(CellError::Ref)) => CellValue::number(4.0),
            Some(CellValue::Error(CellError::Name)) => CellValue::number(5.0),
            Some(CellValue::Error(CellError::Num)) => CellValue::number(6.0),
            Some(CellValue::Error(CellError::Na)) => CellValue::number(7.0),
            Some(CellValue::Error(CellError::Spill)) => CellValue::number(9.0),
            Some(CellValue::Error(CellError::Calc)) => CellValue::number(14.0),
            _ => CellValue::Error(CellError::Na),
        },
        "BASE" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let num = match as_number(&args[0]) { Ok(v) => v.floor() as u64, Err(e) => return Some(CellValue::Error(e)) };
            let radix = match as_number(&args[1]) { Ok(v) => v.floor() as u32, Err(e) => return Some(CellValue::Error(e)) };
            if !(2..=36).contains(&radix) { return Some(CellValue::Error(CellError::Num)); }
            let min_len = args.get(2).and_then(|a| as_number(a).ok()).unwrap_or(0.0).max(0.0) as usize;
            let mut s = format_radix(num, radix);
            while s.len() < min_len {
                s.insert(0, '0');
            }
            CellValue::Text(s)
        }
        "DECIMAL" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let text = match as_text(&args[0]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let radix = match as_number(&args[1]) { Ok(v) => v.floor() as u32, Err(e) => return Some(CellValue::Error(e)) };
            if !(2..=36).contains(&radix) { return Some(CellValue::Error(CellError::Num)); }
            match u64::from_str_radix(text.trim(), radix) {
                Ok(n) => CellValue::number(n as f64),
                Err(_) => CellValue::Error(CellError::Num),
            }
        }
        // --- Financial ---
        "EFFECT" => two_num_res(args, |nom, npery| {
            let n = npery.floor();
            if nom <= 0.0 || n < 1.0 { Err(CellError::Num) } else { Ok((1.0 + nom / n).powf(n) - 1.0) }
        }),
        "NOMINAL" => two_num_res(args, |eff, npery| {
            let n = npery.floor();
            if eff <= 0.0 || n < 1.0 { Err(CellError::Num) } else { Ok(n * ((eff + 1.0).powf(1.0 / n) - 1.0)) }
        }),
        "PDURATION" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let (rate, pv, fv) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2])) {
                (Ok(a), Ok(b), Ok(c)) => (a, b, c),
                (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return Some(CellValue::Error(e)),
            };
            if rate <= 0.0 || pv <= 0.0 || fv <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            CellValue::number((fv / pv).ln() / (1.0 + rate).ln())
        }
        "RRI" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let (nper, pv, fv) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2])) {
                (Ok(a), Ok(b), Ok(c)) => (a, b, c),
                (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return Some(CellValue::Error(e)),
            };
            if nper <= 0.0 || pv == 0.0 { return Some(CellValue::Error(CellError::Num)); }
            CellValue::number((fv / pv).powf(1.0 / nper) - 1.0)
        }
        "SLN" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let (cost, salvage, life) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2])) {
                (Ok(a), Ok(b), Ok(c)) => (a, b, c),
                (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return Some(CellValue::Error(e)),
            };
            if life == 0.0 { CellValue::Error(CellError::Div0) } else { CellValue::number((cost - salvage) / life) }
        }
        "SYD" => {
            if args.len() < 4 { return Some(CellValue::Error(CellError::Value)); }
            let (cost, salvage, life, per) = match (
                as_number(&args[0]), as_number(&args[1]), as_number(&args[2]), as_number(&args[3])
            ) {
                (Ok(a), Ok(b), Ok(c), Ok(d)) => (a, b, c, d),
                _ => return Some(CellValue::Error(CellError::Value)),
            };
            if life <= 0.0 || per <= 0.0 || per > life { return Some(CellValue::Error(CellError::Num)); }
            CellValue::number((cost - salvage) * (life - per + 1.0) * 2.0 / (life * (life + 1.0)))
        }
        _ => return None,
    };
    Some(res)
}

trait IntoCharOrSelf {
    fn into_char_or_self(self) -> CellValue;
}

impl IntoCharOrSelf for CellValue {
    fn into_char_or_self(self) -> CellValue {
        match self {
            CellValue::Number(n) => match char::from_u32(n as u32) {
                Some(c) => CellValue::Text(c.to_string()),
                None => CellValue::Error(CellError::Value),
            },
            other => other,
        }
    }
}

fn one_num<F: Fn(f64) -> f64>(args: &[CellValue], f: F) -> CellValue {
    match args.first().map(as_number) {
        Some(Ok(x)) => CellValue::number(f(x)),
        Some(Err(e)) => CellValue::Error(e),
        None => CellValue::Error(CellError::Value),
    }
}

fn one_num_res<F: Fn(f64) -> Result<f64, CellError>>(args: &[CellValue], f: F) -> CellValue {
    match args.first().map(as_number) {
        Some(Ok(x)) => match f(x) {
            Ok(v) => CellValue::number(v),
            Err(e) => CellValue::Error(e),
        },
        Some(Err(e)) => CellValue::Error(e),
        None => CellValue::Error(CellError::Value),
    }
}

fn two_num_res<F: Fn(f64, f64) -> Result<f64, CellError>>(args: &[CellValue], f: F) -> CellValue {
    if args.len() < 2 {
        return CellValue::Error(CellError::Value);
    }
    match (as_number(&args[0]), as_number(&args[1])) {
        (Ok(a), Ok(b)) => match f(a, b) {
            Ok(v) => CellValue::number(v),
            Err(e) => CellValue::Error(e),
        },
        (Err(e), _) | (_, Err(e)) => CellValue::Error(e),
    }
}

/// Lanczos approximation for ln(Gamma(x)).
fn ln_gamma(x: f64) -> f64 {
    const COEF: [f64; 6] = [
        76.180_091_729_471_46,
        -86.505_320_329_416_77,
        24.014_098_240_830_91,
        -1.231_739_572_450_155,
        0.001_208_650_973_866_179,
        -0.000_005_395_239_384_953,
    ];
    let mut y = x;
    let mut tmp = x + 5.5;
    tmp -= (x + 0.5) * tmp.ln();
    let mut ser = 1.000_000_000_190_015;
    for c in COEF {
        y += 1.0;
        ser += c / y;
    }
    -tmp + (2.506_628_274_631_000_5 * ser / x).ln()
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

fn std_norm_pdf(z: f64) -> f64 {
    (-0.5 * z * z).exp() / (2.0 * PI).sqrt()
}

fn std_norm_cdf(z: f64) -> f64 {
    0.5 * (1.0 + erf(z / std::f64::consts::SQRT_2))
}

/// Peter John Acklam rational approximation for standard normal inverse CDF.
fn std_norm_inv(p: f64) -> Result<f64, CellError> {
    if p <= 0.0 || p >= 1.0 {
        return Err(CellError::Num);
    }
    const A: [f64; 6] = [
        -3.969_683_028_665_376e1, 2.209_460_984_245_205e2, -2.759_285_104_469_687e2,
        1.383_577_518_672_690e2, -3.066_479_806_614_716e1, 2.506_628_277_459_239,
    ];
    const B: [f64; 5] = [
        -5.447_609_879_822_406e1, 1.615_858_368_580_409e2, -1.556_989_798_598_866e2,
        6.680_131_188_771_972e1, -1.328_068_155_288_572e1,
    ];
    const C: [f64; 6] = [
        -7.784_894_002_430_293e-3, -3.223_964_580_411_365e-1, -2.400_758_277_161_838,
        -2.549_732_539_343_734, 4.374_664_141_464_968, 2.938_163_982_698_783,
    ];
    const D: [f64; 4] = [
        7.784_695_709_041_462e-3, 3.224_671_290_700_398e-1,
        2.445_134_137_142_996, 3.754_408_661_907_416,
    ];
    let p_low = 0.02425;
    let p_high = 1.0 - p_low;
    let z = if p < p_low {
        let q = (-2.0 * p.ln()).sqrt();
        (((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    } else if p <= p_high {
        let q = p - 0.5;
        let r = q * q;
        (((((A[0] * r + A[1]) * r + A[2]) * r + A[3]) * r + A[4]) * r + A[5]) * q
            / (((((B[0] * r + B[1]) * r + B[2]) * r + B[3]) * r + B[4]) * r + 1.0)
    } else {
        let q = (-2.0 * (1.0 - p).ln()).sqrt();
        -(((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    };
    Ok(z)
}

fn bessel_j(n: u32, x: f64) -> f64 {
    let mut sum = 0.0_f64;
    let half = 0.5 * x;
    for k in 0..40u32 {
        let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
        let log_term = ((2 * k + n) as f64) * half.abs().max(1e-300).ln()
            - ln_gamma(k as f64 + 1.0)
            - ln_gamma((k + n) as f64 + 1.0);
        let term = if x == 0.0 {
            if k == 0 && n == 0 { 1.0 } else { 0.0 }
        } else {
            sign * log_term.exp() * if x < 0.0 && (2 * k + n) % 2 == 1 { -1.0 } else { 1.0 }
        };
        sum += term;
        if term.abs() < 1e-15 * sum.abs().max(1.0) {
            break;
        }
    }
    sum
}

fn bessel_i(n: u32, x: f64) -> f64 {
    let mut sum = 0.0_f64;
    let half = 0.5 * x;
    for k in 0..40u32 {
        let log_term = ((2 * k + n) as f64) * half.abs().max(1e-300).ln()
            - ln_gamma(k as f64 + 1.0)
            - ln_gamma((k + n) as f64 + 1.0);
        let term = if x == 0.0 {
            if k == 0 && n == 0 { 1.0 } else { 0.0 }
        } else {
            log_term.exp() * if x < 0.0 && (2 * k + n) % 2 == 1 { -1.0 } else { 1.0 }
        };
        sum += term;
        if term.abs() < 1e-15 * sum.abs().max(1.0) {
            break;
        }
    }
    sum
}

fn format_radix(mut n: u64, radix: u32) -> String {
    const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    if n == 0 {
        return "0".to_owned();
    }
    let mut buf = Vec::new();
    while n > 0 {
        buf.push(DIGITS[(n % u64::from(radix)) as usize]);
        n /= u64::from(radix);
    }
    buf.reverse();
    String::from_utf8(buf).unwrap_or_default()
}

fn convert_unit(val: f64, from: &str, to: &str) -> Option<f64> {
    if from == to {
        return Some(val);
    }
    // Temperature
    match (from, to) {
        ("C", "F") => return Some(val * 9.0 / 5.0 + 32.0),
        ("F", "C") => return Some((val - 32.0) * 5.0 / 9.0),
        ("C", "K") => return Some(val + 273.15),
        ("K", "C") => return Some(val - 273.15),
        ("F", "K") => return Some((val - 32.0) * 5.0 / 9.0 + 273.15),
        ("K", "F") => return Some((val - 273.15) * 9.0 / 5.0 + 32.0),
        _ => {}
    }
    // Length (meters base)
    let len_m = |u: &str| match u {
        "m" => Some(1.0),
        "km" => Some(1000.0),
        "cm" => Some(0.01),
        "mm" => Some(0.001),
        "in" => Some(0.0254),
        "ft" => Some(0.3048),
        "yd" => Some(0.9144),
        "mi" => Some(1609.344),
        _ => None,
    };
    if let (Some(a), Some(b)) = (len_m(from), len_m(to)) {
        return Some(val * a / b);
    }
    // Mass (grams base)
    let mass_g = |u: &str| match u {
        "g" => Some(1.0),
        "kg" => Some(1000.0),
        "lbm" => Some(453.592_37),
        "ozm" => Some(28.349_523_125),
        _ => None,
    };
    if let (Some(a), Some(b)) = (mass_g(from), mass_g(to)) {
        return Some(val * a / b);
    }
    None
}
