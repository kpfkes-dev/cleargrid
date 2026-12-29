#![forbid(unsafe_code)]

use engine_core::{CellError, CellValue};

use crate::helpers::{as_number, as_text};

pub fn dispatch(name: &str, args: &[CellValue]) -> Option<CellValue> {
    dispatch_with_date_system(name, args, false)
}

pub fn dispatch_with_date_system(
    name: &str,
    args: &[CellValue],
    date_1904: bool,
) -> Option<CellValue> {
    let res = match name {
        // Date/Time (1900 date system preserving legacy slot 60 = 1900-02-29)
        "DATE" => fn_date(args, date_1904),
        "YEAR" => fn_ymd_part(args, 0, date_1904),
        "MONTH" => fn_ymd_part(args, 1, date_1904),
        "DAY" => fn_ymd_part(args, 2, date_1904),
        "TIME" => fn_time(args),
        "HOUR" => fn_hms_part(args, 0),
        "MINUTE" => fn_hms_part(args, 1),
        "SECOND" => fn_hms_part(args, 2),
        "DAYS" => fn_days(args),
        "EOMONTH" => fn_eomonth(args, date_1904),
        "EDATE" => fn_edate(args, date_1904),
        "WEEKDAY" => fn_weekday(args, date_1904),
        "ISOWEEKNUM" => fn_isoweeknum(args, date_1904),

        // Financial
        "PV" => fn_pv(args),
        "FV" => fn_fv(args),
        "PMT" => fn_pmt(args),
        "NPER" => fn_nper(args),
        "NPV" => fn_npv(args),
        "IRR" => fn_irr(args),
        "SLN" => fn_sln(args),
        "DDB" => fn_ddb(args),

        // Bitwise / Engineering
        "BITAND" => fn_bitop(args, |a, b| a & b),
        "BITOR" => fn_bitop(args, |a, b| a | b),
        "BITXOR" => fn_bitop(args, |a, b| a ^ b),
        "BITLSHIFT" => fn_bitshift(args, true),
        "BITRSHIFT" => fn_bitshift(args, false),
        "DEC2BIN" => fn_dec2base(args, 2),
        "DEC2HEX" => fn_dec2base(args, 16),
        "BIN2DEC" => fn_base2dec(args, 2),
        "HEX2DEC" => fn_base2dec(args, 16),
        "CONVERT" => fn_convert(args),
        _ => return None,
    };
    Some(res.unwrap_or_else(CellValue::Error))
}

fn is_leap_gregorian(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0)
}

pub(crate) fn days_in_month_gregorian(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_gregorian(y) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Howard Hinnant civil-from-days algorithm (days since 1970-01-01).
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let d = d as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    (y as i32, m as u32, d as u32)
}

/// Offset in days between the 1900 and 1904 Excel date systems.
pub(crate) const DATE_1904_OFFSET: i64 = 1462;

/// Converts civil (y, m, d) to the active workbook date system serial.
/// In the 1900 system this preserves legacy slot 60 = 1900-02-29.
pub(crate) fn civil_to_serial_1900(
    mut y: i32,
    mut m: i32,
    d: i32,
    date_1904: bool,
) -> Result<i64, CellError> {
    if (0..1900).contains(&y) {
        y += 1900;
    }
    while m < 1 {
        m += 12;
        y -= 1;
    }
    while m > 12 {
        m -= 12;
        y += 1;
    }
    let serial_1900 = if y == 1900 && m == 2 && d == 29 {
        60
    } else {
        let epoch = days_from_civil(1899, 12, 31);
        let target = days_from_civil(y, m as u32, 1) + (d as i64 - 1);
        let mut serial = target - epoch;
        if serial >= 60 {
            serial += 1;
        }
        serial
    };
    let serial = if date_1904 {
        serial_1900 - DATE_1904_OFFSET
    } else {
        serial_1900
    };
    if serial < 0 {
        return Err(CellError::Num);
    }
    Ok(serial)
}

pub(crate) fn serial_1900_to_civil(
    serial: i64,
    date_1904: bool,
) -> Result<(i32, u32, u32), CellError> {
    if serial < 0 {
        return Err(CellError::Num);
    }
    let serial_1900 = if date_1904 {
        serial + DATE_1904_OFFSET
    } else {
        serial
    };
    if serial_1900 == 0 {
        return Ok((1900, 1, 0));
    }
    if serial_1900 == 60 {
        return Ok((1900, 2, 29));
    }
    let adj = if serial_1900 > 60 { serial_1900 - 1 } else { serial_1900 };
    let epoch = days_from_civil(1899, 12, 31);
    Ok(civil_from_days(epoch + adj))
}

/// Excel 1900 max date serial (9999-12-31 = 2,958,465).
const MAX_DATE_SERIAL_1900: i64 = 2_958_465;

fn fn_date(args: &[CellValue], date_1904: bool) -> Result<CellValue, CellError> {
    if args.len() < 3 { return Err(CellError::Value); }
    let y_f = as_number(&args[0])?.trunc();
    let m_f = as_number(&args[1])?.trunc();
    let d_f = as_number(&args[2])?.trunc();
    if !(0.0..10_000.0).contains(&y_f) || m_f.abs() > 1_000_000.0 || d_f.abs() > 10_000_000.0 {
        return Err(CellError::Num);
    }
    let serial = civil_to_serial_1900(y_f as i32, m_f as i32, d_f as i32, date_1904)?;
    let serial_1900 = if date_1904 { serial + DATE_1904_OFFSET } else { serial };
    if serial_1900 > MAX_DATE_SERIAL_1900 {
        return Err(CellError::Num);
    }
    Ok(CellValue::number(serial as f64))
}

fn fn_ymd_part(args: &[CellValue], part: u8, date_1904: bool) -> Result<CellValue, CellError> {
    let serial = as_number(args.first().ok_or(CellError::Value)?)?.floor() as i64;
    let (y, m, d) = serial_1900_to_civil(serial, date_1904)?;
    Ok(CellValue::number(match part {
        0 => y as f64,
        1 => m as f64,
        _ => d as f64,
    }))
}

fn fn_time(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 { return Err(CellError::Value); }
    let h = as_number(&args[0])?.trunc();
    let m = as_number(&args[1])?.trunc();
    let s = as_number(&args[2])?.trunc();
    let total = h * 3600.0 + m * 60.0 + s;
    if total < 0.0 { return Err(CellError::Num); }
    Ok(CellValue::number((total % 86400.0) / 86400.0))
}

fn fn_hms_part(args: &[CellValue], part: u8) -> Result<CellValue, CellError> {
    let serial = as_number(args.first().ok_or(CellError::Value)?)?;
    if serial < 0.0 { return Err(CellError::Num); }
    let secs = (serial.fract() * 86400.0).round() as u32 % 86400;
    Ok(CellValue::number(match part {
        0 => (secs / 3600) as f64,
        1 => ((secs % 3600) / 60) as f64,
        _ => (secs % 60) as f64,
    }))
}

fn fn_days(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    Ok(CellValue::number(as_number(&args[0])? - as_number(&args[1])?))
}

fn fn_eomonth(args: &[CellValue], date_1904: bool) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let serial = as_number(&args[0])?.floor() as i64;
    let months = as_number(&args[1])?.trunc() as i32;
    let (mut y, m, _) = serial_1900_to_civil(serial, date_1904)?;
    let mut tm = m as i32 + months;
    while tm < 1 { tm += 12; y -= 1; }
    while tm > 12 { tm -= 12; y += 1; }
    let d = days_in_month_gregorian(y, tm as u32) as i32;
    Ok(CellValue::number(civil_to_serial_1900(y, tm, d, date_1904)? as f64))
}

fn fn_edate(args: &[CellValue], date_1904: bool) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let serial = as_number(&args[0])?.floor() as i64;
    let months = as_number(&args[1])?.trunc() as i32;
    let (mut y, m, d) = serial_1900_to_civil(serial, date_1904)?;
    let mut tm = m as i32 + months;
    while tm < 1 { tm += 12; y -= 1; }
    while tm > 12 { tm -= 12; y += 1; }
    let max_d = days_in_month_gregorian(y, tm as u32);
    Ok(CellValue::number(civil_to_serial_1900(y, tm, d.min(max_d) as i32, date_1904)? as f64))
}

fn fn_weekday(args: &[CellValue], date_1904: bool) -> Result<CellValue, CellError> {
    let serial = as_number(args.first().ok_or(CellError::Value)?)?.floor() as i64;
    if serial < 0 {
        return Err(CellError::Num);
    }
    let serial_1900 = if date_1904 {
        serial + DATE_1904_OFFSET
    } else {
        serial
    };
    let return_type = args.get(1).map_or(Ok(1), |v| as_number(v).map(|n| n.trunc() as i32))?;
    // Exact Excel 1900 serial weekday convention (Lotus 1900-02-29 bug):
    // serial 0 (1900-01-00) = Sat (dow_sun0=6), serial 1 (1900-01-01) = Sun (dow_sun0=0),
    // serial 60 (1900-02-29) = Wed (dow_sun0=3), serial 61 (1900-03-01) = Thu (dow_sun0=4).
    let dow_sun0 = (serial_1900 + 6).rem_euclid(7);
    let val = match return_type {
        1 => dow_sun0 + 1,
        2 => ((dow_sun0 + 6) % 7) + 1,
        3 => (dow_sun0 + 6) % 7,
        _ => return Err(CellError::Num),
    };
    Ok(CellValue::number(val as f64))
}

fn fn_isoweeknum(args: &[CellValue], date_1904: bool) -> Result<CellValue, CellError> {
    let serial = as_number(args.first().ok_or(CellError::Value)?)?.floor() as i64;
    let (y, m, d) = serial_1900_to_civil(serial, date_1904)?;
    let days = days_from_civil(y, m, d);
    let iso_dow = ((days + 3).rem_euclid(7)) + 1; // Mon=1..Sun=7
    let thursday = days + (4 - iso_dow);
    let (ty, _, _) = civil_from_days(thursday);
    let jan1 = days_from_civil(ty, 1, 1);
    let week = (thursday - jan1) / 7 + 1;
    Ok(CellValue::number(week as f64))
}

fn fn_pmt(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 { return Err(CellError::Value); }
    let rate = as_number(&args[0])?;
    let nper = as_number(&args[1])?;
    let pv = as_number(&args[2])?;
    let fv = args.get(3).map_or(Ok(0.0), as_number)?;
    let typ = args.get(4).map_or(Ok(0.0), as_number)?;
    if nper == 0.0 { return Err(CellError::Num); }
    let pmt = if rate == 0.0 {
        -(pv + fv) / nper
    } else {
        let factor = (1.0 + rate).powf(nper);
        -(rate * (fv + pv * factor)) / ((1.0 + rate * typ) * (factor - 1.0))
    };
    Ok(CellValue::number(pmt))
}

fn fn_pv(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 { return Err(CellError::Value); }
    let rate = as_number(&args[0])?;
    let nper = as_number(&args[1])?;
    let pmt = as_number(&args[2])?;
    let fv = args.get(3).map_or(Ok(0.0), as_number)?;
    let typ = args.get(4).map_or(Ok(0.0), as_number)?;
    let pv = if rate == 0.0 {
        -fv - pmt * nper
    } else {
        let factor = (1.0 + rate).powf(nper);
        -(fv + pmt * (1.0 + rate * typ) * (factor - 1.0) / rate) / factor
    };
    Ok(CellValue::number(pv))
}

fn fn_fv(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 { return Err(CellError::Value); }
    let rate = as_number(&args[0])?;
    let nper = as_number(&args[1])?;
    let pmt = as_number(&args[2])?;
    let pv = args.get(3).map_or(Ok(0.0), as_number)?;
    let typ = args.get(4).map_or(Ok(0.0), as_number)?;
    let fv = if rate == 0.0 {
        -pv - pmt * nper
    } else {
        let factor = (1.0 + rate).powf(nper);
        -pv * factor - pmt * (1.0 + rate * typ) * (factor - 1.0) / rate
    };
    Ok(CellValue::number(fv))
}

fn fn_nper(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 { return Err(CellError::Value); }
    let rate = as_number(&args[0])?;
    let pmt = as_number(&args[1])?;
    let pv = as_number(&args[2])?;
    let fv = args.get(3).map_or(Ok(0.0), as_number)?;
    let typ = args.get(4).map_or(Ok(0.0), as_number)?;
    if rate == 0.0 {
        if pmt == 0.0 { return Err(CellError::Div0); }
        return Ok(CellValue::number(-(pv + fv) / pmt));
    }
    let z = pmt * (1.0 + rate * typ) / rate;
    let ratio = (-fv + z) / (pv + z);
    if ratio <= 0.0 { return Err(CellError::Num); }
    Ok(CellValue::number(ratio.ln() / (1.0 + rate).ln()))
}

fn fn_npv(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let rate = as_number(&args[0])?;
    let flows = crate::helpers::collect_numbers(&args[1..], false)?;
    let mut sum = 0.0;
    for (i, cf) in flows.into_iter().enumerate() {
        sum += cf / (1.0 + rate).powi((i + 1) as i32);
    }
    Ok(CellValue::number(sum))
}

fn fn_irr(args: &[CellValue]) -> Result<CellValue, CellError> {
    let flows = crate::helpers::collect_numbers(&args[..1], false)?;
    let mut rate = args.get(1).map_or(Ok(0.1), as_number)?;
    for _ in 0..100 {
        let mut f = 0.0;
        let mut df = 0.0;
        for (i, &cf) in flows.iter().enumerate() {
            let t = i as f64;
            let denom = (1.0 + rate).powf(t);
            f += cf / denom;
            df -= t * cf / ((1.0 + rate) * denom);
        }
        if df.abs() < 1e-15 { break; }
        let next = rate - f / df;
        if (next - rate).abs() < 1e-10 {
            return Ok(CellValue::number(next));
        }
        rate = next;
    }
    Err(CellError::Num)
}

fn fn_sln(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 { return Err(CellError::Value); }
    let cost = as_number(&args[0])?;
    let salvage = as_number(&args[1])?;
    let life = as_number(&args[2])?;
    if life == 0.0 { return Err(CellError::Div0); }
    Ok(CellValue::number((cost - salvage) / life))
}

fn fn_ddb(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 4 { return Err(CellError::Value); }
    let cost = as_number(&args[0])?;
    let salvage = as_number(&args[1])?;
    let life = as_number(&args[2])?;
    let period = as_number(&args[3])?;
    let factor = args.get(4).map_or(Ok(2.0), as_number)?;
    if cost < 0.0 || salvage < 0.0 || life <= 0.0 || period <= 0.0 || period > life || factor <= 0.0 {
        return Err(CellError::Num);
    }
    let mut total_dep = 0.0;
    let mut dep = 0.0;
    let rate = (factor / life).min(1.0);
    for _ in 1..=(period.ceil() as usize) {
        dep = ((cost - total_dep) * rate).min((cost - salvage - total_dep).max(0.0));
        total_dep += dep;
    }
    Ok(CellValue::number(dep))
}

fn fn_bitop(args: &[CellValue], op: fn(u64, u64) -> u64) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let a = as_number(&args[0])?;
    let b = as_number(&args[1])?;
    if a < 0.0 || b < 0.0 || a > 281_474_976_710_655.0 || b > 281_474_976_710_655.0 {
        return Err(CellError::Num);
    }
    Ok(CellValue::number(op(a.trunc() as u64, b.trunc() as u64) as f64))
}

fn fn_bitshift(args: &[CellValue], left: bool) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let n = as_number(&args[0])?;
    let shift = as_number(&args[1])?.trunc() as i32;
    if n < 0.0 || shift.abs() > 53 { return Err(CellError::Num); }
    let v = n.trunc() as u64;
    let res = if left {
        if shift >= 0 { v.checked_shl(shift as u32) } else { v.checked_shr((-shift) as u32) }
    } else if shift >= 0 {
        v.checked_shr(shift as u32)
    } else {
        v.checked_shl((-shift) as u32)
    }.unwrap_or(0);
    Ok(CellValue::number(res as f64))
}

fn fn_dec2base(args: &[CellValue], radix: u32) -> Result<CellValue, CellError> {
    let raw = as_number(args.first().ok_or(CellError::Value)?)?.trunc();
    if radix == 2 {
        if !(-512.0..=511.0).contains(&raw) {
            return Err(CellError::Num);
        }
        let n = raw as i64;
        if n < 0 {
            return Ok(CellValue::Text(format!("{:010b}", n & 0x3FF)));
        }
        let s = format!("{n:b}");
        if let Some(p) = args.get(1) {
            let pf = as_number(p)?.trunc();
            if !(1.0..=10.0).contains(&pf) {
                return Err(CellError::Num);
            }
            let places = pf as usize;
            if places < s.len() {
                return Err(CellError::Num);
            }
            return Ok(CellValue::Text(format!("{s:0>places$}")));
        }
        return Ok(CellValue::Text(s));
    }
    if radix == 16 && !(-549_755_813_888.0..=549_755_813_887.0).contains(&raw) {
        return Err(CellError::Num);
    }
    let n = raw as i64;
    if n < 0 {
        if radix == 16 {
            return Ok(CellValue::Text(format!("{:010X}", n & 0xFF_FFFF_FFFF)));
        }
        return Err(CellError::Num);
    }
    let s = if radix == 16 { format!("{n:X}") } else { format!("{n:b}") };
    if let Some(p) = args.get(1) {
        let pf = as_number(p)?.trunc();
        if !(1.0..=10.0).contains(&pf) {
            return Err(CellError::Num);
        }
        let places = pf as usize;
        if places < s.len() { return Err(CellError::Num); }
        Ok(CellValue::Text(format!("{s:0>places$}")))
    } else {
        Ok(CellValue::Text(s))
    }
}

fn fn_base2dec(args: &[CellValue], radix: u32) -> Result<CellValue, CellError> {
    let s = as_text(args.first().ok_or(CellError::Value)?)?;
    let v = i64::from_str_radix(s.trim(), radix).map_err(|_| CellError::Num)?;
    Ok(CellValue::number(v as f64))
}

fn fn_convert(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 { return Err(CellError::Value); }
    let n = as_number(&args[0])?;
    let from = as_text(&args[1])?;
    let to = as_text(&args[2])?;
    let meters = |u: &str| match u {
        "m" => Some(1.0),
        "km" => Some(1000.0),
        "cm" => Some(0.01),
        "mm" => Some(0.001),
        "in" => Some(0.0254),
        "ft" => Some(0.3048),
        "mi" => Some(1609.344),
        _ => None,
    };
    let grams = |u: &str| match u {
        "g" => Some(1.0),
        "kg" => Some(1000.0),
        "lbm" => Some(453.59237),
        "ozm" => Some(28.349523125),
        _ => None,
    };
    if let (Some(f), Some(t)) = (meters(&from), meters(&to)) {
        return Ok(CellValue::number(n * f / t));
    }
    if let (Some(f), Some(t)) = (grams(&from), grams(&to)) {
        return Ok(CellValue::number(n * f / t));
    }
    match (from.as_str(), to.as_str()) {
        ("C", "F") => Ok(CellValue::number(n * 9.0 / 5.0 + 32.0)),
        ("F", "C") => Ok(CellValue::number((n - 32.0) * 5.0 / 9.0)),
        ("C", "K") => Ok(CellValue::number(n + 273.15)),
        ("K", "C") => Ok(CellValue::number(n - 273.15)),
        _ => Err(CellError::Na),
    }
}
