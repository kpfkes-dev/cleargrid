#![forbid(unsafe_code)]

//! Fourth extended ECMA-376 function pack: BESSELY/BESSELK, full IM* complex suite,
//! BIN2*/OCT2*/DEC2*/HEX2*, matrix ops, bond/coupon financial suite, date/time, and info/text.

use std::f64::consts::PI;

use engine_core::{CellError, CellValue};

use crate::helpers::{as_bool, as_number, as_text, collect_numbers, first_error};

pub fn dispatch(name: &str, args: &[CellValue]) -> Option<CellValue> {
    dispatch_with_date_system(name, args, false)
}

pub fn dispatch_with_date_system(
    name: &str,
    args: &[CellValue],
    date_1904: bool,
) -> Option<CellValue> {
    if name == "AGGREGATE" {
        return Some(eval_aggregate(args));
    }
    if let Some(e) = first_error(args)
        && !matches!(name, "ISFORMULA" | "ISREF" | "ISOMITTED") {
            return Some(CellValue::Error(e));
        }
    let res = match name {
        // --- Bessel Y & K ---
        "BESSELY" => two_num_res(args, |x, n| {
            let ni = n.floor() as i64;
            if x <= 0.0 || ni < 0 { Err(CellError::Num) } else { Ok(bessel_y(ni as u32, x)) }
        }),
        "BESSELK" => two_num_res(args, |x, n| {
            let ni = n.floor() as i64;
            if x <= 0.0 || ni < 0 { Err(CellError::Num) } else { Ok(bessel_k(ni as u32, x)) }
        }),

        // --- Full Complex IM* suite ---
        "IMDIV" => bin_complex(args, |(a, b, s), (c, d, _)| {
            let denom = c * c + d * d;
            if denom == 0.0 { Err(CellError::Num) } else { Ok(((a * c + b * d) / denom, (b * c - a * d) / denom, s)) }
        }),
        "IMPOWER" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let (re, im, s) = match parse_c(Some(&args[0])) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let p = match as_number(&args[1]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let r = (re * re + im * im).sqrt();
            if r == 0.0 {
                return Some(if p > 0.0 { CellValue::Text("0".into()) } else { CellValue::Error(CellError::Num) });
            }
            let theta = im.atan2(re);
            let rp = r.powf(p);
            CellValue::Text(fmt_c(rp * (p * theta).cos(), rp * (p * theta).sin(), &s))
        }
        "IMSQRT" => un_complex(args, |(re, im, s)| {
            let r = (re * re + im * im).sqrt();
            let theta = im.atan2(re);
            let sr = r.sqrt();
            Ok((sr * (theta * 0.5).cos(), sr * (theta * 0.5).sin(), s))
        }),
        "IMEXP" => un_complex(args, |(re, im, s)| {
            let e = re.exp();
            Ok((e * im.cos(), e * im.sin(), s))
        }),
        "IMLN" => un_complex(args, |(re, im, s)| {
            let r = (re * re + im * im).sqrt();
            if r == 0.0 { Err(CellError::Num) } else { Ok((r.ln(), im.atan2(re), s)) }
        }),
        "IMLOG10" => un_complex(args, |(re, im, s)| {
            let r = (re * re + im * im).sqrt();
            if r == 0.0 { Err(CellError::Num) } else {
                let k = std::f64::consts::LOG10_E;
                Ok((r.ln() * k, im.atan2(re) * k, s))
            }
        }),
        "IMLOG2" => un_complex(args, |(re, im, s)| {
            let r = (re * re + im * im).sqrt();
            if r == 0.0 { Err(CellError::Num) } else {
                let k = std::f64::consts::LOG2_E;
                Ok((r.ln() * k, im.atan2(re) * k, s))
            }
        }),
        "IMSIN" => un_complex(args, |(a, b, s)| Ok((a.sin() * b.cosh(), a.cos() * b.sinh(), s))),
        "IMCOS" => un_complex(args, |(a, b, s)| Ok((a.cos() * b.cosh(), -a.sin() * b.sinh(), s))),
        "IMTAN" => un_complex(args, |(a, b, s)| {
            let (sr, si) = (a.sin() * b.cosh(), a.cos() * b.sinh());
            let (cr, ci) = (a.cos() * b.cosh(), -a.sin() * b.sinh());
            let d = cr * cr + ci * ci;
            if d == 0.0 { Err(CellError::Num) } else { Ok(((sr * cr + si * ci) / d, (si * cr - sr * ci) / d, s)) }
        }),
        "IMSEC" => un_complex(args, |(a, b, s)| {
            let (cr, ci) = (a.cos() * b.cosh(), -a.sin() * b.sinh());
            let d = cr * cr + ci * ci;
            if d == 0.0 { Err(CellError::Num) } else { Ok((cr / d, -ci / d, s)) }
        }),
        "IMCSC" => un_complex(args, |(a, b, s)| {
            let (sr, si) = (a.sin() * b.cosh(), a.cos() * b.sinh());
            let d = sr * sr + si * si;
            if d == 0.0 { Err(CellError::Num) } else { Ok((sr / d, -si / d, s)) }
        }),
        "IMCOT" => un_complex(args, |(a, b, s)| {
            let (sr, si) = (a.sin() * b.cosh(), a.cos() * b.sinh());
            let (cr, ci) = (a.cos() * b.cosh(), -a.sin() * b.sinh());
            let d = sr * sr + si * si;
            if d == 0.0 { Err(CellError::Num) } else { Ok(((cr * sr + ci * si) / d, (ci * sr - cr * si) / d, s)) }
        }),
        "IMSINH" => un_complex(args, |(a, b, s)| Ok((a.sinh() * b.cos(), a.cosh() * b.sin(), s))),
        "IMCOSH" => un_complex(args, |(a, b, s)| Ok((a.cosh() * b.cos(), a.sinh() * b.sin(), s))),
        "IMSECH" => un_complex(args, |(a, b, s)| {
            let (cr, ci) = (a.cosh() * b.cos(), a.sinh() * b.sin());
            let d = cr * cr + ci * ci;
            if d == 0.0 { Err(CellError::Num) } else { Ok((cr / d, -ci / d, s)) }
        }),
        "IMCSCH" => un_complex(args, |(a, b, s)| {
            let (sr, si) = (a.sinh() * b.cos(), a.cosh() * b.sin());
            let d = sr * sr + si * si;
            if d == 0.0 { Err(CellError::Num) } else { Ok((sr / d, -si / d, s)) }
        }),

        // --- Base Conversions ---
        "BIN2OCT" => convert_base(args, 2, 8),
        "BIN2HEX" => convert_base(args, 2, 16),
        "OCT2BIN" => convert_base(args, 8, 2),
        "OCT2DEC" => parse_base_to_dec(args, 8),
        "OCT2HEX" => convert_base(args, 8, 16),
        "DEC2OCT" => dec_to_base(args, 8),
        "HEX2BIN" => convert_base(args, 16, 2),
        "HEX2OCT" => convert_base(args, 16, 8),

        // --- Matrix & Math ---
        "MUNIT" => {
            let n = match args.first().map(as_number) { Some(Ok(v)) => v.floor() as isize, _ => return Some(CellValue::Error(CellError::Value)) };
            if !(1..=100).contains(&n) { return Some(CellValue::Error(CellError::Value)); }
            let n = n as usize;
            let mut vals = vec![CellValue::Number(0.0); n * n];
            for i in 0..n { vals[i * n + i] = CellValue::Number(1.0); }
            CellValue::Array { rows: n, cols: n, values: vals }
        }
        "MDETERM" => eval_mdeterm(args),
        "MMULT" => eval_mmult(args),
        "MINVERSE" => eval_minverse(args),
        "CEILING.MATH" | "CEILING.PRECISE" | "ISO.CEILING" => eval_ceil_floor(args, true),
        "FLOOR.MATH" | "FLOOR.PRECISE" => eval_ceil_floor(args, false),
        "COMBIN" => two_num_res(args, |n, k| {
            let (ni, ki) = (n.floor() as i64, k.floor() as i64);
            if ni < 0 || ki < 0 || ki > ni { return Err(CellError::Num); }
            Ok((ln_gamma(ni as f64 + 1.0) - ln_gamma(ki as f64 + 1.0) - ln_gamma((ni - ki) as f64 + 1.0)).exp().round())
        }),
        "SUMPRODUCT" => eval_sumproduct(args),
        "AGGREGATE" => eval_aggregate(args),

        // --- Financial Bond / Coupon / Depreciation / Cashflow ---
        "ACCRINT" => eval_accrint(args, date_1904),
        "ACCRINTM" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let (issue, settle, rate) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2])) {
                (Ok(a), Ok(b), Ok(c)) => (a, b, c),
                _ => return Some(CellValue::Error(CellError::Value)),
            };
            let par = args.get(3).and_then(|v| as_number(v).ok()).unwrap_or(1000.0);
            let basis = args.get(4).and_then(|v| as_number(v).ok()).unwrap_or(0.0) as i32;
            if settle <= issue || rate <= 0.0 || par <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            match year_frac(issue, settle, basis, date_1904) {
                Ok(yf) => CellValue::number(par * rate * yf),
                Err(e) => CellValue::Error(e),
            }
        }
        "DISC" => {
            if args.len() < 4 { return Some(CellValue::Error(CellError::Value)); }
            let (s, m, pr, red) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2]), as_number(&args[3])) {
                (Ok(a), Ok(b), Ok(c), Ok(d)) => (a, b, c, d),
                _ => return Some(CellValue::Error(CellError::Value)),
            };
            let basis = args.get(4).and_then(|v| as_number(v).ok()).unwrap_or(0.0) as i32;
            let yf = match year_frac(s, m, basis, date_1904) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            if yf <= 0.0 || pr <= 0.0 || red <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            CellValue::number((red - pr) / red / yf)
        }
        "INTRATE" => {
            if args.len() < 4 { return Some(CellValue::Error(CellError::Value)); }
            let (s, m, inv, red) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2]), as_number(&args[3])) {
                (Ok(a), Ok(b), Ok(c), Ok(d)) => (a, b, c, d),
                _ => return Some(CellValue::Error(CellError::Value)),
            };
            let basis = args.get(4).and_then(|v| as_number(v).ok()).unwrap_or(0.0) as i32;
            let yf = match year_frac(s, m, basis, date_1904) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            if yf <= 0.0 || inv <= 0.0 || red <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            CellValue::number((red - inv) / inv / yf)
        }
        "RECEIVED" => {
            if args.len() < 4 { return Some(CellValue::Error(CellError::Value)); }
            let (s, m, inv, disc) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2]), as_number(&args[3])) {
                (Ok(a), Ok(b), Ok(c), Ok(d)) => (a, b, c, d),
                _ => return Some(CellValue::Error(CellError::Value)),
            };
            let basis = args.get(4).and_then(|v| as_number(v).ok()).unwrap_or(0.0) as i32;
            let yf = match year_frac(s, m, basis, date_1904) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let d = 1.0 - disc * yf;
            if d <= 0.0 || inv <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            CellValue::number(inv / d)
        }
        "PRICEDISC" => {
            if args.len() < 4 { return Some(CellValue::Error(CellError::Value)); }
            let (s, m, disc, red) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2]), as_number(&args[3])) {
                (Ok(a), Ok(b), Ok(c), Ok(d)) => (a, b, c, d),
                _ => return Some(CellValue::Error(CellError::Value)),
            };
            let basis = args.get(4).and_then(|v| as_number(v).ok()).unwrap_or(0.0) as i32;
            if m <= s || disc <= 0.0 || red <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            match year_frac(s, m, basis, date_1904) {
                Ok(yf) => CellValue::number(red * (1.0 - disc * yf)),
                Err(e) => CellValue::Error(e),
            }
        }
        "YIELDDISC" => {
            if args.len() < 4 { return Some(CellValue::Error(CellError::Value)); }
            let (s, m, pr, red) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2]), as_number(&args[3])) {
                (Ok(a), Ok(b), Ok(c), Ok(d)) => (a, b, c, d),
                _ => return Some(CellValue::Error(CellError::Value)),
            };
            let basis = args.get(4).and_then(|v| as_number(v).ok()).unwrap_or(0.0) as i32;
            let yf = match year_frac(s, m, basis, date_1904) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            if yf <= 0.0 || pr <= 0.0 || red <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            CellValue::number(((red - pr) / pr) / yf)
        }
        "PRICEMAT" => {
            if args.len() < 5 { return Some(CellValue::Error(CellError::Value)); }
            let (s, m, i, rate, yld) = match num5(args) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let basis = args.get(5).and_then(|v| as_number(v).ok()).unwrap_or(0.0) as i32;
            let dim = match year_frac(i, m, basis, date_1904) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let dsm = match year_frac(s, m, basis, date_1904) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let a = match year_frac(i, s, basis, date_1904) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let denom = 1.0 + dsm * yld;
            if denom <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            CellValue::number((100.0 + dim * rate * 100.0) / denom - a * rate * 100.0)
        }
        "YIELDMAT" => {
            if args.len() < 5 { return Some(CellValue::Error(CellError::Value)); }
            let (s, m, i, rate, pr) = match num5(args) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let basis = args.get(5).and_then(|v| as_number(v).ok()).unwrap_or(0.0) as i32;
            let dim = match year_frac(i, m, basis, date_1904) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let dsm = match year_frac(s, m, basis, date_1904) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let a = match year_frac(i, s, basis, date_1904) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let denom = (pr / 100.0 + a * rate) * dsm;
            if denom <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            CellValue::number(((1.0 + dim * rate) - (pr / 100.0 + a * rate)) / denom)
        }
        "TBILLEQ" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let (s, m, disc) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2])) {
                (Ok(a), Ok(b), Ok(c)) => (a, b, c),
                _ => return Some(CellValue::Error(CellError::Value)),
            };
            let dsm = m - s;
            if dsm <= 0.0 || dsm > 365.0 || disc <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            let denom = 360.0 - disc * dsm;
            if denom <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            CellValue::number(365.0 * disc / denom)
        }
        "PRICE" => eval_bond_price(args, date_1904),
        "YIELD" => eval_bond_yield(args, date_1904),
        "ODDFPRICE" => eval_oddf_price(args, date_1904),
        "ODDFYIELD" => eval_oddf_yield(args, date_1904),
        "ODDLPRICE" => eval_oddl_price(args, date_1904),
        "ODDLYIELD" => eval_oddl_yield(args, date_1904),
        "DURATION" => eval_duration(args, false, date_1904),
        "MDURATION" => eval_duration(args, true, date_1904),
        "COUPNUM" => eval_coup(args, CoupOp::Num, date_1904),
        "COUPDAYS" => eval_coup(args, CoupOp::Days, date_1904),
        "COUPDAYBS" => eval_coup(args, CoupOp::DayBs, date_1904),
        "COUPDAYSNC" => eval_coup(args, CoupOp::DaysNc, date_1904),
        "COUPNCD" => eval_coup(args, CoupOp::Ncd, date_1904),
        "COUPPCD" => eval_coup(args, CoupOp::Pcd, date_1904),
        "AMORLINC" | "AMORDEGRC" => eval_amor(args, name == "AMORDEGRC", date_1904),
        "CUMIPMT" => eval_cum_pmt(args, true),
        "CUMPRINC" => eval_cum_pmt(args, false),
        "IPMT" => eval_ipmt_ppmt(args, true),
        "PPMT" => eval_ipmt_ppmt(args, false),
        "RATE" => eval_rate(args),
        "VDB" => eval_vdb(args),
        "XNPV" => eval_xnpv(args),
        "XIRR" => eval_xirr(args),

        // --- Date / Time ---
        "YEARFRAC" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let s = match as_number(&args[0]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let e = match as_number(&args[1]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let basis = args.get(2).and_then(|v| as_number(v).ok()).unwrap_or(0.0) as i32;
            match year_frac(s, e, basis, date_1904) {
                Ok(yf) => CellValue::number(yf.abs()),
                Err(err) => CellValue::Error(err),
            }
        }
        "DAYS360" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let s = match as_number(&args[0]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let e = match as_number(&args[1]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let euro = args.get(2).and_then(|v| as_bool(v).ok()).unwrap_or(false);
            match days360_exact(s, e, euro, date_1904) {
                Ok(n) => CellValue::number(n),
                Err(err) => CellValue::Error(err),
            }
        }
        "DATEDIF" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let s = match as_number(&args[0]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let e = match as_number(&args[1]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let unit = as_text(&args[2]).unwrap_or_default().to_ascii_uppercase();
            if s > e { return Some(CellValue::Error(CellError::Num)); }
            let si = s.floor() as i64;
            let ei = e.floor() as i64;
            let (y1, m1, d1) = match crate::date_fin_eng::serial_1900_to_civil(si, date_1904) { Ok(t) => t, Err(err) => return Some(CellValue::Error(err)) };
            let (y2, m2, d2) = match crate::date_fin_eng::serial_1900_to_civil(ei, date_1904) { Ok(t) => t, Err(err) => return Some(CellValue::Error(err)) };
            let v = match unit.as_str() {
                "D" => (ei - si) as f64,
                "Y" => {
                    let mut years = y2 - y1;
                    if (m2, d2) < (m1, d1) { years -= 1; }
                    years.max(0) as f64
                }
                "M" => {
                    let mut months = (y2 - y1) * 12 + (m2 as i32 - m1 as i32);
                    if d2 < d1 { months -= 1; }
                    months.max(0) as f64
                }
                "YM" => {
                    let mut months = m2 as i32 - m1 as i32;
                    if d2 < d1 { months -= 1; }
                    months.rem_euclid(12) as f64
                }
                "MD" => {
                    if d2 >= d1 {
                        (d2 - d1) as f64
                    } else {
                        let (py, pm) = if m2 == 1 { (y2 - 1, 12) } else { (y2, m2 - 1) };
                        let dim = crate::date_fin_eng::days_in_month_gregorian(py, pm);
                        (dim - d1.min(dim) + d2) as f64
                    }
                }
                "YD" => {
                    let mut anniv_y = y2;
                    let max_d = crate::date_fin_eng::days_in_month_gregorian(anniv_y, m1);
                    let mut anniv = crate::date_fin_eng::civil_to_serial_1900(anniv_y, m1 as i32, d1.min(max_d) as i32, date_1904).unwrap_or(ei);
                    if anniv > ei {
                        anniv_y -= 1;
                        let md = crate::date_fin_eng::days_in_month_gregorian(anniv_y, m1);
                        anniv = crate::date_fin_eng::civil_to_serial_1900(anniv_y, m1 as i32, d1.min(md) as i32, date_1904).unwrap_or(si);
                    }
                    (ei - anniv) as f64
                }
                _ => return Some(CellValue::Error(CellError::Num)),
            };
            CellValue::number(v)
        }
        "WEEKNUM" => {
            let serial = match args.first().map(as_number) { Some(Ok(v)) => v.floor() as i64, _ => return Some(CellValue::Error(CellError::Value)) };
            let ret = args.get(1).and_then(|v| as_number(v).ok()).unwrap_or(1.0) as i32;
            let (y, _, _) = match crate::date_fin_eng::serial_1900_to_civil(serial, date_1904) { Ok(t) => t, Err(e) => return Some(CellValue::Error(e)) };
            let jan1 = match crate::date_fin_eng::civil_to_serial_1900(y, 1, 1, date_1904) { Ok(s) => s, Err(e) => return Some(CellValue::Error(e)) };
            // Excel serial 1 = 1900-01-01 (Monday=1..Sunday=7 via ((d+5)%7)+1)
            let week_start_mon = match ret {
                1 | 17 => 7, // Sunday
                2 | 11 => 1, // Monday
                12 => 2, 13 => 3, 14 => 4, 15 => 5, 16 => 6,
                _ => 7,
            };
            let jan1_wd = ((jan1 + 5).rem_euclid(7) + 1) as i32; // Mon=1..Sun=7
            let offset = (jan1_wd - week_start_mon).rem_euclid(7) as i64;
            let week = (serial - jan1 + offset) / 7 + 1;
            CellValue::number(week as f64)
        }
        "NETWORKDAYS" => eval_networkdays(args, false, date_1904),
        "NETWORKDAYS.INTL" => eval_networkdays(args, true, date_1904),
        "WORKDAY" => eval_workday(args, false, date_1904),
        "WORKDAY.INTL" => eval_workday(args, true, date_1904),
        "DATEVALUE" => {
            let s = match args.first().map(as_text) { Some(Ok(v)) => v, _ => return Some(CellValue::Error(CellError::Value)) };
            match parse_iso_date_serial(&s, date_1904) {
                Some(n) => CellValue::number(n),
                None => CellValue::Error(CellError::Value),
            }
        }
        "TIMEVALUE" => {
            let s = match args.first().map(as_text) { Some(Ok(v)) => v, _ => return Some(CellValue::Error(CellError::Value)) };
            let parts: Vec<&str> = s.trim().split(':').collect();
            if parts.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let h = parts[0].parse::<f64>().unwrap_or(-1.0);
            let m = parts[1].parse::<f64>().unwrap_or(-1.0);
            let sec = parts.get(2).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0);
            if h < 0.0 || m < 0.0 || sec < 0.0 { return Some(CellValue::Error(CellError::Value)); }
            CellValue::number((h * 3600.0 + m * 60.0 + sec) / 86_400.0)
        }
        "NOW" => {
            if crate::helpers::is_deterministic_mode() {
                let mut s = 46_380.5;
                if date_1904 {
                    s -= crate::date_fin_eng::DATE_1904_OFFSET as f64;
                }
                CellValue::number(s)
            } else {
                CellValue::number(current_excel_serial(true, date_1904))
            }
        }
        "TODAY" => {
            if crate::helpers::is_deterministic_mode() {
                let mut s = 46_380.0;
                if date_1904 {
                    s -= crate::date_fin_eng::DATE_1904_OFFSET as f64;
                }
                CellValue::number(s)
            } else {
                CellValue::number(current_excel_serial(false, date_1904))
            }
        }
        "RAND" => {
            if crate::helpers::is_deterministic_mode() {
                CellValue::number(0.5)
            } else {
                CellValue::number(next_rand_f64())
            }
        }
        "RANDBETWEEN" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let lo = match as_number(&args[0]) { Ok(v) => v.ceil(), Err(e) => return Some(CellValue::Error(e)) };
            let hi = match as_number(&args[1]) { Ok(v) => v.floor(), Err(e) => return Some(CellValue::Error(e)) };
            if lo > hi {
                CellValue::Error(CellError::Num)
            } else if crate::helpers::is_deterministic_mode() {
                CellValue::number(((lo + hi) * 0.5).floor())
            } else {
                let u = next_rand_f64();
                CellValue::number((lo + (u * (hi - lo + 1.0)).floor()).min(hi))
            }
        }
        "RANDARRAY" => {
            let r_f = match args.first() {
                None | Some(CellValue::Empty) => 1.0,
                Some(v) => match as_number(v) {
                    Ok(n) => n,
                    Err(e) => return Some(CellValue::Error(e)),
                },
            };
            let c_f = match args.get(1) {
                None | Some(CellValue::Empty) => 1.0,
                Some(v) => match as_number(v) {
                    Ok(n) => n,
                    Err(e) => return Some(CellValue::Error(e)),
                },
            };
            if !r_f.is_finite() || !c_f.is_finite() || r_f < 1.0 || c_f < 1.0 {
                return Some(CellValue::Error(CellError::Value));
            }
            let rt = r_f.trunc();
            let ct = c_f.trunc();
            if rt > calc_graph::MAX_ARRAY_CELLS as f64 || ct > calc_graph::MAX_ARRAY_CELLS as f64 {
                return Some(CellValue::Error(CellError::Num));
            }
            let r = rt as usize;
            let c = ct as usize;
            let total = match r.checked_mul(c) {
                Some(n) if n <= calc_graph::MAX_ARRAY_CELLS => n,
                _ => return Some(CellValue::Error(CellError::Num)),
            };
            let min = args.get(2).and_then(|v| as_number(v).ok()).unwrap_or(0.0);
            let max = args.get(3).and_then(|v| as_number(v).ok()).unwrap_or(1.0);
            let whole = args.get(4).and_then(|v| as_bool(v).ok()).unwrap_or(false);
            if min > max {
                CellValue::Error(CellError::Value)
            } else if crate::helpers::is_deterministic_mode() {
                let mid = if whole { ((min + max) * 0.5).floor() } else { (min + max) * 0.5 };
                CellValue::Array { rows: r, cols: c, values: vec![CellValue::number(mid); total] }
            } else {
                let mut values = Vec::with_capacity(total);
                for _ in 0..total {
                    let u = next_rand_f64();
                    let v = if whole {
                        (min + (u * (max - min + 1.0)).floor()).min(max)
                    } else {
                        min + u * (max - min)
                    };
                    values.push(CellValue::number(v));
                }
                CellValue::Array { rows: r, cols: c, values }
            }
        }

        // --- Text / Info / Compatibility ---
        "TEXT" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let v = match as_number(&args[0]) { Ok(n) => n, Err(e) => return Some(CellValue::Error(e)) };
            let fmt = match as_text(&args[1]) { Ok(s) => s, Err(e) => return Some(CellValue::Error(e)) };
            let formatted = formatting_print_review::format_value_with_date_system(
                &CellValue::number(v),
                &fmt,
                date_1904,
            );
            CellValue::Text(formatted.text)
        }
        "NUMBERVALUE" => {
            let s = match args.first().map(as_text) { Some(Ok(v)) => v, _ => return Some(CellValue::Error(CellError::Value)) };
            let dec = args.get(1).and_then(|v| as_text(v).ok()).unwrap_or_else(|| ".".into());
            let grp = args.get(2).and_then(|v| as_text(v).ok()).unwrap_or_else(|| ",".into());
            let cleaned = s.replace(&grp, "").replace(&dec, ".").trim().to_owned();
            match cleaned.parse::<f64>() {
                Ok(n) => CellValue::number(n),
                Err(_) => CellValue::Error(CellError::Value),
            }
        }
        "LEFTB" | "RIGHTB" | "MIDB" | "LENB" | "FINDB" | "SEARCHB" | "REPLACEB" => eval_byte_text(name, args),
        "ASC" | "JIS" | "DBCS" | "BAHTTEXT" => match args.first().map(as_text) {
            Some(Ok(s)) => CellValue::Text(s),
            _ => CellValue::Error(CellError::Value),
        },
        "SHEET" => CellValue::number(1.0),
        "SHEETS" => CellValue::number(1.0),
        "FORMULATEXT" => CellValue::Error(CellError::Na),
        "ISFORMULA" | "ISREF" => CellValue::Bool(false),
        "ISOMITTED" => CellValue::Bool(matches!(args.first(), None | Some(CellValue::Empty))),
        "ISODD" => match args.first().map(as_number) {
            Some(Ok(n)) if n.is_finite() => CellValue::Bool(n.trunc().rem_euclid(2.0) == 1.0),
            Some(Ok(_)) => CellValue::Error(CellError::Num),
            _ => CellValue::Error(CellError::Value),
        },
        "ISEVEN" => match args.first().map(as_number) {
            Some(Ok(n)) if n.is_finite() => CellValue::Bool(n.trunc().rem_euclid(2.0) == 0.0),
            Some(Ok(_)) => CellValue::Error(CellError::Num),
            _ => CellValue::Error(CellError::Value),
        },
        "INFO" => CellValue::Text("ClearGrid".into()),
        "CELL" => CellValue::Text(String::new()),
        _ => return None,
    };
    Some(res)
}

fn two_num_res<F: Fn(f64, f64) -> Result<f64, CellError>>(args: &[CellValue], f: F) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    match (as_number(&args[0]), as_number(&args[1])) {
        (Ok(a), Ok(b)) => match f(a, b) {
            Ok(v) => CellValue::number(v),
            Err(e) => CellValue::Error(e),
        },
        (Err(e), _) | (_, Err(e)) => CellValue::Error(e),
    }
}

fn num5(args: &[CellValue]) -> Result<(f64, f64, f64, f64, f64), CellError> {
    Ok((
        as_number(&args[0])?, as_number(&args[1])?, as_number(&args[2])?,
        as_number(&args[3])?, as_number(&args[4])?,
    ))
}

fn parse_c(arg: Option<&CellValue>) -> Result<(f64, f64, String), CellError> {
    let v = arg.ok_or(CellError::Value)?;
    if let CellValue::Number(n) = v { return Ok((*n, 0.0, "i".into())); }
    let s = as_text(v)?.trim().to_owned();
    let suffix = if s.ends_with('j') { "j" } else if s.ends_with('i') { "i" } else {
        return s.parse::<f64>().map(|r| (r, 0.0, "i".into())).map_err(|_| CellError::Num);
    };
    let core = &s[..s.len() - 1];
    if core.is_empty() || core == "+" { return Ok((0.0, 1.0, suffix.into())); }
    if core == "-" { return Ok((0.0, -1.0, suffix.into())); }
    let b = core.as_bytes();
    let mut split = None;
    for i in 1..b.len() {
        if (b[i] == b'+' || b[i] == b'-') && !matches!(b[i - 1], b'e' | b'E') {
            split = Some(i);
        }
    }
    if let Some(idx) = split {
        let re = core[..idx].parse::<f64>().map_err(|_| CellError::Num)?;
        let im_s = &core[idx..];
        let im = match im_s { "+" => 1.0, "-" => -1.0, _ => im_s.parse::<f64>().map_err(|_| CellError::Num)? };
        Ok((re, im, suffix.into()))
    } else {
        Ok((0.0, core.parse::<f64>().map_err(|_| CellError::Num)?, suffix.into()))
    }
}

fn fmt_c(re: f64, im: f64, s: &str) -> String {
    let re = if re.abs() < 1e-12 { 0.0 } else { re };
    let im = if im.abs() < 1e-12 { 0.0 } else { im };
    let f = |v: f64| {
        let r = v.round();
        if (v - r).abs() < 1e-12 && v.abs() < 1e15 {
            format!("{}", r as i64)
        } else {
            format!("{v}")
        }
    };
    if im == 0.0 { return f(re); }
    let ims = if (im - 1.0).abs() < 1e-12 { s.to_owned() } else if (im + 1.0).abs() < 1e-12 { format!("-{s}") } else { format!("{}{s}", f(im)) };
    if re == 0.0 { ims } else if im > 0.0 { format!("{}+{ims}", f(re)) } else { format!("{}{ims}", f(re)) }
}

fn un_complex<F: Fn((f64, f64, String)) -> Result<(f64, f64, String), CellError>>(args: &[CellValue], f: F) -> CellValue {
    match parse_c(args.first()).and_then(f) {
        Ok((r, i, s)) => CellValue::Text(fmt_c(r, i, &s)),
        Err(e) => CellValue::Error(e),
    }
}

fn bin_complex<F: Fn((f64, f64, String), (f64, f64, String)) -> Result<(f64, f64, String), CellError>>(args: &[CellValue], f: F) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    match (parse_c(Some(&args[0])), parse_c(Some(&args[1]))) {
        (Ok(a), Ok(b)) => match f(a, b) {
            Ok((r, i, s)) => CellValue::Text(fmt_c(r, i, &s)),
            Err(e) => CellValue::Error(e),
        },
        (Err(e), _) | (_, Err(e)) => CellValue::Error(e),
    }
}

fn convert_base(args: &[CellValue], from_r: u32, to_r: u32) -> CellValue {
    let s = match args.first().map(as_text) { Some(Ok(v)) => v, _ => return CellValue::Error(CellError::Value) };
    let Ok(n) = i64::from_str_radix(s.trim(), from_r) else { return CellValue::Error(CellError::Num); };
    let places = args.get(1).and_then(|v| as_number(v).ok()).map(|v| v.floor() as usize);
    let mut out = format_radix(n.unsigned_abs(), to_r);
    if let Some(p) = places {
        while out.len() < p { out.insert(0, '0'); }
    }
    CellValue::Text(out)
}

fn parse_base_to_dec(args: &[CellValue], from_r: u32) -> CellValue {
    let s = match args.first().map(as_text) { Some(Ok(v)) => v, _ => return CellValue::Error(CellError::Value) };
    match i64::from_str_radix(s.trim(), from_r) {
        Ok(n) => CellValue::number(n as f64),
        Err(_) => CellValue::Error(CellError::Num),
    }
}

fn dec_to_base(args: &[CellValue], to_r: u32) -> CellValue {
    let n = match args.first().map(as_number) { Some(Ok(v)) => v.floor() as i64, _ => return CellValue::Error(CellError::Value) };
    let places = args.get(1).and_then(|v| as_number(v).ok()).map(|v| v.floor() as usize);
    let mut out = format_radix(n.unsigned_abs(), to_r);
    if let Some(p) = places {
        while out.len() < p { out.insert(0, '0'); }
    }
    CellValue::Text(out)
}

fn format_radix(mut n: u64, radix: u32) -> String {
    const DIGITS: &[u8] = b"0123456789ABCDEF";
    if n == 0 { return "0".into(); }
    let mut buf = Vec::new();
    while n > 0 {
        buf.push(DIGITS[(n % u64::from(radix)) as usize]);
        n /= u64::from(radix);
    }
    buf.reverse();
    String::from_utf8(buf).unwrap_or_default()
}

fn ln_gamma(x: f64) -> f64 {
    const C: [f64; 6] = [
        76.180_091_729_471_46, -86.505_320_329_416_77, 24.014_098_240_830_91,
        -1.231_739_572_450_155, 0.001_208_650_973_866_179, -0.000_005_395_239_384_953,
    ];
    let mut y = x;
    let mut tmp = x + 5.5;
    tmp -= (x + 0.5) * tmp.ln();
    let mut ser = 1.000_000_000_190_015;
    for c in C { y += 1.0; ser += c / y; }
    -tmp + (2.506_628_274_631_000_5 * ser / x).ln()
}

fn bessel_y(n: u32, x: f64) -> f64 {
    // Non-integer order limit via finite difference of J_nu(x).
    let eps = 1e-6;
    let nu = n as f64 + eps;
    let j_pos = bessel_j_real(nu, x);
    let j_neg = bessel_j_real(-nu, x);
    (j_pos * (nu * PI).cos() - j_neg) / (nu * PI).sin()
}

fn bessel_k(n: u32, x: f64) -> f64 {
    let eps = 1e-6;
    let nu = n as f64 + eps;
    let i_pos = bessel_i_real(nu, x);
    let i_neg = bessel_i_real(-nu, x);
    (PI * 0.5) * (i_neg - i_pos) / (nu * PI).sin()
}

fn bessel_j_real(nu: f64, x: f64) -> f64 {
    let half = 0.5 * x;
    let mut sum = 0.0;
    for k in 0..45 {
        let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
        let g = k as f64 + nu + 1.0;
        let term = if g <= 0.0 && g.fract() == 0.0 {
            0.0
        } else {
            let gamma_v = gamma_signed(g);
            sign * half.powf(2.0 * k as f64 + nu) / (ln_gamma(k as f64 + 1.0).exp() * gamma_v)
        };
        sum += term;
        if term.abs() < 1e-14 * sum.abs().max(1.0) && k > 5 { break; }
    }
    sum
}

fn bessel_i_real(nu: f64, x: f64) -> f64 {
    let half = 0.5 * x;
    let mut sum = 0.0;
    for k in 0..45 {
        let g = k as f64 + nu + 1.0;
        let term = half.powf(2.0 * k as f64 + nu) / (ln_gamma(k as f64 + 1.0).exp() * gamma_signed(g));
        sum += term;
        if term.abs() < 1e-14 * sum.abs().max(1.0) && k > 5 { break; }
    }
    sum
}

fn gamma_signed(x: f64) -> f64 {
    if x > 0.0 {
        ln_gamma(x).exp()
    } else {
        PI / ((PI * x).sin() * ln_gamma(1.0 - x).exp())
    }
}

fn eval_ceil_floor(args: &[CellValue], is_ceil: bool) -> CellValue {
    let Some(v) = args.first() else { return CellValue::Error(CellError::Value); };
    let x = match as_number(v) { Ok(n) => n, Err(e) => return CellValue::Error(e) };
    let sig = args.get(1).and_then(|a| as_number(a).ok()).unwrap_or(1.0).abs();
    if sig == 0.0 { return CellValue::number(0.0); }
    let mode = args.get(2).and_then(|a| as_number(a).ok()).unwrap_or(0.0);
    let r = if is_ceil {
        if x < 0.0 && mode != 0.0 {
            (x / sig).floor() * sig
        } else {
            (x / sig).ceil() * sig
        }
    } else if x < 0.0 && mode != 0.0 {
        (x / sig).ceil() * sig
    } else {
        (x / sig).floor() * sig
    };
    CellValue::number(r)
}

fn eval_sumproduct(args: &[CellValue]) -> CellValue {
    if args.is_empty() { return CellValue::Error(CellError::Value); }
    let mut mats = Vec::with_capacity(args.len());
    for a in args {
        match collect_numbers(std::slice::from_ref(a), false) {
            Ok(v) => mats.push(v),
            Err(e) => return CellValue::Error(e),
        }
    }
    let len = mats[0].len();
    if mats.iter().any(|m| m.len() != len) { return CellValue::Error(CellError::Value); }
    let mut total = 0.0;
    for i in 0..len {
        let mut prod = 1.0;
        for m in &mats { prod *= m[i]; }
        total += prod;
    }
    CellValue::number(total)
}

fn parse_weekend_mask(arg: Option<&CellValue>) -> Result<[bool; 7], CellError> {
    // Indexed Mon=0 .. Sun=6; `true` means weekend (non-working day).
    match arg {
        None | Some(CellValue::Empty) => Ok([false, false, false, false, false, true, true]),
        Some(CellValue::Text(s)) => {
            let trimmed = s.trim();
            if trimmed.len() != 7 || !trimmed.bytes().all(|b| b == b'0' || b == b'1') {
                return Err(CellError::Value);
            }
            if trimmed == "1111111" {
                return Err(CellError::Value);
            }
            let mut mask = [false; 7];
            for (i, b) in trimmed.bytes().enumerate() {
                mask[i] = b == b'1';
            }
            Ok(mask)
        }
        Some(v) => {
            let code = as_number(v)?.trunc() as i32;
            let mask = match code {
                1 => [false, false, false, false, false, true, true],   // Sat, Sun
                2 => [true, false, false, false, false, false, true],   // Sun, Mon
                3 => [true, true, false, false, false, false, false],   // Mon, Tue
                4 => [false, true, true, false, false, false, false],   // Tue, Wed
                5 => [false, false, true, true, false, false, false],   // Wed, Thu
                6 => [false, false, false, true, true, false, false],   // Thu, Fri
                7 => [false, false, false, false, true, true, false],   // Fri, Sat
                11 => [false, false, false, false, false, false, true], // Sun
                12 => [true, false, false, false, false, false, false], // Mon
                13 => [false, true, false, false, false, false, false], // Tue
                14 => [false, false, true, false, false, false, false], // Wed
                15 => [false, false, false, true, false, false, false], // Thu
                16 => [false, false, false, false, true, false, false], // Fri
                17 => [false, false, false, false, false, true, false], // Sat
                _ => return Err(CellError::Num),
            };
            Ok(mask)
        }
    }
}

const MAX_EXCEL_SERIAL_1900: i128 = 2_958_465;

fn max_excel_serial(date_1904: bool) -> i128 {
    if date_1904 {
        MAX_EXCEL_SERIAL_1900 - i128::from(crate::date_fin_eng::DATE_1904_OFFSET)
    } else {
        MAX_EXCEL_SERIAL_1900
    }
}

fn parse_serial_checked(v: &CellValue, date_1904: bool) -> Result<i64, CellError> {
    let f = as_number(v)?;
    if !f.is_finite() {
        return Err(CellError::Num);
    }
    let floored = f.floor();
    let max_serial = max_excel_serial(date_1904);
    if floored < 0.0 || floored > max_serial as f64 {
        return Err(CellError::Num);
    }
    Ok(floored as i64)
}

fn collect_holidays(
    arg: Option<&CellValue>,
    date_1904: bool,
) -> Result<std::collections::BTreeSet<i64>, CellError> {
    let mut set = std::collections::BTreeSet::new();
    let Some(a) = arg else { return Ok(set); };
    match a {
        CellValue::Empty => {}
        CellValue::Error(e) => return Err(*e),
        CellValue::Array { values, .. } => {
            for v in values {
                match v {
                    CellValue::Empty => {}
                    CellValue::Error(e) => return Err(*e),
                    other => {
                        set.insert(parse_serial_checked(other, date_1904)?);
                    }
                }
            }
        }
        other => {
            set.insert(parse_serial_checked(other, date_1904)?);
        }
    }
    Ok(set)
}

fn weekday_mon0(serial: i64, date_1904: bool) -> Result<usize, CellError> {
    let d1900 = if date_1904 {
        serial
            .checked_add(crate::date_fin_eng::DATE_1904_OFFSET)
            .ok_or(CellError::Num)?
    } else {
        serial
    };
    // Excel serial 1 = 1900-01-01 (Sunday in Excel's 1900-leap-adjusted weekday? Check:
    // serial 61 = 1900-03-01 Thu: (61+5)%7 = 3 -> Thu=3 (Mon=0..Sun=6)!
    // Check 41709 = 2014-03-11 Tue: (41709+5)%7 = 41714%7 = 1 -> Tue=1 (Mon=0..Sun=6)!
    Ok(d1900.checked_add(5).ok_or(CellError::Num)?.rem_euclid(7) as usize)
}

fn eval_networkdays(args: &[CellValue], intl: bool, date_1904: bool) -> CellValue {
    if args.len() < 2 {
        return CellValue::Error(CellError::Value);
    }
    let s = match parse_serial_checked(&args[0], date_1904) {
        Ok(v) => v,
        Err(e) => return CellValue::Error(e),
    };
    let e = match parse_serial_checked(&args[1], date_1904) {
        Ok(v) => v,
        Err(e) => return CellValue::Error(e),
    };
    let (weekend_mask, holidays) = if intl {
        let mask = match parse_weekend_mask(args.get(2)) {
            Ok(m) => m,
            Err(err) => return CellValue::Error(err),
        };
        let hol = match collect_holidays(args.get(3), date_1904) {
            Ok(h) => h,
            Err(err) => return CellValue::Error(err),
        };
        (mask, hol)
    } else {
        let hol = match collect_holidays(args.get(2), date_1904) {
            Ok(h) => h,
            Err(err) => return CellValue::Error(err),
        };
        ([false, false, false, false, false, true, true], hol)
    };
    let sign = if e >= s { 1.0 } else { -1.0 };
    let (lo, hi) = if e >= s { (s, e) } else { (e, s) };
    let mut days = 0i64;
    for d in lo..=hi {
        let wd = match weekday_mon0(d, date_1904) {
            Ok(w) => w,
            Err(err) => return CellValue::Error(err),
        };
        if !weekend_mask[wd] && !holidays.contains(&d) {
            days += 1;
        }
    }
    CellValue::number(sign * days as f64)
}

fn count_non_weekend_in_direction(
    start: i64,
    end: i64,
    step: i64,
    weekend_mask: &[bool; 7],
    work_per_week: i128,
    date_1904: bool,
) -> Result<i128, CellError> {
    let delta = (i128::from(end) - i128::from(start)).abs();
    let full_weeks = delta / 7;
    let rem = delta % 7;
    let mut count = full_weeks * work_per_week;
    let start_wd = weekday_mon0(start, date_1904)? as i64;
    for k in 1..=rem {
        let wd = (start_wd + step * (k as i64)).rem_euclid(7) as usize;
        if !weekend_mask[wd] {
            count += 1;
        }
    }
    Ok(count)
}

fn advance_workdays_no_holidays(
    start: i64,
    n: i128,
    step: i64,
    weekend_mask: &[bool; 7],
    work_per_week: i128,
    date_1904: bool,
) -> Option<i128> {
    let full_weeks = (n - 1) / work_per_week;
    let mut rem = n - full_weeks * work_per_week;
    let mut cur = i128::from(start).checked_add(i128::from(step).checked_mul(full_weeks.checked_mul(7)?)?)?;
    let start_wd = weekday_mon0(start, date_1904).ok()? as i64;
    let mut offset = 0i64;
    while rem > 0 {
        offset += step;
        let wd = (start_wd + offset).rem_euclid(7) as usize;
        if !weekend_mask[wd] {
            rem -= 1;
        }
    }
    cur = cur.checked_add(i128::from(offset))?;
    Some(cur)
}

fn eval_workday(args: &[CellValue], intl: bool, date_1904: bool) -> CellValue {
    // Excel valid serial date range: 1900-01-01..=9999-12-31 (1904: shifted by -1462).
    let max_serial = max_excel_serial(date_1904);

    if args.len() < 2 {
        return CellValue::Error(CellError::Value);
    }
    let start_serial = match parse_serial_checked(&args[0], date_1904) {
        Ok(v) => v,
        Err(e) => return CellValue::Error(e),
    };
    let days_f = match as_number(&args[1]) {
        Ok(v) if v.is_finite() => v.trunc(),
        Ok(_) => return CellValue::Error(CellError::Num),
        Err(e) => return CellValue::Error(e),
    };
    if days_f.abs() > max_serial as f64 {
        return CellValue::Error(CellError::Num);
    }
    let days = days_f as i64;
    let (weekend_mask, holidays) = if intl {
        let mask = match parse_weekend_mask(args.get(2)) {
            Ok(m) => m,
            Err(err) => return CellValue::Error(err),
        };
        let hol = match collect_holidays(args.get(3), date_1904) {
            Ok(h) => h,
            Err(err) => return CellValue::Error(err),
        };
        (mask, hol)
    } else {
        let hol = match collect_holidays(args.get(2), date_1904) {
            Ok(h) => h,
            Err(err) => return CellValue::Error(err),
        };
        ([false, false, false, false, false, true, true], hol)
    };
    let work_per_week = weekend_mask.iter().filter(|&&w| !w).count() as i128;
    if work_per_week == 0 {
        return CellValue::Error(CellError::Value);
    }
    if days == 0 {
        return CellValue::number(start_serial as f64);
    }
    let step = if days > 0 { 1i64 } else { -1i64 };
    let target = i128::from(days).abs();

    // Quick lower-bound overflow check before inspecting holidays.
    let min_cal_days = ((target - 1) / work_per_week) * 7 + 1;
    let min_end = i128::from(start_serial) + i128::from(step) * min_cal_days;
    if min_end < 0 || min_end > max_serial {
        return CellValue::Error(CellError::Num);
    }

    let mut relevant: Vec<i64> = Vec::new();
    for h in holidays {
        let in_dir = if step > 0 {
            h > start_serial
        } else {
            h < start_serial
        };
        if !in_dir {
            continue;
        }
        let wd = match weekday_mon0(h, date_1904) {
            Ok(w) => w,
            Err(err) => return CellValue::Error(err),
        };
        if !weekend_mask[wd] {
            relevant.push(h);
        }
    }
    if step > 0 {
        relevant.sort_unstable();
    } else {
        relevant.sort_unstable_by(|a, b| b.cmp(a));
    }
    relevant.dedup();

    let mut needed = target;
    for (skipped, h) in relevant.into_iter().enumerate() {
        let nw = match count_non_weekend_in_direction(
            start_serial,
            h,
            step,
            &weekend_mask,
            work_per_week,
            date_1904,
        ) {
            Ok(c) => c,
            Err(err) => return CellValue::Error(err),
        };
        if nw - 1 - (skipped as i128) >= target {
            break;
        }
        needed += 1;
    }

    let Some(cur) = advance_workdays_no_holidays(
        start_serial,
        needed,
        step,
        &weekend_mask,
        work_per_week,
        date_1904,
    ) else {
        return CellValue::Error(CellError::Num);
    };
    if cur < 0 || cur > max_serial {
        return CellValue::Error(CellError::Num);
    }
    CellValue::number(cur as f64)
}

fn eval_aggregate(args: &[CellValue]) -> CellValue {
    if args.len() < 3 {
        return CellValue::Error(CellError::Value);
    }
    let fn_num = match as_number(&args[0]) {
        Ok(v) => v.trunc() as i32,
        Err(e) => return CellValue::Error(e),
    };
    if !(1..=19).contains(&fn_num) {
        return CellValue::Error(CellError::Value);
    }
    let options = match as_number(&args[1]) {
        Ok(v) => v.trunc() as i32,
        Err(e) => return CellValue::Error(e),
    };
    if !(0..=7).contains(&options) {
        return CellValue::Error(CellError::Value);
    }
    let ignore_errors = matches!(options, 2 | 3 | 6 | 7);
    let needs_k = (14..=19).contains(&fn_num);
    if needs_k && args.len() < 4 {
        return CellValue::Error(CellError::Value);
    }
    let (data_args, k_arg) = if needs_k {
        (&args[2..args.len() - 1], Some(&args[args.len() - 1]))
    } else {
        (&args[2..], None)
    };

    let mut nums = Vec::new();
    let mut non_empty = 0usize;
    for a in data_args {
        match a {
            CellValue::Array { values, .. } => {
                for v in values {
                    match v {
                        CellValue::Error(e) => {
                            if !ignore_errors {
                                return CellValue::Error(*e);
                            }
                        }
                        CellValue::Empty => {}
                        CellValue::Number(n) => {
                            nums.push(*n);
                            non_empty += 1;
                        }
                        _ => {
                            non_empty += 1;
                        }
                    }
                }
            }
            CellValue::Error(e) => {
                if !ignore_errors {
                    return CellValue::Error(*e);
                }
            }
            CellValue::Empty => {}
            CellValue::Number(n) => {
                nums.push(*n);
                non_empty += 1;
            }
            other => {
                non_empty += 1;
                if let Ok(n) = as_number(other) {
                    nums.push(n);
                }
            }
        }
    }

    let get_k = || match k_arg {
        Some(ka) => as_number(ka),
        None => Err(CellError::Value),
    };

    match fn_num {
        1 => {
            if nums.is_empty() {
                CellValue::Error(CellError::Div0)
            } else {
                CellValue::number(nums.iter().sum::<f64>() / nums.len() as f64)
            }
        }
        2 => CellValue::number(nums.len() as f64),
        3 => CellValue::number(non_empty as f64),
        4 => {
            if nums.is_empty() {
                CellValue::number(0.0)
            } else {
                CellValue::number(nums.iter().copied().fold(f64::NEG_INFINITY, f64::max))
            }
        }
        5 => {
            if nums.is_empty() {
                CellValue::number(0.0)
            } else {
                CellValue::number(nums.iter().copied().fold(f64::INFINITY, f64::min))
            }
        }
        6 => {
            if nums.is_empty() {
                CellValue::number(0.0)
            } else {
                CellValue::number(nums.iter().product())
            }
        }
        7 | 8 | 10 | 11 => {
            let is_sample = matches!(fn_num, 7 | 10);
            let is_stdev = matches!(fn_num, 7 | 8);
            let min_n = if is_sample { 2 } else { 1 };
            if nums.len() < min_n {
                return CellValue::Error(CellError::Div0);
            }
            let n = nums.len() as f64;
            let mean = nums.iter().sum::<f64>() / n;
            let ss: f64 = nums.iter().map(|v| (v - mean).powi(2)).sum();
            let var = ss / if is_sample { n - 1.0 } else { n };
            CellValue::number(if is_stdev { var.sqrt() } else { var })
        }
        9 => CellValue::number(nums.iter().sum()),
        12 => {
            if nums.is_empty() {
                return CellValue::Error(CellError::Num);
            }
            nums.sort_by(f64::total_cmp);
            let mid = nums.len() / 2;
            let m = if nums.len() % 2 == 1 {
                nums[mid]
            } else {
                (nums[mid - 1] + nums[mid]) * 0.5
            };
            CellValue::number(m)
        }
        13 => {
            if nums.is_empty() {
                return CellValue::Error(CellError::Na);
            }
            let mut best_val = nums[0];
            let mut best_cnt = 1usize;
            for &x in &nums {
                let cnt = nums.iter().filter(|&&y| y == x).count();
                if cnt > best_cnt {
                    best_cnt = cnt;
                    best_val = x;
                }
            }
            if best_cnt < 2 {
                CellValue::Error(CellError::Na)
            } else {
                CellValue::number(best_val)
            }
        }
        14 | 15 => {
            let k = match get_k() {
                Ok(v) => v.trunc() as isize,
                Err(e) => return CellValue::Error(e),
            };
            if k < 1 || k as usize > nums.len() {
                return CellValue::Error(CellError::Num);
            }
            if fn_num == 14 {
                nums.sort_by(|a, b| b.total_cmp(a));
            } else {
                nums.sort_by(f64::total_cmp);
            }
            CellValue::number(nums[k as usize - 1])
        }
        16 | 17 => {
            if nums.is_empty() {
                return CellValue::Error(CellError::Num);
            }
            let k = match get_k() {
                Ok(v) => if fn_num == 17 { v.trunc() / 4.0 } else { v },
                Err(e) => return CellValue::Error(e),
            };
            if !(0.0..=1.0).contains(&k) {
                return CellValue::Error(CellError::Num);
            }
            nums.sort_by(f64::total_cmp);
            let idx = k * (nums.len() - 1) as f64;
            let lo = idx.floor() as usize;
            let hi = idx.ceil() as usize;
            let frac = idx - lo as f64;
            CellValue::number(nums[lo] + frac * (nums[hi] - nums[lo]))
        }
        18 | 19 => {
            if nums.is_empty() {
                return CellValue::Error(CellError::Num);
            }
            let k = match get_k() {
                Ok(v) => if fn_num == 19 { v.trunc() / 4.0 } else { v },
                Err(e) => return CellValue::Error(e),
            };
            if k <= 0.0 || k >= 1.0 {
                return CellValue::Error(CellError::Num);
            }
            nums.sort_by(f64::total_cmp);
            let pos = k * (nums.len() as f64 + 1.0);
            if pos < 1.0 || pos > nums.len() as f64 {
                return CellValue::Error(CellError::Num);
            }
            let lo = pos.floor() as usize - 1;
            let hi = pos.ceil() as usize - 1;
            let frac = pos - pos.floor();
            CellValue::number(nums[lo] + frac * (nums[hi] - nums[lo]))
        }
        _ => CellValue::Error(CellError::Value),
    }
}

fn strict_matrix_number(v: &CellValue) -> Result<f64, CellError> {
    match v {
        CellValue::Number(n) => engine_core::normalize_number(*n),
        CellValue::Error(e) => Err(*e),
        _ => Err(CellError::Value),
    }
}

fn eval_mdeterm(args: &[CellValue]) -> CellValue {
    let Some(first) = args.first() else {
        return CellValue::Error(CellError::Value);
    };
    let (rows, cols, values) = match first {
        CellValue::Array { rows, cols, values } => (*rows, *cols, values.as_slice()),
        other => (1, 1, std::slice::from_ref(other)),
    };
    if rows != cols || rows == 0 { return CellValue::Error(CellError::Value); }
    let n = rows;
    let mut a = vec![vec![0.0; n]; n];
    for r in 0..n {
        for c in 0..n {
            a[r][c] = match strict_matrix_number(&values[r * n + c]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
        }
    }
    let mut det = 1.0;
    for i in 0..n {
        let mut piv = i;
        for r in i + 1..n { if a[r][i].abs() > a[piv][i].abs() { piv = r; } }
        if a[piv][i].abs() < 1e-15 { return CellValue::number(0.0); }
        if piv != i { a.swap(i, piv); det = -det; }
        det *= a[i][i];
        let d = a[i][i];
        for r in i + 1..n {
            let f = a[r][i] / d;
            let (top, bot) = a.split_at_mut(r);
            for (rc, &ic) in bot[0].iter_mut().zip(top[i].iter()).take(n).skip(i) {
                *rc -= f * ic;
            }
        }
    }
    CellValue::number(det)
}

fn eval_mmult(args: &[CellValue]) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let (r1, c1, v1) = match &args[0] {
        CellValue::Array { rows, cols, values } => (*rows, *cols, values.as_slice()),
        other => (1, 1, std::slice::from_ref(other)),
    };
    let (r2, c2, v2) = match &args[1] {
        CellValue::Array { rows, cols, values } => (*rows, *cols, values.as_slice()),
        other => (1, 1, std::slice::from_ref(other)),
    };
    if c1 != r2 { return CellValue::Error(CellError::Value); }
    let mut out = Vec::with_capacity(r1 * c2);
    for i in 0..r1 {
        for j in 0..c2 {
            let mut sum = 0.0;
            for k in 0..c1 {
                let a = match strict_matrix_number(&v1[i * c1 + k]) { Ok(n) => n, Err(e) => return CellValue::Error(e) };
                let b = match strict_matrix_number(&v2[k * c2 + j]) { Ok(n) => n, Err(e) => return CellValue::Error(e) };
                sum += a * b;
            }
            out.push(CellValue::number(sum));
        }
    }
    CellValue::Array { rows: r1, cols: c2, values: out }
}

fn eval_minverse(args: &[CellValue]) -> CellValue {
    let Some(first) = args.first() else {
        return CellValue::Error(CellError::Value);
    };
    let (rows, cols, values) = match first {
        CellValue::Array { rows, cols, values } => (*rows, *cols, values.as_slice()),
        other => (1, 1, std::slice::from_ref(other)),
    };
    if rows != cols || rows == 0 { return CellValue::Error(CellError::Value); }
    let n = rows;
    let mut aug = vec![vec![0.0; 2 * n]; n];
    for r in 0..n {
        for c in 0..n {
            aug[r][c] = match strict_matrix_number(&values[r * n + c]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
        }
        aug[r][n + r] = 1.0;
    }
    for i in 0..n {
        let mut piv = i;
        for r in i + 1..n { if aug[r][i].abs() > aug[piv][i].abs() { piv = r; } }
        if aug[piv][i].abs() < 1e-15 { return CellValue::Error(CellError::Num); }
        aug.swap(i, piv);
        let d = aug[i][i];
        for v in aug[i].iter_mut().take(2 * n) { *v /= d; }
        let piv_row = aug[i].clone();
        for (r, row) in aug.iter_mut().enumerate().take(n) {
            if r == i { continue; }
            let f = row[i];
            for (v, &pv) in row.iter_mut().zip(piv_row.iter()).take(2 * n) {
                *v -= f * pv;
            }
        }
    }
    let mut out = Vec::with_capacity(n * n);
    for row in aug.iter().take(n) {
        for c in 0..n { out.push(CellValue::number(row[n + c])); }
    }
    CellValue::Array { rows: n, cols: n, values: out }
}

fn year_frac(start: f64, end: f64, basis: i32, date_1904: bool) -> Result<f64, CellError> {
    if !(0..=4).contains(&basis) {
        return Err(CellError::Num);
    }
    let d = end - start;
    match basis {
        1 => {
            let (s_lo, s_hi) = if start <= end { (start.floor() as i64, end.floor() as i64) } else { (end.floor() as i64, start.floor() as i64) };
            let (y1, m1, d1) = crate::date_fin_eng::serial_1900_to_civil(s_lo, date_1904)?;
            let (y2, m2, d2) = crate::date_fin_eng::serial_1900_to_civil(s_hi, date_1904)?;
            let is_leap = |y: i32| (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0);
            let same_or_one_year = y1 == y2 || (y2 == y1 + 1 && (m2, d2) <= (m1, d1));
            let denom = if same_or_one_year {
                let feb29_in_range = (is_leap(y1) && (m1, d1) <= (2, 29) && (y2 > y1 || (m2, d2) >= (2, 29)))
                    || (is_leap(y2) && y2 > y1 && (m2, d2) >= (2, 29));
                if feb29_in_range || (y1 == y2 && is_leap(y1)) { 366.0 } else { 365.0 }
            } else {
                let mut total_days = 0.0;
                for y in y1..=y2 { total_days += if is_leap(y) { 366.0 } else { 365.0 }; }
                total_days / f64::from(y2 - y1 + 1)
            };
            Ok(d / denom)
        }
        2 => Ok(d / 360.0),
        3 => Ok(d / 365.0),
        4 => Ok(days360_exact(start, end, true, date_1904)? / 360.0),
        _ => Ok(days360_exact(start, end, false, date_1904)? / 360.0),
    }
}

fn days360_exact(start: f64, end: f64, euro: bool, date_1904: bool) -> Result<f64, CellError> {
    let (y1, m1, mut d1) = crate::date_fin_eng::serial_1900_to_civil(start.trunc() as i64, date_1904)?;
    let (y2, m2, mut d2) = crate::date_fin_eng::serial_1900_to_civil(end.trunc() as i64, date_1904)?;
    if euro {
        // European 30E/360 (ECMA-376 §18.17.7.80)
        if d1 == 31 { d1 = 30; }
        if d2 == 31 { d2 = 30; }
    } else {
        // US / NASD 30U/360 (ECMA-376 §18.17.7.80)
        let is_eom_feb = |y: i32, m: u32, d: u32| {
            m == 2 && d >= crate::date_fin_eng::days_in_month_gregorian(y, 2)
        };
        if is_eom_feb(y1, m1, d1) {
            if is_eom_feb(y2, m2, d2) {
                d2 = 30;
            }
            d1 = 30;
        }
        if d1 == 31 { d1 = 30; }
        if d2 == 31 && d1 == 30 { d2 = 30; }
    }
    let res = (i64::from(y2) - i64::from(y1)) * 360
        + (i64::from(m2) - i64::from(m1)) * 30
        + (i64::from(d2) - i64::from(d1));
    Ok(res as f64)
}

fn current_excel_serial(include_time: bool, date_1904: bool) -> f64 {
    #[cfg(not(target_arch = "wasm32"))]
    let secs = {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64()
    };
    #[cfg(target_arch = "wasm32")]
    let secs = 0.0_f64;
    // 1970-01-01 = Excel serial 25569 (1900 date system with slot 60)
    let mut serial = 25_569.0 + secs / 86_400.0;
    if date_1904 {
        serial -= crate::date_fin_eng::DATE_1904_OFFSET as f64;
    }
    if include_time { serial } else { serial.floor() }
}

fn next_rand_f64() -> f64 {
    use std::cell::Cell;
    thread_local! {
        static RNG_STATE: Cell<u64> = const { Cell::new(0) };
    }
    RNG_STATE.with(|cell| {
        let mut s = cell.get();
        if s == 0 {
            #[cfg(not(target_arch = "wasm32"))]
            let nanos = {
                use std::time::{SystemTime, UNIX_EPOCH};
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(0x9E37_79B9_7F4A_7C15)
            };
            #[cfg(target_arch = "wasm32")]
            let nanos = 0x9E37_79B9_7F4A_7C15_u64;
            s = nanos ^ ((&s as *const u64) as usize as u64).rotate_left(17) ^ 0xA076_1D64_78BD_642F;
            if s == 0 { s = 0x517C_C1B7_2722_0A95; }
        }
        // SplitMix64 / xorshift64*
        s ^= s >> 12;
        s ^= s << 25;
        s ^= s >> 27;
        cell.set(s);
        let out = s.wrapping_mul(0x2545_F491_4F6C_DD1D);
        ((out >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    })
}

fn parse_iso_date_serial(s: &str, date_1904: bool) -> Option<f64> {
    let parts: Vec<&str> = s.trim().split('-').collect();
    if parts.len() != 3 { return None; }
    let y: i32 = parts[0].parse().ok()?;
    let m: i32 = parts[1].parse().ok()?;
    let d: i32 = parts[2].parse().ok()?;
    crate::date_fin_eng::civil_to_serial_1900(y, m, d, date_1904).ok().map(|n| n as f64)
}

fn eval_accrint(args: &[CellValue], date_1904: bool) -> CellValue {
    if args.len() < 6 { return CellValue::Error(CellError::Value); }
    let issue = match as_number(&args[0]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let settle = match as_number(&args[2]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let rate = match as_number(&args[3]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let par = match as_number(&args[4]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let basis = args.get(6).and_then(|v| as_number(v).ok()).unwrap_or(0.0) as i32;
    if settle <= issue || rate <= 0.0 || par <= 0.0 { return CellValue::Error(CellError::Num); }
    match year_frac(issue, settle, basis, date_1904) {
        Ok(yf) => CellValue::number(par * rate * yf),
        Err(e) => CellValue::Error(e),
    }
}

fn coup_metrics(s: i64, m: i64, freq: i32, basis: i32, date_1904: bool) -> Result<(f64, f64, f64, f64, i64, i64), CellError> {
    if s < 0 || m <= s || !matches!(freq, 1 | 2 | 4) || !(0..=4).contains(&basis) {
        return Err(CellError::Num);
    }
    let (my, mm, md) = crate::date_fin_eng::serial_1900_to_civil(m, date_1904)?;
    let eom = md == crate::date_fin_eng::days_in_month_gregorian(my, mm);
    let step = 12 / freq;
    let mut k = 0i32;
    let mut ncd = m;
    let pcd;
    loop {
        k += 1;
        let cand = match step_months_from_maturity(my, mm, md, k * step, eom, date_1904) {
            Ok(d) => d,
            Err(_) => {
                pcd = 0;
                break;
            }
        };
        if cand <= s {
            pcd = cand;
            break;
        }
        ncd = cand;
        if k > 4000 {
            return Err(CellError::Num);
        }
    }
    let num = k as f64;
    let e = match basis {
        0 | 2 | 4 => 360.0 / freq as f64,
        3 => 365.0 / freq as f64,
        _ => (ncd - pcd) as f64,
    };
    let a = match basis {
        0 => days360_exact(pcd as f64, s as f64, false, date_1904)?,
        4 => days360_exact(pcd as f64, s as f64, true, date_1904)?,
        _ => (s - pcd) as f64,
    };
    let dsc = match basis {
        0 => days360_exact(s as f64, ncd as f64, false, date_1904)?,
        4 => days360_exact(s as f64, ncd as f64, true, date_1904)?,
        _ => (ncd - s) as f64,
    };
    Ok((num, e, a, dsc, pcd, ncd))
}

#[allow(clippy::too_many_arguments)]
fn bond_price_exact(n: f64, e: f64, a: f64, dsc: f64, rate: f64, yld: f64, red: f64, freq: f64) -> f64 {
    let c = 100.0 * rate / freq;
    let r = yld / freq;
    let ni = n.round() as i32;
    if ni == 1 {
        let den = 1.0 + r * (dsc / e);
        (red + c) / den - c * (a / e)
    } else {
        let dsc_e = dsc / e;
        let mut pv = red / (1.0 + r).powf((ni - 1) as f64 + dsc_e);
        for k in 1..=ni {
            pv += c / (1.0 + r).powf((k - 1) as f64 + dsc_e);
        }
        pv - c * (a / e)
    }
}

fn eval_bond_price(args: &[CellValue], date_1904: bool) -> CellValue {
    if args.len() < 6 { return CellValue::Error(CellError::Value); }
    let (s, m, rate, yld, red) = match num5(args) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let freq = match as_number(&args[5]) { Ok(v) => v.trunc() as i32, Err(e) => return CellValue::Error(e) };
    let basis = args.get(6).and_then(|v| as_number(v).ok()).unwrap_or(0.0).trunc() as i32;
    match coup_metrics(s.trunc() as i64, m.trunc() as i64, freq, basis, date_1904) {
        Ok((n, e, a, dsc, _, _)) => CellValue::number(bond_price_exact(n, e, a, dsc, rate, yld, red, freq as f64)),
        Err(err) => CellValue::Error(err),
    }
}

fn eval_bond_yield(args: &[CellValue], date_1904: bool) -> CellValue {
    if args.len() < 6 { return CellValue::Error(CellError::Value); }
    let (s, m, rate, target_pr, red) = match num5(args) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let freq = match as_number(&args[5]) { Ok(v) => v.trunc() as i32, Err(e) => return CellValue::Error(e) };
    let basis = args.get(6).and_then(|v| as_number(v).ok()).unwrap_or(0.0).trunc() as i32;
    if target_pr <= 0.0 { return CellValue::Error(CellError::Num); }
    let (n, e, a, dsc, _, _) = match coup_metrics(s.trunc() as i64, m.trunc() as i64, freq, basis, date_1904) {
        Ok(t) => t,
        Err(err) => return CellValue::Error(err),
    };
    let (mut lo, mut hi) = (-0.5_f64, 5.0_f64);
    for _ in 0..100 {
        let mid = 0.5 * (lo + hi);
        if bond_price_exact(n, e, a, dsc, rate, mid, red, freq as f64) > target_pr { lo = mid; } else { hi = mid; }
    }
    CellValue::number(0.5 * (lo + hi))
}

fn odd_day_diff(d1: i64, d2: i64, basis: i32, date_1904: bool) -> Result<f64, CellError> {
    match basis {
        0 => days360_exact(d1 as f64, d2 as f64, false, date_1904),
        4 => days360_exact(d1 as f64, d2 as f64, true, date_1904),
        _ => Ok((d2 - d1) as f64),
    }
}

#[allow(clippy::too_many_arguments)]
fn oddf_price_exact(s: i64, m: i64, issue: i64, fc: i64, rate: f64, yld: f64, red: f64, freq: i32, basis: i32, date_1904: bool) -> Result<f64, CellError> {
    if !(issue < s && s < fc && fc < m && matches!(freq, 1 | 2 | 4) && (0..=4).contains(&basis)) {
        return Err(CellError::Num);
    }
    let ff = freq as f64;
    let c = 100.0 * rate / ff;
    let r = yld / ff;
    let (n_after_fc, e, _, _, _, _) = coup_metrics(fc, m, freq, basis, date_1904)?;
    let n = n_after_fc + 1.0; // total remaining coupons including first_coupon
    let a = odd_day_diff(issue, s, basis, date_1904)?;
    let dsc = odd_day_diff(s, fc, basis, date_1904)?;
    let dfc = odd_day_diff(issue, fc, basis, date_1904)?;
    let e_val = if basis == 0 || basis == 2 || basis == 4 {
        360.0 / ff
    } else if basis == 3 {
        365.0 / ff
    } else {
        // Actual/actual: length of the regular coupon period ending at first_coupon
        let (fcy, fcm, fcd) = crate::date_fin_eng::serial_1900_to_civil(fc, date_1904)?;
        let eom = fcd == crate::date_fin_eng::days_in_month_gregorian(fcy, fcm);
        let prev = step_months_from_maturity(fcy, fcm, fcd, 12 / freq, eom, date_1904)?;
        (fc - prev) as f64
    };
    let e_use = if e_val > 0.0 { e_val } else { e };
    let ni = n.round() as i32;
    let dsc_e = dsc / e_use;
    let mut pv = red / (1.0 + r).powf((ni - 1) as f64 + dsc_e);
    // First odd coupon scaled by DFC / E
    pv += c * (dfc / e_use) / (1.0 + r).powf(dsc_e);
    for k in 2..=ni {
        pv += c / (1.0 + r).powf((k - 1) as f64 + dsc_e);
    }
    Ok(pv - c * (a / e_use))
}

fn eval_oddf_price(args: &[CellValue], date_1904: bool) -> CellValue {
    if args.len() < 8 { return CellValue::Error(CellError::Value); }
    let s = match as_number(&args[0]) { Ok(v) => v.trunc() as i64, Err(e) => return CellValue::Error(e) };
    let m = match as_number(&args[1]) { Ok(v) => v.trunc() as i64, Err(e) => return CellValue::Error(e) };
    let issue = match as_number(&args[2]) { Ok(v) => v.trunc() as i64, Err(e) => return CellValue::Error(e) };
    let fc = match as_number(&args[3]) { Ok(v) => v.trunc() as i64, Err(e) => return CellValue::Error(e) };
    let rate = match as_number(&args[4]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let yld = match as_number(&args[5]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let red = match as_number(&args[6]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let freq = match as_number(&args[7]) { Ok(v) => v.trunc() as i32, Err(e) => return CellValue::Error(e) };
    let basis = args.get(8).and_then(|v| as_number(v).ok()).unwrap_or(0.0).trunc() as i32;
    match oddf_price_exact(s, m, issue, fc, rate, yld, red, freq, basis, date_1904) {
        Ok(v) => CellValue::number(v),
        Err(e) => CellValue::Error(e),
    }
}

fn eval_oddf_yield(args: &[CellValue], date_1904: bool) -> CellValue {
    if args.len() < 8 { return CellValue::Error(CellError::Value); }
    let s = match as_number(&args[0]) { Ok(v) => v.trunc() as i64, Err(e) => return CellValue::Error(e) };
    let m = match as_number(&args[1]) { Ok(v) => v.trunc() as i64, Err(e) => return CellValue::Error(e) };
    let issue = match as_number(&args[2]) { Ok(v) => v.trunc() as i64, Err(e) => return CellValue::Error(e) };
    let fc = match as_number(&args[3]) { Ok(v) => v.trunc() as i64, Err(e) => return CellValue::Error(e) };
    let rate = match as_number(&args[4]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let target_pr = match as_number(&args[5]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let red = match as_number(&args[6]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let freq = match as_number(&args[7]) { Ok(v) => v.trunc() as i32, Err(e) => return CellValue::Error(e) };
    let basis = args.get(8).and_then(|v| as_number(v).ok()).unwrap_or(0.0).trunc() as i32;
    if target_pr <= 0.0 { return CellValue::Error(CellError::Num); }
    let (mut lo, mut hi) = (-0.5_f64, 5.0_f64);
    for _ in 0..100 {
        let mid = 0.5 * (lo + hi);
        match oddf_price_exact(s, m, issue, fc, rate, mid, red, freq, basis, date_1904) {
            Ok(p) => if p > target_pr { lo = mid; } else { hi = mid; },
            Err(e) => return CellValue::Error(e),
        }
    }
    CellValue::number(0.5 * (lo + hi))
}

fn oddl_terms(s: i64, m: i64, last_int: i64, freq: i32, basis: i32, date_1904: bool) -> Result<(f64, f64, f64), CellError> {
    if !(last_int < s && s < m && matches!(freq, 1 | 2 | 4) && (0..=4).contains(&basis)) {
        return Err(CellError::Num);
    }
    let step = 12 / freq;
    let (ly, lm, ld) = crate::date_fin_eng::serial_1900_to_civil(last_int, date_1904)?;
    let eom = ld == crate::date_fin_eng::days_in_month_gregorian(ly, lm);
    let mut prev = last_int;
    let mut acc_a = 0.0_f64;
    let mut acc_dsc = 0.0_f64;
    let mut acc_dsm = 0.0_f64;
    for k in 1..=200 {
        let next = step_months_from_maturity(ly, lm, ld, -k * step, eom, date_1904)?;
        let nl = match basis {
            0 | 2 | 4 => 360.0 / freq as f64,
            3 => 365.0 / freq as f64,
            _ => (next - prev) as f64,
        };
        let seg_s_lo = prev.max(s);
        let seg_s_hi = next.min(m);
        if prev < s {
            let hi_a = next.min(s);
            acc_a += odd_day_diff(prev, hi_a, basis, date_1904)? / nl;
        }
        if seg_s_lo < seg_s_hi {
            acc_dsc += odd_day_diff(seg_s_lo, seg_s_hi, basis, date_1904)? / nl;
        }
        let seg_m_hi = next.min(m);
        acc_dsm += odd_day_diff(prev, seg_m_hi, basis, date_1904)? / nl;
        if next >= m { break; }
        prev = next;
    }
    Ok((acc_a, acc_dsc, acc_dsm))
}

fn eval_oddl_price(args: &[CellValue], date_1904: bool) -> CellValue {
    if args.len() < 7 { return CellValue::Error(CellError::Value); }
    let s = match as_number(&args[0]) { Ok(v) => v.trunc() as i64, Err(e) => return CellValue::Error(e) };
    let m = match as_number(&args[1]) { Ok(v) => v.trunc() as i64, Err(e) => return CellValue::Error(e) };
    let li = match as_number(&args[2]) { Ok(v) => v.trunc() as i64, Err(e) => return CellValue::Error(e) };
    let rate = match as_number(&args[3]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let yld = match as_number(&args[4]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let red = match as_number(&args[5]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let freq = match as_number(&args[6]) { Ok(v) => v.trunc() as i32, Err(e) => return CellValue::Error(e) };
    let basis = args.get(7).and_then(|v| as_number(v).ok()).unwrap_or(0.0).trunc() as i32;
    let (a, dsc, dsm) = match oddl_terms(s, m, li, freq, basis, date_1904) {
        Ok(t) => t,
        Err(e) => return CellValue::Error(e),
    };
    let ff = freq as f64;
    let num = red + dsm * 100.0 * rate / ff;
    let den = 1.0 + dsc * yld / ff;
    CellValue::number(num / den - a * 100.0 * rate / ff)
}

fn eval_oddl_yield(args: &[CellValue], date_1904: bool) -> CellValue {
    if args.len() < 7 { return CellValue::Error(CellError::Value); }
    let s = match as_number(&args[0]) { Ok(v) => v.trunc() as i64, Err(e) => return CellValue::Error(e) };
    let m = match as_number(&args[1]) { Ok(v) => v.trunc() as i64, Err(e) => return CellValue::Error(e) };
    let li = match as_number(&args[2]) { Ok(v) => v.trunc() as i64, Err(e) => return CellValue::Error(e) };
    let rate = match as_number(&args[3]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let pr = match as_number(&args[4]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let red = match as_number(&args[5]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let freq = match as_number(&args[6]) { Ok(v) => v.trunc() as i32, Err(e) => return CellValue::Error(e) };
    let basis = args.get(7).and_then(|v| as_number(v).ok()).unwrap_or(0.0).trunc() as i32;
    if pr <= 0.0 { return CellValue::Error(CellError::Num); }
    let (a, dsc, dsm) = match oddl_terms(s, m, li, freq, basis, date_1904) {
        Ok(t) => t,
        Err(e) => return CellValue::Error(e),
    };
    let ff = freq as f64;
    let term1 = red + dsm * 100.0 * rate / ff;
    let term2 = pr + a * 100.0 * rate / ff;
    if term2 == 0.0 || dsc == 0.0 { return CellValue::Error(CellError::Num); }
    CellValue::number(((term1 - term2) / term2) * (ff / dsc))
}

fn eval_duration(args: &[CellValue], modified: bool, date_1904: bool) -> CellValue {
    if args.len() < 5 { return CellValue::Error(CellError::Value); }
    let (s, m, rate, yld, freq) = match num5(args) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let basis = args.get(5).and_then(|v| as_number(v).ok()).unwrap_or(0.0) as i32;
    if m <= s || freq <= 0.0 { return CellValue::Error(CellError::Num); }
    let years = match year_frac(s, m, basis, date_1904) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let n = (years * freq).round().max(1.0) as usize;
    let c = 100.0 * rate / freq;
    let r = yld / freq;
    let mut num = 0.0;
    let mut den = 0.0;
    for k in 1..=n {
        let pv = c / (1.0 + r).powi(k as i32);
        num += (k as f64 / freq) * pv;
        den += pv;
    }
    let pv_red = 100.0 / (1.0 + r).powi(n as i32);
    num += (n as f64 / freq) * pv_red;
    den += pv_red;
    let mac = num / den;
    CellValue::number(if modified { mac / (1.0 + r) } else { mac })
}

enum CoupOp { Num, Days, DayBs, DaysNc, Ncd, Pcd }

fn step_months_from_maturity(my: i32, mm: u32, md: u32, months_back: i32, eom: bool, date_1904: bool) -> Result<i64, CellError> {
    let total_m = my * 12 + (mm as i32 - 1) - months_back;
    let y = total_m.div_euclid(12);
    let m = (total_m.rem_euclid(12) + 1) as u32;
    let dim = crate::date_fin_eng::days_in_month_gregorian(y, m);
    let d = if eom { dim } else { md.min(dim) };
    crate::date_fin_eng::civil_to_serial_1900(y, m as i32, d as i32, date_1904)
}

fn eval_coup(args: &[CellValue], op: CoupOp, date_1904: bool) -> CellValue {
    if args.len() < 3 { return CellValue::Error(CellError::Value); }
    let s = match as_number(&args[0]) { Ok(v) => v.trunc() as i64, Err(e) => return CellValue::Error(e) };
    let m = match as_number(&args[1]) { Ok(v) => v.trunc() as i64, Err(e) => return CellValue::Error(e) };
    let freq_f = match as_number(&args[2]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let freq = freq_f.trunc() as i32;
    let basis = args.get(3).and_then(|v| as_number(v).ok()).unwrap_or(0.0).trunc() as i32;
    if s < 0 || m <= s || !matches!(freq, 1 | 2 | 4) || !(0..=4).contains(&basis) {
        return CellValue::Error(CellError::Num);
    }
    let (my, mm, md) = match crate::date_fin_eng::serial_1900_to_civil(m, date_1904) {
        Ok(t) => t,
        Err(e) => return CellValue::Error(e),
    };
    let eom = md == crate::date_fin_eng::days_in_month_gregorian(my, mm);
    let step = 12 / freq;

    // Walk backwards from maturity until we find pcd <= s < ncd.
    let mut k = 0i32;
    let mut ncd = m;
    let pcd;
    loop {
        k += 1;
        let cand = match step_months_from_maturity(my, mm, md, k * step, eom, date_1904) {
            Ok(d) => d,
            Err(_) => {
                // Before 1900 epoch; treat as first coupon bracket.
                pcd = 0;
                break;
            }
        };
        if cand <= s {
            pcd = cand;
            break;
        }
        ncd = cand;
        if k > 4000 {
            return CellValue::Error(CellError::Num);
        }
    }
    let num = k as f64;
    let res = match op {
        CoupOp::Num => Ok(num),
        CoupOp::Ncd => Ok(ncd as f64),
        CoupOp::Pcd => Ok(pcd as f64),
        CoupOp::Days => match basis {
            0 | 2 | 4 => Ok(360.0 / freq as f64),
            3 => Ok(365.0 / freq as f64),
            _ => Ok((ncd - pcd) as f64),
        },
        CoupOp::DayBs => match basis {
            0 => days360_exact(pcd as f64, s as f64, false, date_1904),
            4 => days360_exact(pcd as f64, s as f64, true, date_1904),
            _ => Ok((s - pcd) as f64),
        },
        CoupOp::DaysNc => match basis {
            0 => days360_exact(s as f64, ncd as f64, false, date_1904),
            4 => days360_exact(s as f64, ncd as f64, true, date_1904),
            _ => Ok((ncd - s) as f64),
        },
    };
    match res {
        Ok(v) => CellValue::number(v),
        Err(e) => CellValue::Error(e),
    }
}

fn eval_amor(args: &[CellValue], degressive: bool, date_1904: bool) -> CellValue {
    if args.len() < 6 { return CellValue::Error(CellError::Value); }
    let cost = match as_number(&args[0]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let date_pur = match as_number(&args[1]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let first_per = match as_number(&args[2]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let salvage = match as_number(&args[3]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let period = match as_number(&args[4]) { Ok(v) => v.floor() as i32, Err(e) => return CellValue::Error(e) };
    let rate = match as_number(&args[5]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let basis = args.get(6).and_then(|v| as_number(v).ok()).unwrap_or(0.0).trunc() as i32;
    if cost < 0.0 || salvage < 0.0 || rate <= 0.0 || period < 0 || first_per < date_pur {
        return CellValue::Error(CellError::Num);
    }
    let yf0 = match year_frac(date_pur, first_per, basis, date_1904) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    if !degressive {
        let dep0 = (cost * rate * yf0).min((cost - salvage).max(0.0));
        if period == 0 { return CellValue::number(dep0); }
        let rem = (cost - salvage - dep0 - (period - 1) as f64 * cost * rate).max(0.0);
        return CellValue::number((cost * rate).min(rem));
    }
    // French AMORDEGRC life-tiered coefficient (ECMA-376 §18.17.7.10)
    let life = 1.0 / rate;
    let coeff = if life < 3.0 {
        1.0
    } else if life < 5.0 {
        1.5
    } else if life <= 6.0 {
        2.0
    } else {
        2.5
    };
    let eff_rate = rate * coeff;
    let mut dep = (yf0 * cost * eff_rate).round();
    let mut book = cost - dep;
    if period == 0 {
        return CellValue::number(dep.min((cost - salvage).max(0.0)));
    }
    for p in 1..=period {
        let rem_life = life - (p as f64 - 1.0);
        if rem_life <= 0.0 { return CellValue::number(0.0); }
        if (rem_life - 1.0) <= 0.5 && rem_life > 0.0 {
            dep = (book * 0.5).round();
        } else if rem_life <= 1.0 {
            dep = (book - salvage).max(0.0).round();
        } else {
            dep = (book * eff_rate).round();
        }
        if dep > book - salvage {
            dep = (book - salvage).max(0.0).round();
        }
        book -= dep;
    }
    CellValue::number(dep)
}

fn pmt_val(rate: f64, nper: f64, pv: f64) -> f64 {
    if rate == 0.0 { -pv / nper } else { -pv * rate * (1.0 + rate).powf(nper) / ((1.0 + rate).powf(nper) - 1.0) }
}

fn eval_ipmt_ppmt(args: &[CellValue], interest: bool) -> CellValue {
    if args.len() < 4 { return CellValue::Error(CellError::Value); }
    let (rate, per, nper, pv) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2]), as_number(&args[3])) {
        (Ok(a), Ok(b), Ok(c), Ok(d)) => (a, b, c, d),
        _ => return CellValue::Error(CellError::Value),
    };
    let pmt = pmt_val(rate, nper, pv);
    let mut bal = pv;
    let mut ipmt = 0.0;
    for _ in 0..per.floor() as usize {
        ipmt = -bal * rate;
        bal += pmt - ipmt;
    }
    CellValue::number(if interest { ipmt } else { pmt - ipmt })
}

fn eval_cum_pmt(args: &[CellValue], interest: bool) -> CellValue {
    if args.len() < 6 { return CellValue::Error(CellError::Value); }
    let rate = match as_number(&args[0]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let nper = match as_number(&args[1]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let pv = match as_number(&args[2]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let start = match as_number(&args[3]) { Ok(v) => v.floor() as usize, Err(e) => return CellValue::Error(e) };
    let end = match as_number(&args[4]) { Ok(v) => v.floor() as usize, Err(e) => return CellValue::Error(e) };
    if rate <= 0.0 || nper <= 0.0 || pv <= 0.0 || start < 1 || end < start { return CellValue::Error(CellError::Num); }
    let pmt = pmt_val(rate, nper, pv);
    let mut bal = pv;
    let mut acc = 0.0;
    for p in 1..=end {
        let ip = -bal * rate;
        let pp = pmt - ip;
        if p >= start { acc += if interest { ip } else { pp }; }
        bal += pp;
    }
    CellValue::number(acc)
}

fn eval_rate(args: &[CellValue]) -> CellValue {
    if args.len() < 3 { return CellValue::Error(CellError::Value); }
    let nper = match as_number(&args[0]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let pmt = match as_number(&args[1]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let pv = match as_number(&args[2]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let fv = args.get(3).and_then(|v| as_number(v).ok()).unwrap_or(0.0);
    let mut r = args.get(5).and_then(|v| as_number(v).ok()).unwrap_or(0.1);
    for _ in 0..100 {
        let g = (1.0 + r).powf(nper);
        let f = pv * g + pmt * (g - 1.0) / r + fv;
        let df = nper * pv * (1.0 + r).powf(nper - 1.0)
            + pmt * (nper * (1.0 + r).powf(nper - 1.0) * r - (g - 1.0)) / (r * r);
        if df.abs() < 1e-15 { break; }
        let nr = r - f / df;
        if (nr - r).abs() < 1e-10 { return CellValue::number(nr); }
        r = nr;
    }
    CellValue::number(r)
}

fn eval_vdb(args: &[CellValue]) -> CellValue {
    if args.len() < 5 { return CellValue::Error(CellError::Value); }
    let cost = match as_number(&args[0]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let salvage = match as_number(&args[1]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let life = match as_number(&args[2]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let start = match as_number(&args[3]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let end = match as_number(&args[4]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let factor = args.get(5).and_then(|v| as_number(v).ok()).unwrap_or(2.0);
    if life <= 0.0 || end <= start || start < 0.0 { return CellValue::Error(CellError::Num); }
    let rate = factor / life;
    let mut book = cost;
    let mut total = 0.0;
    for p in 1..=end.ceil() as usize {
        let dep = (book * rate).min((book - salvage).max(0.0));
        let lo = (p as f64 - 1.0).max(start);
        let hi = (p as f64).min(end);
        if hi > lo { total += dep * (hi - lo); }
        book -= dep;
    }
    CellValue::number(total)
}

fn eval_xnpv(args: &[CellValue]) -> CellValue {
    if args.len() < 3 { return CellValue::Error(CellError::Value); }
    let rate = match as_number(&args[0]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let vals = match collect_numbers(&args[1..2], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let dates = match collect_numbers(&args[2..3], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    if vals.len() != dates.len() || vals.is_empty() { return CellValue::Error(CellError::Num); }
    let d0 = dates[0];
    let npv: f64 = vals.iter().zip(dates.iter()).map(|(&cf, &d)| cf / (1.0 + rate).powf((d - d0) / 365.0)).sum();
    CellValue::number(npv)
}

fn eval_xirr(args: &[CellValue]) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let vals = match collect_numbers(&args[0..1], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let dates = match collect_numbers(&args[1..2], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    if vals.len() != dates.len() || vals.is_empty() { return CellValue::Error(CellError::Num); }
    let d0 = dates[0];
    let mut r = args.get(2).and_then(|v| as_number(v).ok()).unwrap_or(0.1);
    for _ in 0..100 {
        let mut f = 0.0;
        let mut df = 0.0;
        for (&cf, &d) in vals.iter().zip(dates.iter()) {
            let t = (d - d0) / 365.0;
            let g = (1.0 + r).powf(t);
            f += cf / g;
            df -= t * cf / (g * (1.0 + r));
        }
        if df.abs() < 1e-15 { break; }
        let nr = r - f / df;
        if (nr - r).abs() < 1e-9 { return CellValue::number(nr); }
        r = nr.max(-0.9999);
    }
    CellValue::number(r)
}

fn eval_byte_text(name: &str, args: &[CellValue]) -> CellValue {
    let s = match args.first().map(as_text) { Some(Ok(v)) => v, _ => return CellValue::Error(CellError::Value) };
    match name {
        "LENB" => CellValue::number(s.len() as f64),
        "LEFTB" => {
            let n = args.get(1).and_then(|v| as_number(v).ok()).unwrap_or(1.0).max(0.0) as usize;
            CellValue::Text(s.chars().take(n).collect())
        }
        "RIGHTB" => {
            let n = args.get(1).and_then(|v| as_number(v).ok()).unwrap_or(1.0).max(0.0) as usize;
            let chars: Vec<char> = s.chars().collect();
            let start = chars.len().saturating_sub(n);
            CellValue::Text(chars[start..].iter().collect())
        }
        "MIDB" => {
            let start = args.get(1).and_then(|v| as_number(v).ok()).unwrap_or(1.0).max(1.0) as usize - 1;
            let n = args.get(2).and_then(|v| as_number(v).ok()).unwrap_or(0.0).max(0.0) as usize;
            CellValue::Text(s.chars().skip(start).take(n).collect())
        }
        "FINDB" => {
            let within = args.get(1).and_then(|v| as_text(v).ok()).unwrap_or_default();
            match within.find(&s) {
                Some(p) => CellValue::number((p + 1) as f64),
                None => CellValue::Error(CellError::Value),
            }
        }
        "SEARCHB" => {
            let within = args.get(1).and_then(|v| as_text(v).ok()).unwrap_or_default();
            match within.to_lowercase().find(&s.to_lowercase()) {
                Some(p) => CellValue::number((p + 1) as f64),
                None => CellValue::Error(CellError::Value),
            }
        }
        "REPLACEB" => {
            if args.len() < 4 { return CellValue::Error(CellError::Value); }
            let start = match as_number(&args[1]) { Ok(v) => v.floor() as usize, Err(e) => return CellValue::Error(e) };
            let num_bytes = match as_number(&args[2]) { Ok(v) => v.floor() as usize, Err(e) => return CellValue::Error(e) };
            let new_text = match as_text(&args[3]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
            if start < 1 { return CellValue::Error(CellError::Value); }
            let chars: Vec<char> = s.chars().collect();
            let s0 = (start - 1).min(chars.len());
            let e0 = (s0 + num_bytes).min(chars.len());
            let mut out = String::new();
            for ch in &chars[..s0] { out.push(*ch); }
            out.push_str(&new_text);
            for ch in &chars[e0..] { out.push(*ch); }
            CellValue::Text(out)
        }
        _ => CellValue::Text(s),
    }
}
