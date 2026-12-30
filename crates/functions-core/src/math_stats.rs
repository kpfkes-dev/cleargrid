#![forbid(unsafe_code)]

use engine_core::{normalize_number, round_to_15_sig_digits, CellError, CellValue};

use crate::helpers::{as_number, collect_numbers, flatten_values, matches_criteria};

pub fn dispatch(name: &str, args: &[CellValue]) -> Option<CellValue> {
    let res = match name {
        "SUM" => fn_sum(args),
        "PRODUCT" => fn_product(args),
        "ABS" => unary_num(args, f64::abs),
        "SIGN" => unary_num(args, |x| if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 }),
        "INT" => unary_num(args, f64::floor),
        "TRUNC" => fn_trunc(args),
        "ROUND" => fn_round(args),
        "ROUNDUP" => fn_round_dir(args, true),
        "ROUNDDOWN" => fn_round_dir(args, false),
        "CEILING" => fn_ceiling(args),
        "FLOOR" => fn_floor(args),
        "MOD" => fn_mod(args),
        "QUOTIENT" => fn_quotient(args),
        "POWER" => fn_power(args),
        "SQRT" => fn_sqrt(args),
        "EXP" => unary_num(args, f64::exp),
        "LN" => fn_ln(args),
        "LOG" => fn_log(args),
        "LOG10" => fn_log10(args),
        "SIN" => unary_num(args, f64::sin),
        "COS" => unary_num(args, f64::cos),
        "TAN" => unary_num(args, f64::tan),
        "ASIN" => unary_num(args, f64::asin),
        "ACOS" => unary_num(args, f64::acos),
        "ATAN" => unary_num(args, f64::atan),
        "ATAN2" => binary_num(args, |x, y| y.atan2(x)),
        "PI" => Ok(CellValue::number(std::f64::consts::PI)),
        "DEGREES" => unary_num(args, f64::to_degrees),
        "RADIANS" => unary_num(args, f64::to_radians),
        "FACT" => fn_fact(args),
        "EVEN" => unary_num(args, |x| {
            if x == 0.0 { 0.0 } else { let a = (x.abs() / 2.0).ceil() * 2.0; if x < 0.0 { -a } else { a } }
        }),
        "ODD" => unary_num(args, |x| {
            if x == 0.0 {
                1.0
            } else {
                let mut a = x.abs().ceil();
                if a % 2.0 == 0.0 {
                    a += 1.0;
                }
                if x < 0.0 { -a } else { a }
            }
        }),
        "GCD" => fn_gcd(args),
        "LCM" => fn_lcm(args),
        "MIN" => fn_minmax(args, false),
        "MAX" => fn_minmax(args, true),
        "MEDIAN" => fn_median(args),
        "AVERAGE" => fn_average(args),
        "COUNT" => fn_count(args),
        "COUNTA" => Ok(CellValue::number(flatten_values(args).iter().filter(|v| !v.is_empty()).count() as f64)),
        "COUNTBLANK" => Ok(CellValue::number(flatten_values(args).iter().filter(|v| matches!(v, CellValue::Empty) || matches!(v, CellValue::Text(s) if s.is_empty())).count() as f64)),
        "COUNTIF" => fn_countif(args),
        "SUMIF" => fn_sumif(args),
        "AVERAGEIF" => fn_averageif(args),
        "STDEV.S" | "STDEV" => fn_stdev(args, false),
        "STDEV.P" => fn_stdev(args, true),
        "VAR.S" | "VAR" => fn_var(args, false),
        "VAR.P" => fn_var(args, true),
        "PERCENTILE.INC" | "PERCENTILE" => fn_percentile(args),
        "QUARTILE.INC" | "QUARTILE" => fn_quartile(args),
        "RANK.EQ" | "RANK" => fn_rank(args),
        "LARGE" => fn_large_small(args, true),
        "SMALL" => fn_large_small(args, false),
        "SUBTOTAL" => fn_subtotal(args),
        _ => return None,
    };
    Some(res.unwrap_or_else(CellValue::Error))
}

fn unary_num(args: &[CellValue], f: fn(f64) -> f64) -> Result<CellValue, CellError> {
    let x = as_number(args.first().ok_or(CellError::Value)?)?;
    Ok(CellValue::number(f(x)))
}

fn binary_num(args: &[CellValue], f: fn(f64, f64) -> f64) -> Result<CellValue, CellError> {
    if args.len() < 2 {
        return Err(CellError::Value);
    }
    let a = as_number(&args[0])?;
    let b = as_number(&args[1])?;
    Ok(CellValue::number(f(a, b)))
}

fn fn_sum(args: &[CellValue]) -> Result<CellValue, CellError> {
    let nums = collect_numbers(args, true)?;
    Ok(CellValue::number(nums.into_iter().sum()))
}

fn fn_product(args: &[CellValue]) -> Result<CellValue, CellError> {
    let nums = collect_numbers(args, true)?;
    if nums.is_empty() {
        return Ok(CellValue::Number(0.0));
    }
    Ok(CellValue::number(nums.into_iter().product()))
}

fn fn_trunc(args: &[CellValue]) -> Result<CellValue, CellError> {
    let x = as_number(args.first().ok_or(CellError::Value)?)?;
    let digits = if let Some(d) = args.get(1) { as_number(d)?.trunc() as i32 } else { 0 };
    let factor = 10_f64.powi(digits);
    Ok(CellValue::number((x * factor).trunc() / factor))
}

fn fn_power(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 {
        return Err(CellError::Value);
    }
    let a = as_number(&args[0])?;
    let b = as_number(&args[1])?;
    if a == 0.0 && b == 0.0 {
        return Err(CellError::Num);
    }
    Ok(CellValue::number(a.powf(b)))
}

fn fn_round(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let x = as_number(&args[0])?;
    let digits = as_number(&args[1])?.trunc() as i32;
    let factor = 10_f64.powi(digits);
    // Half away from zero parity with Excel 15-significant-digit precision.
    let scaled = round_to_15_sig_digits(x * factor)?;
    let r = if scaled >= 0.0 { (scaled + 0.5).floor() } else { (scaled - 0.5).ceil() };
    Ok(CellValue::number(round_to_15_sig_digits(r / factor)?))
}

fn fn_round_dir(args: &[CellValue], up: bool) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let x = as_number(&args[0])?;
    let digits = as_number(&args[1])?.trunc() as i32;
    let factor = 10_f64.powi(digits);
    let scaled = round_to_15_sig_digits(x * factor)?;
    let r = if up {
        if scaled >= 0.0 { scaled.ceil() } else { scaled.floor() }
    } else {
        scaled.trunc()
    };
    Ok(CellValue::number(round_to_15_sig_digits(r / factor)?))
}

fn fn_ceiling(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let n = as_number(&args[0])?;
    let sig = as_number(&args[1])?;
    if sig == 0.0 { return Ok(CellValue::Number(0.0)); }
    Ok(CellValue::number((n / sig).ceil() * sig))
}

fn fn_floor(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let n = as_number(&args[0])?;
    let sig = as_number(&args[1])?;
    if sig == 0.0 { return Err(CellError::Div0); }
    if n > 0.0 && sig < 0.0 { return Err(CellError::Num); }
    let ratio = round_to_15_sig_digits(n / sig)?;
    Ok(CellValue::number(round_to_15_sig_digits(ratio.floor() * sig)?))
}

fn fn_mod(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let n = as_number(&args[0])?;
    let d = as_number(&args[1])?;
    if d == 0.0 { return Err(CellError::Div0); }
    Ok(CellValue::number(n - d * (n / d).floor()))
}

fn fn_quotient(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let n = as_number(&args[0])?;
    let d = as_number(&args[1])?;
    if d == 0.0 { return Err(CellError::Div0); }
    Ok(CellValue::number((n / d).trunc()))
}

fn fn_sqrt(args: &[CellValue]) -> Result<CellValue, CellError> {
    let x = as_number(args.first().ok_or(CellError::Value)?)?;
    if x < 0.0 { return Err(CellError::Num); }
    Ok(CellValue::number(x.sqrt()))
}

fn fn_ln(args: &[CellValue]) -> Result<CellValue, CellError> {
    let x = as_number(args.first().ok_or(CellError::Value)?)?;
    if x <= 0.0 { return Err(CellError::Num); }
    Ok(CellValue::number(x.ln()))
}

fn fn_log10(args: &[CellValue]) -> Result<CellValue, CellError> {
    let x = as_number(args.first().ok_or(CellError::Value)?)?;
    if x <= 0.0 { return Err(CellError::Num); }
    Ok(CellValue::number(x.log10()))
}

fn fn_log(args: &[CellValue]) -> Result<CellValue, CellError> {
    let x = as_number(args.first().ok_or(CellError::Value)?)?;
    let base = if let Some(b) = args.get(1) { as_number(b)? } else { 10.0 };
    if x <= 0.0 || base <= 0.0 || (base - 1.0).abs() < 1e-15 { return Err(CellError::Num); }
    Ok(CellValue::number(x.log(base)))
}

fn fn_fact(args: &[CellValue]) -> Result<CellValue, CellError> {
    let n = as_number(args.first().ok_or(CellError::Value)?)?.trunc();
    if !(0.0..=170.0).contains(&n) { return Err(CellError::Num); }
    let mut acc = 1.0_f64;
    for i in 2..=(n as u64) {
        acc *= i as f64;
    }
    Ok(CellValue::number(acc))
}

fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a
}

fn fn_gcd(args: &[CellValue]) -> Result<CellValue, CellError> {
    let nums = collect_numbers(args, true)?;
    let mut acc = 0u64;
    for n in nums {
        if n < 0.0 { return Err(CellError::Num); }
        acc = gcd_u64(acc, n.trunc() as u64);
    }
    Ok(CellValue::number(acc as f64))
}

fn fn_lcm(args: &[CellValue]) -> Result<CellValue, CellError> {
    let nums = collect_numbers(args, true)?;
    if nums.is_empty() { return Ok(CellValue::Number(0.0)); }
    let mut acc = nums[0].trunc() as u64;
    if nums[0] < 0.0 { return Err(CellError::Num); }
    for &n in &nums[1..] {
        if n < 0.0 { return Err(CellError::Num); }
        let v = n.trunc() as u64;
        if acc == 0 || v == 0 { return Ok(CellValue::Number(0.0)); }
        acc = (acc / gcd_u64(acc, v)).saturating_mul(v);
    }
    Ok(CellValue::number(acc as f64))
}

fn fn_minmax(args: &[CellValue], is_max: bool) -> Result<CellValue, CellError> {
    let nums = collect_numbers(args, true)?;
    if nums.is_empty() { return Ok(CellValue::Number(0.0)); }
    let v = if is_max {
        nums.into_iter().fold(f64::NEG_INFINITY, f64::max)
    } else {
        nums.into_iter().fold(f64::INFINITY, f64::min)
    };
    Ok(CellValue::number(v))
}

fn fn_median(args: &[CellValue]) -> Result<CellValue, CellError> {
    let mut nums = collect_numbers(args, true)?;
    if nums.is_empty() { return Err(CellError::Num); }
    nums.sort_by(f64::total_cmp);
    let mid = nums.len() / 2;
    let res = if nums.len() % 2 == 1 {
        nums[mid]
    } else {
        (nums[mid - 1] + nums[mid]) / 2.0
    };
    Ok(CellValue::number(res))
}

fn fn_average(args: &[CellValue]) -> Result<CellValue, CellError> {
    let mut nums = Vec::new();
    for a in args {
        match a {
            CellValue::Error(e) => return Err(*e),
            CellValue::Number(n) => nums.push(normalize_number(*n)?),
            CellValue::Bool(b) => nums.push(if *b { 1.0 } else { 0.0 }),
            CellValue::Text(s) => {
                let n = s.trim().parse::<f64>().map_err(|_| CellError::Value)?;
                nums.push(normalize_number(n)?);
            }
            CellValue::Empty => {}
            CellValue::Image(_) => return Err(CellError::Value),
            CellValue::Array { values, .. } => {
                for item in values {
                    match item {
                        CellValue::Error(e) => return Err(*e),
                        CellValue::Number(n) => nums.push(normalize_number(*n)?),
                        _ => {}
                    }
                }
            }
        }
    }
    if nums.is_empty() { return Err(CellError::Div0); }
    let sum: f64 = nums.iter().sum();
    Ok(CellValue::number(sum / nums.len() as f64))
}

fn fn_count(args: &[CellValue]) -> Result<CellValue, CellError> {
    // COUNT counts numeric values (and direct booleans/numeric text) while
    // ignoring text, blanks, and errors contained inside referenced ranges.
    let mut count = 0usize;
    for a in args {
        match a {
            CellValue::Error(e) => return Err(*e),
            CellValue::Number(n) => {
                normalize_number(*n)?;
                count += 1;
            }
            CellValue::Bool(_) => count += 1,
            CellValue::Text(s)
                if s.trim().parse::<f64>().is_ok() => {
                    count += 1;
                }
            CellValue::Array { values, .. } => {
                for item in values {
                    if let CellValue::Number(n) = item {
                        normalize_number(*n)?;
                        count += 1;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(CellValue::number(count as f64))
}

fn fn_countif(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let items = flatten_values(&args[..1]);
    let cnt = items.iter().filter(|v| matches_criteria(v, &args[1])).count();
    Ok(CellValue::number(cnt as f64))
}

fn fn_sumif(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let range = flatten_values(&args[..1]);
    let sum_range = if let Some(sr) = args.get(2) {
        flatten_values(std::slice::from_ref(sr))
    } else {
        range.clone()
    };
    let mut sum = 0.0;
    for (i, v) in range.iter().enumerate() {
        if matches_criteria(v, &args[1])
            && let Some(CellValue::Number(n)) = sum_range.get(i) {
                sum += *n;
            }
    }
    Ok(CellValue::number(sum))
}

fn fn_averageif(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let range = flatten_values(&args[..1]);
    let avg_range = if let Some(ar) = args.get(2) {
        flatten_values(std::slice::from_ref(ar))
    } else {
        range.clone()
    };
    let mut sum = 0.0;
    let mut cnt = 0usize;
    for (i, v) in range.iter().enumerate() {
        if matches_criteria(v, &args[1])
            && let Some(CellValue::Number(n)) = avg_range.get(i) {
                sum += *n;
                cnt += 1;
            }
    }
    if cnt == 0 { return Err(CellError::Div0); }
    Ok(CellValue::number(sum / cnt as f64))
}

fn fn_var(args: &[CellValue], population: bool) -> Result<CellValue, CellError> {
    let nums = collect_numbers(args, true)?;
    let n = nums.len();
    if n == 0 || (!population && n < 2) { return Err(CellError::Div0); }
    let mean = nums.iter().sum::<f64>() / n as f64;
    let ss: f64 = nums.iter().map(|x| (x - mean).powi(2)).sum();
    let denom = if population { n as f64 } else { (n - 1) as f64 };
    Ok(CellValue::number(ss / denom))
}

fn fn_stdev(args: &[CellValue], population: bool) -> Result<CellValue, CellError> {
    match fn_var(args, population)? {
        CellValue::Number(v) => Ok(CellValue::number(v.sqrt())),
        other => Ok(other),
    }
}

fn fn_percentile(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let mut nums = collect_numbers(&args[..1], true)?;
    if nums.is_empty() { return Err(CellError::Num); }
    let k = as_number(&args[1])?;
    if !(0.0..=1.0).contains(&k) { return Err(CellError::Num); }
    nums.sort_by(f64::total_cmp);
    let idx = k * (nums.len() - 1) as f64;
    let lo = idx.floor() as usize;
    let hi = idx.ceil() as usize;
    let frac = idx - lo as f64;
    Ok(CellValue::number(nums[lo] + frac * (nums[hi] - nums[lo])))
}

fn fn_quartile(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let q = as_number(&args[1])?.trunc() as i32;
    if !(0..=4).contains(&q) { return Err(CellError::Num); }
    fn_percentile(&[args[0].clone(), CellValue::Number(q as f64 * 0.25)])
}

fn fn_rank(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let target = as_number(&args[0])?;
    let mut nums = collect_numbers(&args[1..2], false)?;
    let asc = args.get(2).and_then(|v| as_number(v).ok()).unwrap_or(0.0) != 0.0;
    if asc {
        nums.sort_by(f64::total_cmp);
    } else {
        nums.sort_by(|a, b| b.total_cmp(a));
    }
    let pos = nums.iter().position(|x| (*x - target).abs() <= 1e-12).ok_or(CellError::Na)?;
    Ok(CellValue::number((pos + 1) as f64))
}

fn fn_large_small(args: &[CellValue], is_large: bool) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let mut nums = collect_numbers(&args[..1], false)?;
    let k = as_number(&args[1])?.trunc() as usize;
    if k == 0 || k > nums.len() { return Err(CellError::Num); }
    if is_large {
        nums.sort_by(|a, b| b.total_cmp(a));
    } else {
        nums.sort_by(f64::total_cmp);
    }
    Ok(CellValue::number(nums[k - 1]))
}

fn fn_subtotal(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let code = as_number(&args[0])?.trunc() as i32;
    let base = if (101..=111).contains(&code) { code - 100 } else { code };
    let rest = &args[1..];
    match base {
        1 => fn_average(rest),
        2 => fn_count(rest),
        3 => Ok(CellValue::number(flatten_values(rest).iter().filter(|v| !v.is_empty()).count() as f64)),
        4 => fn_minmax(rest, true),
        5 => fn_minmax(rest, false),
        6 => fn_product(rest),
        7 => fn_stdev(rest, false),
        8 => fn_stdev(rest, true),
        9 => fn_sum(rest),
        10 => fn_var(rest, false),
        11 => fn_var(rest, true),
        _ => Err(CellError::Value),
    }
}
