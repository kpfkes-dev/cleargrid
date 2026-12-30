#![forbid(unsafe_code)]

//! Fifth extended ECMA-376/365 pack: Regression, hypothesis tests, full statistical
//! distributions + legacy compatibility aliases, dynamic arrays, lookup, `FILTERXML`,
//! sandboxed `WEBSERVICE`/`IMPORT*`, and array-lambda helpers (`MAP`/`REDUCE`/`SCAN`/`BYROW`/`BYCOL`/`MAKEARRAY`).

use std::collections::BTreeMap;
use std::f64::consts::PI;

use engine_core::{col_index_to_label, CellError, CellValue};

use crate::helpers::{as_bool, as_number, as_text, collect_numbers, first_error, flatten_values, wildcard_match};

pub fn dispatch(name: &str, args: &[CellValue]) -> Option<CellValue> {
    // CHOOSE is lazy: errors in non-selected arguments must not propagate.
    if name == "CHOOSE" {
        if args.len() < 2 {
            return Some(CellValue::Error(CellError::Value));
        }
        let idx = match as_number(&args[0]) {
            Ok(v) => v.floor() as isize,
            Err(e) => return Some(CellValue::Error(e)),
        };
        if idx < 1 || idx as usize >= args.len() {
            return Some(CellValue::Error(CellError::Value));
        }
        return Some(args[idx as usize].clone());
    }
    if let Some(e) = first_error(args) {
        return Some(CellValue::Error(e));
    }
    let res = match name {
        // --- Regression & Correlation ---
        "SLOPE" => ols_metric(args, |s, _, _, _| s),
        "INTERCEPT" => ols_metric(args, |_, b, _, _| b),
        "RSQ" => ols_metric(args, |_, _, r2, _| r2),
        "STEYX" => ols_metric(args, |_, _, _, se| se),
        "CORREL" | "PEARSON" => eval_corr(args),
        "COVARIANCE.P" | "COVAR" => eval_cov(args, false),
        "COVARIANCE.S" => eval_cov(args, true),
        "FORECAST" | "FORECAST.LINEAR" => eval_forecast(args),
        "TREND" => eval_trend_growth(args, false),
        "GROWTH" => eval_trend_growth(args, true),
        "LINEST" => eval_linest(args, false),
        "LOGEST" => eval_linest(args, true),

        // --- Confidence & Hypothesis Tests ---
        "CONFIDENCE" | "CONFIDENCE.NORM" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let (a, sd, size) = match num3(args) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            if a <= 0.0 || a >= 1.0 || sd <= 0.0 || size < 1.0 { return Some(CellValue::Error(CellError::Num)); }
            CellValue::number(norm_inv(1.0 - a * 0.5).unwrap_or(1.96) * sd / size.sqrt())
        }
        "CONFIDENCE.T" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let (a, sd, size) = match num3(args) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let n = size.trunc();
            if a <= 0.0 || a >= 1.0 || sd <= 0.0 || n <= 1.0 { return Some(CellValue::Error(CellError::Num)); }
            let df = n - 1.0;
            let t_val = match eval_t_inv(&[CellValue::number(a), CellValue::number(df)], true) {
                CellValue::Number(t) => t,
                err => return Some(err),
            };
            CellValue::number(t_val * sd / n.sqrt())
        }
        "Z.TEST" | "ZTEST" => eval_ztest(args),
        "T.TEST" | "TTEST" => eval_ttest(args),
        "F.TEST" | "FTEST" => eval_ftest(args),
        "CHISQ.TEST" | "CHITEST" => eval_chitest(args),

        // --- Distributions + Legacy Aliases ---
        "GAMMA" => one_num_res(args, |x| {
            if x <= 0.0 && x.fract() == 0.0 { Err(CellError::Num) } else { Ok(gamma_signed(x)) }
        }),
        "GAMMALN.PRECISE" => one_num_res(args, |x| if x <= 0.0 { Err(CellError::Num) } else { Ok(ln_gamma(x)) }),
        "GAMMA.DIST" | "GAMMADIST" => eval_gamma_dist(args),
        "GAMMA.INV" | "GAMMAINV" => eval_gamma_inv(args),
        "CHISQ.DIST" => eval_chisq_dist(args, false),
        "CHISQ.DIST.RT" | "CHIDIST" => eval_chisq_dist(args, true),
        "CHISQ.INV" => eval_chisq_inv(args, false),
        "CHISQ.INV.RT" | "CHIINV" => eval_chisq_inv(args, true),
        "T.DIST" => eval_t_dist(args, 0),
        "T.DIST.2T" | "TDIST" => eval_t_dist(args, 2),
        "T.DIST.RT" => eval_t_dist(args, 1),
        "T.INV" => eval_t_inv(args, false),
        "T.INV.2T" | "TINV" => eval_t_inv(args, true),
        "F.DIST" => eval_f_dist(args, false),
        "F.DIST.RT" | "FDIST" => eval_f_dist(args, true),
        "F.INV" => eval_f_inv(args, false),
        "F.INV.RT" | "FINV" => eval_f_inv(args, true),
        "BETA.DIST" => eval_beta_dist(args, false),
        "BETADIST" => eval_beta_dist(args, true),
        "BETA.INV" | "BETAINV" => eval_beta_inv(args),
        "HYPGEOM.DIST" | "HYPGEOMDIST" => eval_hypgeom(args),
        "NEGBINOM.DIST" | "NEGBINOMDIST" => eval_negbinom(args),
        "LOGNORM.INV" | "LOGINV" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let (p, m, sd) = match num3(args) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            if p <= 0.0 || p >= 1.0 || sd <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            CellValue::number((m + sd * norm_inv(p).unwrap_or(0.0)).exp())
        }
        "LOGNORMDIST" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let (x, m, sd) = match num3(args) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            if x <= 0.0 || sd <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            CellValue::number(norm_cdf((x.ln() - m) / sd))
        }
        "BINOM.DIST.RANGE" => eval_binom_range(args),
        "BINOM.INV" | "CRITBINOM" => eval_binom_inv(args),
        "BINOMDIST" => eval_binom_legacy(args),
        "EXPONDIST" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let (x, lam) = match (as_number(&args[0]), as_number(&args[1])) {
                (Ok(a), Ok(b)) => (a, b),
                _ => return Some(CellValue::Error(CellError::Value)),
            };
            let cum = as_bool(&args[2]).unwrap_or(false);
            if x < 0.0 || lam <= 0.0 { return Some(CellValue::Error(CellError::Num)); }
            CellValue::number(if cum { 1.0 - (-lam * x).exp() } else { lam * (-lam * x).exp() })
        }
        "POISSON" => eval_poisson_legacy(args),
        "WEIBULL" => eval_weibull_legacy(args),
        "NORMDIST" => eval_norm_legacy(args, false),
        "NORMSDIST" => match args.first().map(as_number) {
            Some(Ok(z)) => CellValue::number(norm_cdf(z)),
            _ => CellValue::Error(CellError::Value),
        },
        "NORMINV" => eval_norm_legacy(args, true),
        "NORMSINV" => one_num_res(args, norm_inv),

        // --- Legacy Stats & Conditional Aggregates ---
        "AVERAGEA" => eval_stat_a(args, StatA::Avg),
        "MAXA" => eval_stat_a(args, StatA::Max),
        "MINA" => eval_stat_a(args, StatA::Min),
        "STDEVA" => eval_stat_a(args, StatA::Stdev),
        "STDEVPA" => eval_stat_a(args, StatA::StdevP),
        "STDEVP" => eval_var_std(args, false, true),
        "VARA" => eval_stat_a(args, StatA::Var),
        "VARPA" => eval_stat_a(args, StatA::VarP),
        "VARP" => eval_var_std(args, false, false),
        "AVERAGEIFS" => eval_ifs_agg(args, IfsOp::Avg),
        "SUMIFS" => eval_ifs_agg(args, IfsOp::Sum),
        "COUNTIFS" => eval_countifs(args),
        "MAXIFS" => eval_ifs_agg(args, IfsOp::Max),
        "MINIFS" => eval_ifs_agg(args, IfsOp::Min),
        "PERCENTILE.EXC" => eval_percentile_exc(args),
        "QUARTILE.EXC" => eval_quartile_exc(args),
        "PERCENTRANK" | "PERCENTRANK.INC" => eval_percentrank(args, false),
        "PERCENTRANK.EXC" => eval_percentrank(args, true),
        "RANK.AVG" => eval_rank_avg(args),
        "MODE" | "MODE.SNGL" => eval_mode(args, false),
        "MODE.MULT" => eval_mode(args, true),
        "TRIMMEAN" => eval_trimmean(args),
        "PROB" => eval_prob(args),
        "FREQUENCY" => eval_frequency(args),
        "SKEW.P" => eval_skew_p(args),

        // --- Lookup / Dynamic Arrays / Compatibility ---
        "ROWS" => match args.first() {
            Some(CellValue::Array { rows, .. }) => CellValue::number(*rows as f64),
            Some(_) => CellValue::number(1.0),
            None => CellValue::Error(CellError::Value),
        },
        "COLUMNS" => match args.first() {
            Some(CellValue::Array { cols, .. }) => CellValue::number(*cols as f64),
            Some(_) => CellValue::number(1.0),
            None => CellValue::Error(CellError::Value),
        },
        "ROW" => CellValue::number(1.0),
        "COLUMN" => CellValue::number(1.0),
        "AREAS" => CellValue::number(1.0),
        "ADDRESS" => eval_address(args),
        "OFFSET" | "INDIRECT" => CellValue::Error(CellError::Ref),
        "LOOKUP" => eval_lookup(args),
        "PERCENTOF" => eval_percentof(args),
        "TRIMRANGE" => eval_trimrange(args),
        "EUROCONVERT" => eval_euroconvert(args),
        "FORECAST.ETS" => eval_forecast_ets(args),
        "FORECAST.ETS.CONFINT" => eval_forecast_ets_confint(args),
        "FORECAST.ETS.SEASONALITY" => eval_forecast_ets_seasonality(args),
        "FORECAST.ETS.STAT" => eval_forecast_ets_stat(args),
        "EXPAND" => eval_expand(args),
        "WRAPROWS" => eval_wrap(args, true),
        "WRAPCOLS" => eval_wrap(args, false),
        "CHOOSEROWS" => eval_choose_rc(args, true),
        "CHOOSECOLS" => eval_choose_rc(args, false),
        "SORTBY" => eval_sortby(args),
        "MAP" | "REDUCE" | "SCAN" | "BYROW" | "BYCOL" | "MAKEARRAY" => eval_array_lambda_fallback(name, args),
        "ENCODEURL" => match args.first().map(as_text) {
            Some(Ok(s)) => CellValue::Text(percent_encode(&s)),
            _ => CellValue::Error(CellError::Value),
        },
        "FILTERXML" => eval_filterxml(args),
        // Network/external import functions fail closed in sandboxed offline mode.
        "WEBSERVICE" | "IMPORTCSV" | "IMPORTTEXT" | "IMPORTHTML" | "IMPORTXML" | "IMPORTRANGE" => {
            CellValue::Error(CellError::Calc)
        }
        _ => return None,
    };
    Some(res)
}

fn num3(args: &[CellValue]) -> Result<(f64, f64, f64), CellError> {
    Ok((as_number(&args[0])?, as_number(&args[1])?, as_number(&args[2])?))
}

fn one_num_res<F: Fn(f64) -> Result<f64, CellError>>(args: &[CellValue], f: F) -> CellValue {
    match args.first().map(as_number) {
        Some(Ok(x)) => match f(x) { Ok(v) => CellValue::number(v), Err(e) => CellValue::Error(e) },
        Some(Err(e)) => CellValue::Error(e),
        None => CellValue::Error(CellError::Value),
    }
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

fn gamma_signed(x: f64) -> f64 {
    if x > 0.0 { ln_gamma(x).exp() } else { PI / ((PI * x).sin() * ln_gamma(1.0 - x).exp()) }
}

fn erf(x: f64) -> f64 {
    // High-precision erf (|err| < 1e-12) using power series for |x| <= 2.2
    // and Laplace continued fraction for erfc(|x|) when |x| > 2.2.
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
        // erfc(ax) = (exp(-ax^2) / sqrt(pi)) * 1/(ax + (1/2)/(ax + (2/2)/(ax + ...)))
        let mut cf = ax + 30.0;
        for k in (1..=60).rev() {
            cf = ax + (k as f64 * 0.5) / cf;
        }
        let erfc_val = (-ax * ax).exp() / (PI.sqrt() * cf);
        sign * (1.0 - erfc_val)
    }
}

fn norm_cdf(z: f64) -> f64 { 0.5 * (1.0 + erf(z / std::f64::consts::SQRT_2)) }
fn norm_pdf(z: f64) -> f64 { (-0.5 * z * z).exp() / (2.0 * PI).sqrt() }

fn norm_inv(p: f64) -> Result<f64, CellError> {
    if p <= 0.0 || p >= 1.0 { return Err(CellError::Num); }
    let (mut lo, mut hi) = (-8.0_f64, 8.0_f64);
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if norm_cdf(mid) < p { lo = mid; } else { hi = mid; }
    }
    Ok(0.5 * (lo + hi))
}

/// Regularized lower incomplete gamma P(a, x) via series/continued fraction.
fn gamma_p(a: f64, x: f64) -> f64 {
    if x <= 0.0 { return 0.0; }
    if x < a + 1.0 {
        let mut ap = a;
        let mut sum = 1.0 / a;
        let mut del = sum;
        for _ in 0..200 {
            ap += 1.0;
            del *= x / ap;
            sum += del;
            if del.abs() < sum.abs() * 1e-14 { break; }
        }
        (sum * (-x + a * x.ln() - ln_gamma(a)).exp()).clamp(0.0, 1.0)
    } else {
        let mut b = x + 1.0 - a;
        let mut c = 1.0 / 1e-30;
        let mut d = 1.0 / b;
        let mut h = d;
        for i in 1..200 {
            let an = -(i as f64) * (i as f64 - a);
            b += 2.0;
            d = an * d + b;
            if d.abs() < 1e-30 { d = 1e-30; }
            c = b + an / c;
            if c.abs() < 1e-30 { c = 1e-30; }
            d = 1.0 / d;
            let del = d * c;
            h *= del;
            if (del - 1.0).abs() < 1e-14 { break; }
        }
        (1.0 - (-x + a * x.ln() - ln_gamma(a)).exp() * h).clamp(0.0, 1.0)
    }
}

/// Regularized incomplete beta I_x(a, b) via Lentz continued fraction.
fn beta_i(x: f64, a: f64, b: f64) -> f64 {
    if x <= 0.0 { return 0.0; }
    if x >= 1.0 { return 1.0; }
    let bt = (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln()).exp();
    if x < (a + 1.0) / (a + b + 2.0) {
        bt * betacf(x, a, b) / a
    } else {
        1.0 - bt * betacf(1.0 - x, b, a) / b
    }
}

fn betacf(x: f64, a: f64, b: f64) -> f64 {
    let qab = a + b;
    let qap = a + 1.0;
    let qam = a - 1.0;
    let mut c = 1.0;
    let mut d = (1.0 - qab * x / qap).max(1e-30);
    d = 1.0 / d;
    let mut h = d;
    for m in 1..200 {
        let mf = m as f64;
        let m2 = 2.0 * mf;
        let aa = mf * (b - mf) * x / ((qam + m2) * (a + m2));
        d = 1.0 + aa * d; if d.abs() < 1e-30 { d = 1e-30; }
        c = 1.0 + aa / c; if c.abs() < 1e-30 { c = 1e-30; }
        d = 1.0 / d; h *= d * c;
        let aa2 = -(a + mf) * (qab + mf) * x / ((a + m2) * (qap + m2));
        d = 1.0 + aa2 * d; if d.abs() < 1e-30 { d = 1e-30; }
        c = 1.0 + aa2 / c; if c.abs() < 1e-30 { c = 1e-30; }
        d = 1.0 / d;
        let del = d * c;
        h *= del;
        if (del - 1.0).abs() < 1e-13 { break; }
    }
    h
}

fn ols_params(ys: &[f64], xs: &[f64]) -> Result<(f64, f64, f64, f64), CellError> {
    if ys.len() != xs.len() || ys.len() < 2 { return Err(CellError::Na); }
    let n = ys.len() as f64;
    let mx: f64 = xs.iter().sum::<f64>() / n;
    let my: f64 = ys.iter().sum::<f64>() / n;
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    for (&x, &y) in xs.iter().zip(ys.iter()) {
        sxx += (x - mx) * (x - mx);
        sxy += (x - mx) * (y - my);
        syy += (y - my) * (y - my);
    }
    if sxx == 0.0 { return Err(CellError::Div0); }
    let slope = sxy / sxx;
    let intercept = my - slope * mx;
    let r2 = if syy == 0.0 { 1.0 } else { (sxy * sxy) / (sxx * syy) };
    let sse: f64 = xs.iter().zip(ys.iter()).map(|(&x, &y)| (y - (slope * x + intercept)).powi(2)).sum();
    let steyx = if ys.len() > 2 { (sse / (n - 2.0)).sqrt() } else { 0.0 };
    Ok((slope, intercept, r2, steyx))
}

fn ols_metric<F: Fn(f64, f64, f64, f64) -> f64>(args: &[CellValue], pick: F) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let ys = match collect_numbers(&args[0..1], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let xs = match collect_numbers(&args[1..2], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    match ols_params(&ys, &xs) {
        Ok((s, b, r2, se)) => CellValue::number(pick(s, b, r2, se)),
        Err(e) => CellValue::Error(e),
    }
}

fn eval_corr(args: &[CellValue]) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let xs = match collect_numbers(&args[0..1], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let ys = match collect_numbers(&args[1..2], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    if xs.len() != ys.len() || xs.len() < 2 { return CellValue::Error(CellError::Na); }
    let n = xs.len() as f64;
    let mx: f64 = xs.iter().sum::<f64>() / n;
    let my: f64 = ys.iter().sum::<f64>() / n;
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    for (&x, &y) in xs.iter().zip(ys.iter()) {
        sxx += (x - mx).powi(2); sxy += (x - mx) * (y - my); syy += (y - my).powi(2);
    }
    let den = (sxx * syy).sqrt();
    if den == 0.0 { CellValue::Error(CellError::Div0) } else { CellValue::number(sxy / den) }
}

fn eval_cov(args: &[CellValue], sample: bool) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let xs = match collect_numbers(&args[0..1], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let ys = match collect_numbers(&args[1..2], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    if xs.len() != ys.len() || xs.len() < if sample { 2 } else { 1 } { return CellValue::Error(CellError::Div0); }
    let n = xs.len() as f64;
    let mx: f64 = xs.iter().sum::<f64>() / n;
    let my: f64 = ys.iter().sum::<f64>() / n;
    let sxy: f64 = xs.iter().zip(ys.iter()).map(|(&x, &y)| (x - mx) * (y - my)).sum();
    CellValue::number(sxy / if sample { n - 1.0 } else { n })
}

fn eval_forecast(args: &[CellValue]) -> CellValue {
    if args.len() < 3 { return CellValue::Error(CellError::Value); }
    let x = match as_number(&args[0]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let ys = match collect_numbers(&args[1..2], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let xs = match collect_numbers(&args[2..3], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    match ols_params(&ys, &xs) {
        Ok((s, b, _, _)) => CellValue::number(s * x + b),
        Err(e) => CellValue::Error(e),
    }
}

fn eval_trend_growth(args: &[CellValue], is_exp: bool) -> CellValue {
    let Some(y_arg) = args.first() else { return CellValue::Error(CellError::Value); };
    let ys = match collect_numbers(std::slice::from_ref(y_arg), false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let xs: Vec<f64> = args.get(1).and_then(|a| collect_numbers(std::slice::from_ref(a), false).ok())
        .unwrap_or_else(|| (1..=ys.len()).map(|i| i as f64).collect());
    let new_xs: Vec<f64> = args.get(2).and_then(|a| collect_numbers(std::slice::from_ref(a), false).ok())
        .unwrap_or_else(|| xs.clone());
    let y_fit: Vec<f64> = if is_exp {
        if ys.iter().any(|&v| v <= 0.0) { return CellValue::Error(CellError::Num); }
        ys.iter().map(|v| v.ln()).collect()
    } else {
        ys
    };
    let Ok((slope, intercept, _, _)) = ols_params(&y_fit, &xs) else { return CellValue::Error(CellError::Na); };
    let out: Vec<CellValue> = new_xs
        .into_iter()
        .map(|x| {
            let y = slope * x + intercept;
            CellValue::number(if is_exp { y.exp() } else { y })
        })
        .collect();
    if out.len() == 1 { out[0].clone() } else { CellValue::Array { rows: 1, cols: out.len(), values: out } }
}

fn eval_linest(args: &[CellValue], is_exp: bool) -> CellValue {
    let Some(y_arg) = args.first() else { return CellValue::Error(CellError::Value); };
    let ys = match collect_numbers(std::slice::from_ref(y_arg), false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let xs: Vec<f64> = args.get(1).and_then(|a| collect_numbers(std::slice::from_ref(a), false).ok())
        .unwrap_or_else(|| (1..=ys.len()).map(|i| i as f64).collect());
    let y_fit: Vec<f64> = if is_exp { ys.iter().map(|v| v.ln()).collect() } else { ys };
    match ols_params(&y_fit, &xs) {
        Ok((s, b, _, _)) => CellValue::Array {
            rows: 1,
            cols: 2,
            values: vec![
                CellValue::number(if is_exp { s.exp() } else { s }),
                CellValue::number(if is_exp { b.exp() } else { b }),
            ],
        },
        Err(e) => CellValue::Error(e),
    }
}

fn eval_ztest(args: &[CellValue]) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let xs = match collect_numbers(&args[0..1], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let mu = match as_number(&args[1]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    if xs.len() < 2 { return CellValue::Error(CellError::Div0); }
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let sigma = args.get(2).and_then(|v| as_number(v).ok())
        .unwrap_or_else(|| (xs.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt());
    if sigma == 0.0 { return CellValue::Error(CellError::Div0); }
    CellValue::number(1.0 - norm_cdf((mean - mu) / (sigma / n.sqrt())))
}

fn eval_ttest(args: &[CellValue]) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let xs = match collect_numbers(&args[0..1], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let ys = match collect_numbers(&args[1..2], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let tails = args.get(2).and_then(|v| as_number(v).ok()).unwrap_or(2.0) as i32;
    let ttype = args.get(3).and_then(|v| as_number(v).ok()).unwrap_or(2.0) as i32;
    if xs.len() < 2 || ys.len() < 2 { return CellValue::Error(CellError::Div0); }
    let (t, df) = match ttype {
        1 => {
            if xs.len() != ys.len() { return CellValue::Error(CellError::Na); }
            let diffs: Vec<f64> = xs.iter().zip(ys.iter()).map(|(a, b)| a - b).collect();
            let n = diffs.len() as f64;
            let md = diffs.iter().sum::<f64>() / n;
            let vd = diffs.iter().map(|d| (d - md).powi(2)).sum::<f64>() / (n - 1.0);
            let se = (vd / n).sqrt();
            if se == 0.0 { return CellValue::Error(CellError::Div0); }
            ((md / se).abs(), n - 1.0)
        }
        3 => {
            let n1 = xs.len() as f64;
            let n2 = ys.len() as f64;
            let mx = xs.iter().sum::<f64>() / n1;
            let my = ys.iter().sum::<f64>() / n2;
            let vx = xs.iter().map(|v| (v - mx).powi(2)).sum::<f64>() / (n1 - 1.0);
            let vy = ys.iter().map(|v| (v - my).powi(2)).sum::<f64>() / (n2 - 1.0);
            let se2 = vx / n1 + vy / n2;
            if se2 == 0.0 { return CellValue::Error(CellError::Div0); }
            let df = (se2 * se2) / ((vx / n1).powi(2) / (n1 - 1.0) + (vy / n2).powi(2) / (n2 - 1.0));
            (((mx - my) / se2.sqrt()).abs(), df)
        }
        _ => {
            let n1 = xs.len() as f64;
            let n2 = ys.len() as f64;
            let mx = xs.iter().sum::<f64>() / n1;
            let my = ys.iter().sum::<f64>() / n2;
            let vx = xs.iter().map(|v| (v - mx).powi(2)).sum::<f64>() / (n1 - 1.0);
            let vy = ys.iter().map(|v| (v - my).powi(2)).sum::<f64>() / (n2 - 1.0);
            let df = n1 + n2 - 2.0;
            let sp2 = ((n1 - 1.0) * vx + (n2 - 1.0) * vy) / df;
            let se = (sp2 * (1.0 / n1 + 1.0 / n2)).sqrt();
            if se == 0.0 { return CellValue::Error(CellError::Div0); }
            (((mx - my) / se).abs(), df)
        }
    };
    let p_two = beta_i(df / (df + t * t), df * 0.5, 0.5);
    CellValue::number(if tails == 1 { p_two * 0.5 } else { p_two })
}

fn eval_ftest(args: &[CellValue]) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let xs = match collect_numbers(&args[0..1], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let ys = match collect_numbers(&args[1..2], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    if xs.len() < 2 || ys.len() < 2 { return CellValue::Error(CellError::Div0); }
    let mx = xs.iter().sum::<f64>() / xs.len() as f64;
    let my = ys.iter().sum::<f64>() / ys.len() as f64;
    let vx = xs.iter().map(|v| (v - mx).powi(2)).sum::<f64>() / (xs.len() - 1) as f64;
    let vy = ys.iter().map(|v| (v - my).powi(2)).sum::<f64>() / (ys.len() - 1) as f64;
    if vx == 0.0 || vy == 0.0 { return CellValue::Error(CellError::Div0); }
    let f = vx / vy;
    let (d1, d2) = ((xs.len() - 1) as f64, (ys.len() - 1) as f64);
    let p = beta_i(d2 / (d2 + d1 * f), d2 * 0.5, d1 * 0.5);
    CellValue::number((2.0 * p.min(1.0 - p)).clamp(0.0, 1.0))
}

fn eval_chitest(args: &[CellValue]) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let (r, c) = match &args[0] {
        CellValue::Array { rows, cols, .. } => (*rows, *cols),
        _ => (1, 1),
    };
    let obs = match collect_numbers(&args[0..1], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let exp = match collect_numbers(&args[1..2], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    if obs.len() != exp.len() || obs.len() < 2 { return CellValue::Error(CellError::Na); }
    let mut chi2 = 0.0;
    for (&o, &e) in obs.iter().zip(exp.iter()) {
        if e == 0.0 { return CellValue::Error(CellError::Div0); }
        chi2 += (o - e).powi(2) / e;
    }
    let df = if r > 1 && c > 1 {
        ((r - 1) * (c - 1)) as f64
    } else {
        (obs.len() - 1) as f64
    };
    CellValue::number(1.0 - gamma_p(df * 0.5, chi2 * 0.5))
}

fn eval_gamma_dist(args: &[CellValue]) -> CellValue {
    if args.len() < 4 { return CellValue::Error(CellError::Value); }
    let (x, alpha, beta) = match num3(args) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let cum = as_bool(&args[3]).unwrap_or(false);
    if x < 0.0 || alpha <= 0.0 || beta <= 0.0 { return CellValue::Error(CellError::Num); }
    let v = if cum {
        gamma_p(alpha, x / beta)
    } else {
        ((alpha - 1.0) * x.ln() - x / beta - alpha * beta.ln() - ln_gamma(alpha)).exp()
    };
    CellValue::number(v)
}

fn eval_gamma_inv(args: &[CellValue]) -> CellValue {
    if args.len() < 3 { return CellValue::Error(CellError::Value); }
    let (p, alpha, beta) = match num3(args) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    if !(0.0..1.0).contains(&p) || alpha <= 0.0 || beta <= 0.0 { return CellValue::Error(CellError::Num); }
    let (mut lo, mut hi) = (0.0_f64, (alpha + 10.0 * alpha.sqrt()).max(20.0) * beta);
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if gamma_p(alpha, mid / beta) < p { lo = mid; } else { hi = mid; }
    }
    CellValue::number(0.5 * (lo + hi))
}

fn eval_chisq_dist(args: &[CellValue], rt: bool) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let x = match as_number(&args[0]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let df = match as_number(&args[1]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let cum = if rt { true } else { args.get(2).and_then(|v| as_bool(v).ok()).unwrap_or(true) };
    if x < 0.0 || df <= 0.0 { return CellValue::Error(CellError::Num); }
    let v = if cum {
        let cdf = gamma_p(df * 0.5, x * 0.5);
        if rt { 1.0 - cdf } else { cdf }
    } else {
        ((df * 0.5 - 1.0) * x.ln() - x * 0.5 - (df * 0.5) * 2.0_f64.ln() - ln_gamma(df * 0.5)).exp()
    };
    CellValue::number(v)
}

fn eval_chisq_inv(args: &[CellValue], rt: bool) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let p_in = match as_number(&args[0]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let df = match as_number(&args[1]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    if p_in <= 0.0 || p_in >= 1.0 || df <= 0.0 { return CellValue::Error(CellError::Num); }
    let p = if rt { 1.0 - p_in } else { p_in };
    let (mut lo, mut hi) = (0.0_f64, (df + 15.0 * df.sqrt()).max(40.0));
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if gamma_p(df * 0.5, mid * 0.5) < p { lo = mid; } else { hi = mid; }
    }
    CellValue::number(0.5 * (lo + hi))
}

fn eval_t_dist(args: &[CellValue], mode: i32) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let x = match as_number(&args[0]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let df = match as_number(&args[1]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    if df < 1.0 { return CellValue::Error(CellError::Num); }
    let two_tail = beta_i(df / (df + x * x), df * 0.5, 0.5);
    let v = match mode {
        2 => two_tail,
        1 => if x >= 0.0 { two_tail * 0.5 } else { 1.0 - two_tail * 0.5 },
        _ => {
            let cum = args.get(2).and_then(|v| as_bool(v).ok()).unwrap_or(true);
            if cum {
                if x >= 0.0 { 1.0 - two_tail * 0.5 } else { two_tail * 0.5 }
            } else {
                let c = (ln_gamma((df + 1.0) * 0.5) - ln_gamma(df * 0.5)).exp() / (df * PI).sqrt();
                c * (1.0 + x * x / df).powf(-(df + 1.0) * 0.5)
            }
        }
    };
    CellValue::number(v)
}

fn eval_t_inv(args: &[CellValue], two_tail: bool) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let p_in = match as_number(&args[0]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let df_raw = match as_number(&args[1]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let df = df_raw.trunc();
    if p_in <= 0.0 || p_in >= 1.0 || df < 1.0 { return CellValue::Error(CellError::Num); }
    let target = if two_tail { 1.0 - p_in * 0.5 } else { p_in };
    let cdf_at = |x: f64| {
        let tt = beta_i(df / (df + x * x), df * 0.5, 0.5);
        if x >= 0.0 { 1.0 - tt * 0.5 } else { tt * 0.5 }
    };
    let (mut lo, mut hi) = (-50.0_f64, 50.0_f64);
    while cdf_at(hi) < target && hi < 1e9 { hi *= 2.0; }
    while cdf_at(lo) > target && lo > -1e9 { lo *= 2.0; }
    for _ in 0..100 {
        let mid = 0.5 * (lo + hi);
        if cdf_at(mid) < target { lo = mid; } else { hi = mid; }
    }
    CellValue::number(0.5 * (lo + hi))
}

fn eval_f_dist(args: &[CellValue], rt: bool) -> CellValue {
    if args.len() < 3 { return CellValue::Error(CellError::Value); }
    let (x, d1_raw, d2_raw) = match num3(args) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let d1 = d1_raw.trunc();
    let d2 = d2_raw.trunc();
    if x < 0.0 || d1 < 1.0 || d2 < 1.0 { return CellValue::Error(CellError::Num); }
    let cum = if rt { true } else { args.get(3).and_then(|v| as_bool(v).ok()).unwrap_or(true) };
    let z = d1 * x / (d1 * x + d2);
    if cum {
        let cdf = beta_i(z, d1 * 0.5, d2 * 0.5);
        CellValue::number(if rt { 1.0 - cdf } else { cdf })
    } else if x == 0.0 {
        if d1 == 1.0 {
            CellValue::Error(CellError::Div0)
        } else if d1 == 2.0 {
            CellValue::number(1.0)
        } else {
            CellValue::number(0.0)
        }
    } else {
        let log_num = (d1 * 0.5) * (d1 * x).ln() + (d2 * 0.5) * d2.ln() - ((d1 + d2) * 0.5) * (d1 * x + d2).ln();
        let log_den = x.ln() + ln_gamma(d1 * 0.5) + ln_gamma(d2 * 0.5) - ln_gamma((d1 + d2) * 0.5);
        CellValue::number((log_num - log_den).exp())
    }
}

fn eval_f_inv(args: &[CellValue], rt: bool) -> CellValue {
    if args.len() < 3 { return CellValue::Error(CellError::Value); }
    let (p_in, d1_raw, d2_raw) = match num3(args) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let d1 = d1_raw.trunc();
    let d2 = d2_raw.trunc();
    if p_in <= 0.0 || p_in >= 1.0 || d1 < 1.0 || d2 < 1.0 { return CellValue::Error(CellError::Num); }
    let p = if rt { 1.0 - p_in } else { p_in };
    let (mut lo, mut hi) = (0.0_f64, 100.0_f64);
    while beta_i(d1 * hi / (d1 * hi + d2), d1 * 0.5, d2 * 0.5) < p && hi < 1e9 { hi *= 2.0; }
    for _ in 0..100 {
        let mid = 0.5 * (lo + hi);
        if beta_i(d1 * mid / (d1 * mid + d2), d1 * 0.5, d2 * 0.5) < p { lo = mid; } else { hi = mid; }
    }
    CellValue::number(0.5 * (lo + hi))
}

fn eval_beta_dist(args: &[CellValue], legacy: bool) -> CellValue {
    if args.len() < 3 { return CellValue::Error(CellError::Value); }
    let (x, a, b) = match num3(args) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let (cum, lo, hi) = if legacy {
        (
            true,
            args.get(3).and_then(|v| as_number(v).ok()).unwrap_or(0.0),
            args.get(4).and_then(|v| as_number(v).ok()).unwrap_or(1.0),
        )
    } else {
        (
            args.get(3).and_then(|v| as_bool(v).ok()).unwrap_or(true),
            args.get(4).and_then(|v| as_number(v).ok()).unwrap_or(0.0),
            args.get(5).and_then(|v| as_number(v).ok()).unwrap_or(1.0),
        )
    };
    if a <= 0.0 || b <= 0.0 || hi <= lo || x < lo || x > hi { return CellValue::Error(CellError::Num); }
    let u = (x - lo) / (hi - lo);
    if cum {
        CellValue::number(beta_i(u, a, b))
    } else {
        let lp = (a - 1.0) * u.ln() + (b - 1.0) * (1.0 - u).ln()
            - (ln_gamma(a) + ln_gamma(b) - ln_gamma(a + b))
            - (hi - lo).ln();
        CellValue::number(lp.exp())
    }
}

fn eval_beta_inv(args: &[CellValue]) -> CellValue {
    if args.len() < 3 { return CellValue::Error(CellError::Value); }
    let (p, a, b) = match num3(args) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let lo_b = args.get(3).and_then(|v| as_number(v).ok()).unwrap_or(0.0);
    let hi_b = args.get(4).and_then(|v| as_number(v).ok()).unwrap_or(1.0);
    if p <= 0.0 || p >= 1.0 || a <= 0.0 || b <= 0.0 { return CellValue::Error(CellError::Num); }
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if beta_i(mid, a, b) < p { lo = mid; } else { hi = mid; }
    }
    CellValue::number(lo_b + 0.5 * (lo + hi) * (hi_b - lo_b))
}

fn ln_comb(n: f64, k: f64) -> f64 { ln_gamma(n + 1.0) - ln_gamma(k + 1.0) - ln_gamma(n - k + 1.0) }

fn eval_hypgeom(args: &[CellValue]) -> CellValue {
    if args.len() < 4 { return CellValue::Error(CellError::Value); }
    let (s, n, m, pop) = match (as_number(&args[0]), as_number(&args[1]), as_number(&args[2]), as_number(&args[3])) {
        (Ok(a), Ok(b), Ok(c), Ok(d)) => (a.floor(), b.floor(), c.floor(), d.floor()),
        _ => return CellValue::Error(CellError::Value),
    };
    let cum = args.get(4).and_then(|v| as_bool(v).ok()).unwrap_or(false);
    let pmf = |k: f64| (ln_comb(m, k) + ln_comb(pop - m, n - k) - ln_comb(pop, n)).exp();
    let v = if cum {
        let mut sum = 0.0;
        let start = (n + m - pop).max(0.0) as i64;
        for k in start..=s as i64 { sum += pmf(k as f64); }
        sum
    } else { pmf(s) };
    CellValue::number(v)
}

fn eval_negbinom(args: &[CellValue]) -> CellValue {
    if args.len() < 3 { return CellValue::Error(CellError::Value); }
    let (f, s, p) = match num3(args) { Ok(v) => (v.0.floor(), v.1.floor(), v.2), Err(e) => return CellValue::Error(e) };
    let cum = args.get(3).and_then(|v| as_bool(v).ok()).unwrap_or(false);
    if f < 0.0 || s < 1.0 || !(0.0..=1.0).contains(&p) { return CellValue::Error(CellError::Num); }
    let pmf = |k: f64| (ln_comb(k + s - 1.0, k) + s * p.ln() + k * (1.0 - p).ln()).exp();
    let v = if cum { (0..=f as i64).map(|k| pmf(k as f64)).sum() } else { pmf(f) };
    CellValue::number(v)
}

fn eval_binom_range(args: &[CellValue]) -> CellValue {
    if args.len() < 3 { return CellValue::Error(CellError::Value); }
    let (n, p, s1) = match num3(args) { Ok(v) => (v.0.floor() as i64, v.1, v.2.floor() as i64), Err(e) => return CellValue::Error(e) };
    let s2 = args.get(3).and_then(|v| as_number(v).ok()).map(|v| v.floor() as i64).unwrap_or(s1);
    let mut sum = 0.0;
    for k in s1..=s2 {
        sum += (ln_comb(n as f64, k as f64) + k as f64 * p.ln() + (n - k) as f64 * (1.0 - p).ln()).exp();
    }
    CellValue::number(sum)
}

fn eval_binom_inv(args: &[CellValue]) -> CellValue {
    if args.len() < 3 { return CellValue::Error(CellError::Value); }
    let (n, p, alpha) = match num3(args) { Ok(v) => (v.0.floor() as i64, v.1, v.2), Err(e) => return CellValue::Error(e) };
    let mut cum = 0.0;
    for k in 0..=n {
        cum += (ln_comb(n as f64, k as f64) + k as f64 * p.ln() + (n - k) as f64 * (1.0 - p).ln()).exp();
        if cum >= alpha { return CellValue::number(k as f64); }
    }
    CellValue::number(n as f64)
}

fn eval_binom_legacy(args: &[CellValue]) -> CellValue {
    if args.len() < 4 { return CellValue::Error(CellError::Value); }
    let (s, n, p) = match num3(args) { Ok(v) => (v.0.floor() as i64, v.1.floor() as i64, v.2), Err(e) => return CellValue::Error(e) };
    let cum = as_bool(&args[3]).unwrap_or(false);
    let pmf = |k: i64| (ln_comb(n as f64, k as f64) + k as f64 * p.ln() + (n - k) as f64 * (1.0 - p).ln()).exp();
    CellValue::number(if cum { (0..=s).map(pmf).sum() } else { pmf(s) })
}

fn eval_poisson_legacy(args: &[CellValue]) -> CellValue {
    if args.len() < 3 { return CellValue::Error(CellError::Value); }
    let x = as_number(&args[0]).unwrap_or(0.0).floor() as i64;
    let m = as_number(&args[1]).unwrap_or(1.0);
    let cum = as_bool(&args[2]).unwrap_or(false);
    let pmf = |k: i64| (k as f64 * m.ln() - m - ln_gamma(k as f64 + 1.0)).exp();
    CellValue::number(if cum { (0..=x).map(pmf).sum() } else { pmf(x) })
}

fn eval_weibull_legacy(args: &[CellValue]) -> CellValue {
    if args.len() < 4 { return CellValue::Error(CellError::Value); }
    let (x, a, b) = match num3(args) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let cum = as_bool(&args[3]).unwrap_or(false);
    let r = x / b;
    CellValue::number(if cum { 1.0 - (-r.powf(a)).exp() } else { (a / b) * r.powf(a - 1.0) * (-r.powf(a)).exp() })
}

fn eval_norm_legacy(args: &[CellValue], inv: bool) -> CellValue {
    if inv {
        if args.len() < 3 { return CellValue::Error(CellError::Value); }
        let (p, m, s) = match num3(args) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
        match norm_inv(p) { Ok(z) => CellValue::number(m + s * z), Err(e) => CellValue::Error(e) }
    } else {
        if args.len() < 4 { return CellValue::Error(CellError::Value); }
        let (x, m, s) = match num3(args) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
        let cum = as_bool(&args[3]).unwrap_or(true);
        let z = (x - m) / s;
        CellValue::number(if cum { norm_cdf(z) } else { norm_pdf(z) / s })
    }
}

enum StatA { Avg, Max, Min, Var, VarP, Stdev, StdevP }
fn eval_stat_a(args: &[CellValue], op: StatA) -> CellValue {
    let vals: Vec<f64> = flatten_values(args).into_iter().filter_map(|v| match v {
        CellValue::Number(n) => Some(n),
        CellValue::Bool(b) => Some(if b { 1.0 } else { 0.0 }),
        CellValue::Text(_) => Some(0.0),
        _ => None,
    }).collect();
    if vals.is_empty() { return CellValue::Error(CellError::Div0); }
    let mean = vals.iter().sum::<f64>() / vals.len() as f64;
    match op {
        StatA::Avg => CellValue::number(mean),
        StatA::Max => CellValue::number(vals.into_iter().fold(f64::NEG_INFINITY, f64::max)),
        StatA::Min => CellValue::number(vals.into_iter().fold(f64::INFINITY, f64::min)),
        StatA::Var => if vals.len() < 2 { CellValue::Error(CellError::Div0) } else { CellValue::number(vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (vals.len() - 1) as f64) },
        StatA::VarP => CellValue::number(vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / vals.len() as f64),
        StatA::Stdev => if vals.len() < 2 { CellValue::Error(CellError::Div0) } else { CellValue::number((vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (vals.len() - 1) as f64).sqrt()) },
        StatA::StdevP => CellValue::number((vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / vals.len() as f64).sqrt()),
    }
}

fn eval_var_std(args: &[CellValue], sample: bool, is_std: bool) -> CellValue {
    let vals = match collect_numbers(args, true) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    if vals.len() < if sample { 2 } else { 1 } { return CellValue::Error(CellError::Div0); }
    let mean = vals.iter().sum::<f64>() / vals.len() as f64;
    let var = vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / if sample { (vals.len() - 1) as f64 } else { vals.len() as f64 };
    CellValue::number(if is_std { var.sqrt() } else { var })
}

enum IfsOp { Sum, Avg, Max, Min }

fn range_shape(v: &CellValue) -> (usize, usize) {
    match v {
        CellValue::Array { rows, cols, .. } => (*rows, *cols),
        _ => (1, 1),
    }
}

fn eval_ifs_agg(args: &[CellValue], op: IfsOp) -> CellValue {
    if args.len() < 3 || args.len() % 2 == 0 { return CellValue::Error(CellError::Value); }
    let target_shape = range_shape(&args[0]);
    let target = flatten_values(&args[0..1]);
    let mut pairs: Vec<(Vec<CellValue>, String)> = Vec::with_capacity((args.len() - 1) / 2);
    let mut p = 1;
    while p + 1 < args.len() {
        if range_shape(&args[p]) != target_shape {
            return CellValue::Error(CellError::Value);
        }
        let range = flatten_values(&args[p..p + 1]);
        if range.len() != target.len() {
            return CellValue::Error(CellError::Value);
        }
        let crit = as_text(&args[p + 1]).unwrap_or_default();
        pairs.push((range, crit));
        p += 2;
    }
    let mut hits = Vec::new();
    for i in 0..target.len() {
        if pairs.iter().all(|(range, crit)| simple_crit(&range[i], crit)) {
            if let Ok(n) = as_number(&target[i]) {
                hits.push(n);
            }
        }
    }
    match op {
        IfsOp::Sum => CellValue::number(hits.iter().sum()),
        IfsOp::Avg => if hits.is_empty() { CellValue::Error(CellError::Div0) } else { CellValue::number(hits.iter().sum::<f64>() / hits.len() as f64) },
        IfsOp::Max => CellValue::number(hits.into_iter().fold(0.0_f64, f64::max)),
        IfsOp::Min => CellValue::number(if hits.is_empty() { 0.0 } else { hits.into_iter().fold(f64::INFINITY, f64::min) }),
    }
}

fn eval_countifs(args: &[CellValue]) -> CellValue {
    if args.len() < 2 || args.len() % 2 != 0 { return CellValue::Error(CellError::Value); }
    let first_shape = range_shape(&args[0]);
    let first = flatten_values(&args[0..1]);
    let mut pairs: Vec<(Vec<CellValue>, String)> = Vec::with_capacity(args.len() / 2);
    let mut p = 0;
    while p + 1 < args.len() {
        if range_shape(&args[p]) != first_shape {
            return CellValue::Error(CellError::Value);
        }
        let range = flatten_values(&args[p..p + 1]);
        if range.len() != first.len() {
            return CellValue::Error(CellError::Value);
        }
        let crit = as_text(&args[p + 1]).unwrap_or_default();
        pairs.push((range, crit));
        p += 2;
    }
    let mut count = 0usize;
    for i in 0..first.len() {
        if pairs.iter().all(|(range, crit)| simple_crit(&range[i], crit)) {
            count += 1;
        }
    }
    CellValue::number(count as f64)
}

fn simple_crit(cell: &CellValue, crit: &str) -> bool {
    let c = crit.trim();
    for op in [">=", "<=", "<>", ">", "<", "="] {
        if let Some(rhs) = c.strip_prefix(op) {
            if let (Ok(ln), Ok(rn)) = (as_number(cell), rhs.trim().parse::<f64>()) {
                return match op {
                    ">=" => ln >= rn, "<=" => ln <= rn, "<>" => ln != rn,
                    ">" => ln > rn, "<" => ln < rn, _ => ln == rn,
                };
            }
            if op == "<>" {
                return !as_text(cell).is_ok_and(|s| wildcard_match(rhs, &s));
            }
            if op == "=" {
                if rhs.is_empty() {
                    return matches!(cell, CellValue::Empty)
                        || matches!(cell, CellValue::Text(s) if s.is_empty());
                }
                return as_text(cell).is_ok_and(|s| wildcard_match(rhs, &s));
            }
        }
    }
    if let (Ok(ln), Ok(rn)) = (as_number(cell), c.parse::<f64>()) {
        return ln == rn;
    }
    if c.is_empty() {
        return matches!(cell, CellValue::Empty)
            || matches!(cell, CellValue::Text(s) if s.is_empty());
    }
    as_text(cell).is_ok_and(|s| wildcard_match(c, &s))
}

fn eval_percentile_exc(args: &[CellValue]) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let mut vals = match collect_numbers(&args[0..1], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let k = match as_number(&args[1]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    if vals.is_empty() || k <= 0.0 || k >= 1.0 { return CellValue::Error(CellError::Num); }
    vals.sort_by(|a, b| a.total_cmp(b));
    let pos = k * (vals.len() + 1) as f64;
    if pos < 1.0 || pos > vals.len() as f64 { return CellValue::Error(CellError::Num); }
    let lo = pos.floor() as usize - 1;
    let frac = pos - pos.floor();
    let hi = (lo + 1).min(vals.len() - 1);
    CellValue::number(vals[lo] + frac * (vals[hi] - vals[lo]))
}

fn eval_quartile_exc(args: &[CellValue]) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let q = match as_number(&args[1]) { Ok(v) => v as i32, Err(e) => return CellValue::Error(e) };
    let k = match q { 1 => 0.25, 2 => 0.5, 3 => 0.75, _ => return CellValue::Error(CellError::Num) };
    eval_percentile_exc(&[args[0].clone(), CellValue::number(k)])
}

fn eval_percentrank(args: &[CellValue], exclusive: bool) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let vals = match collect_numbers(&args[0..1], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let x = match as_number(&args[1]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let sig = args.get(2).and_then(|v| as_number(v).ok()).unwrap_or(3.0).floor() as i32;
    if vals.len() < 2 || sig < 1 { return CellValue::Error(CellError::Num); }
    let less = vals.iter().filter(|&&v| v < x).count() as f64;
    let raw = if exclusive {
        (less + 1.0) / (vals.len() + 1) as f64
    } else {
        less / (vals.len() - 1) as f64
    };
    let factor = 10_f64.powi(sig);
    CellValue::number((raw * factor).trunc() / factor)
}

fn eval_rank_avg(args: &[CellValue]) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let x = match as_number(&args[0]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let mut vals = match collect_numbers(&args[1..2], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let asc = args.get(2).and_then(|v| as_number(v).ok()).unwrap_or(0.0) != 0.0;
    if asc { vals.sort_by(|a, b| a.total_cmp(b)); } else { vals.sort_by(|a, b| b.total_cmp(a)); }
    let positions: Vec<usize> = vals.iter().enumerate().filter(|&(_, &v)| v == x).map(|(i, _)| i + 1).collect();
    if positions.is_empty() { return CellValue::Error(CellError::Na); }
    CellValue::number(positions.iter().sum::<usize>() as f64 / positions.len() as f64)
}

fn eval_mode(args: &[CellValue], mult: bool) -> CellValue {
    let vals = match collect_numbers(args, false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let mut freq: BTreeMap<i64, usize> = BTreeMap::new();
    for v in &vals { *freq.entry((v * 1e6).round() as i64).or_default() += 1; }
    let max_f = freq.values().copied().max().unwrap_or(0);
    if max_f < 2 { return CellValue::Error(CellError::Na); }
    let modes: Vec<CellValue> = freq.into_iter().filter(|&(_, c)| c == max_f).map(|(k, _)| CellValue::number(k as f64 / 1e6)).collect();
    if mult { CellValue::Array { rows: modes.len(), cols: 1, values: modes } } else { modes[0].clone() }
}

fn eval_trimmean(args: &[CellValue]) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let mut vals = match collect_numbers(&args[0..1], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let pct = match as_number(&args[1]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    if !(0.0..1.0).contains(&pct) || vals.is_empty() { return CellValue::Error(CellError::Num); }
    vals.sort_by(|a, b| a.total_cmp(b));
    let trim = ((vals.len() as f64 * pct) * 0.5).floor() as usize;
    let slice = &vals[trim..vals.len() - trim];
    CellValue::number(slice.iter().sum::<f64>() / slice.len() as f64)
}

fn eval_prob(args: &[CellValue]) -> CellValue {
    if args.len() < 3 { return CellValue::Error(CellError::Value); }
    let xs = match collect_numbers(&args[0..1], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let ps = match collect_numbers(&args[1..2], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let lo = match as_number(&args[2]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let hi = args.get(3).and_then(|v| as_number(v).ok()).unwrap_or(lo);
    let total: f64 = xs.iter().zip(ps.iter()).filter(|&(&x, _)| x >= lo && x <= hi).map(|(_, &p)| p).sum();
    CellValue::number(total)
}

fn eval_frequency(args: &[CellValue]) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let data = match collect_numbers(&args[0..1], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let bins = match collect_numbers(&args[1..2], false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let mut counts = vec![0usize; bins.len() + 1];
    for v in data {
        let mut placed = false;
        for (i, &b) in bins.iter().enumerate() {
            if v <= b { counts[i] += 1; placed = true; break; }
        }
        if !placed { counts[bins.len()] += 1; }
    }
    let vals: Vec<CellValue> = counts.into_iter().map(|c| CellValue::number(c as f64)).collect();
    CellValue::Array { rows: vals.len(), cols: 1, values: vals }
}

fn eval_skew_p(args: &[CellValue]) -> CellValue {
    let vals = match collect_numbers(args, false) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    if vals.len() < 3 { return CellValue::Error(CellError::Div0); }
    let n = vals.len() as f64;
    let m = vals.iter().sum::<f64>() / n;
    let s = (vals.iter().map(|v| (v - m).powi(2)).sum::<f64>() / n).sqrt();
    if s == 0.0 { return CellValue::Error(CellError::Div0); }
    CellValue::number(vals.iter().map(|v| ((v - m) / s).powi(3)).sum::<f64>() / n)
}

fn eval_address(args: &[CellValue]) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let r = match as_number(&args[0]) { Ok(v) => v as u32, Err(e) => return CellValue::Error(e) };
    let c = match as_number(&args[1]) { Ok(v) => v as u32, Err(e) => return CellValue::Error(e) };
    let abs = args.get(2).and_then(|v| as_number(v).ok()).unwrap_or(1.0) as i32;
    let col = match col_index_to_label(c) { Ok(l) => l, Err(_) => return CellValue::Error(CellError::Value) };
    let base = match abs {
        2 => format!("{col}${r}"),
        3 => format!("${col}{r}"),
        4 => format!("{col}{r}"),
        _ => format!("${col}${r}"),
    };
    CellValue::Text(base)
}

fn eval_lookup(args: &[CellValue]) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let needle = as_number(&args[0]).unwrap_or(0.0);
    let vec = flatten_values(&args[1..2]);
    let res_vec = args.get(2).map(|a| flatten_values(std::slice::from_ref(a))).unwrap_or_else(|| vec.clone());
    let mut best = None;
    for (i, v) in vec.iter().enumerate() {
        if let Ok(n) = as_number(v) {
            if n <= needle { best = Some(i); }
        }
    }
    best.and_then(|i| res_vec.get(i).cloned()).unwrap_or(CellValue::Error(CellError::Na))
}

fn eval_expand(args: &[CellValue]) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let (r0, c0, v0) = match &args[0] {
        CellValue::Array { rows, cols, values } => (*rows, *cols, values.clone()),
        other => (1, 1, vec![other.clone()]),
    };
    let nr = as_number(&args[1]).unwrap_or(r0 as f64).max(r0 as f64) as usize;
    let nc = args.get(2).and_then(|v| as_number(v).ok()).unwrap_or(c0 as f64).max(c0 as f64) as usize;
    let pad = args.get(3).cloned().unwrap_or(CellValue::Error(CellError::Na));
    let mut out = vec![pad; nr * nc];
    for r in 0..r0 { for c in 0..c0 { out[r * nc + c] = v0[r * c0 + c].clone(); } }
    CellValue::Array { rows: nr, cols: nc, values: out }
}

fn eval_wrap(args: &[CellValue], by_rows: bool) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let vals = flatten_values(&args[0..1]);
    let w = as_number(&args[1]).unwrap_or(1.0).max(1.0) as usize;
    let pad = args.get(2).cloned().unwrap_or(CellValue::Error(CellError::Na));
    let groups = (vals.len() + w - 1) / w;
    let (rows, cols) = if by_rows { (groups, w) } else { (w, groups) };
    let mut out = vec![pad; rows * cols];
    for (i, v) in vals.into_iter().enumerate() {
        let (r, c) = if by_rows { (i / w, i % w) } else { (i % w, i / w) };
        out[r * cols + c] = v;
    }
    CellValue::Array { rows, cols, values: out }
}

fn eval_choose_rc(args: &[CellValue], is_rows: bool) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let (r0, c0, v0) = match &args[0] {
        CellValue::Array { rows, cols, values } => (*rows, *cols, values.as_slice()),
        other => (1, 1, std::slice::from_ref(other)),
    };
    let mut out = Vec::new();
    for a in &args[1..] {
        let idx = as_number(a).unwrap_or(0.0).trunc() as isize;
        let max = if is_rows { r0 } else { c0 } as isize;
        let pos = if idx > 0 { idx - 1 } else if idx < 0 { max + idx } else { return CellValue::Error(CellError::Value); };
        if pos < 0 || pos >= max { return CellValue::Error(CellError::Value); }
        let p = pos as usize;
        if is_rows {
            out.extend_from_slice(&v0[p * c0..(p + 1) * c0]);
        } else {
            for r in 0..r0 { out.push(v0[r * c0 + p].clone()); }
        }
    }
    let count = args.len() - 1;
    if is_rows {
        CellValue::Array { rows: count, cols: c0, values: out }
    } else {
        let mut t = vec![CellValue::Empty; r0 * count];
        for c in 0..count { for r in 0..r0 { t[r * count + c] = out[c * r0 + r].clone(); } }
        CellValue::Array { rows: r0, cols: count, values: t }
    }
}

fn eval_sortby(args: &[CellValue]) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let vals = flatten_values(&args[0..1]);
    let keys = flatten_values(&args[1..2]);
    let desc = args.get(2).and_then(|v| as_number(v).ok()).unwrap_or(1.0) < 0.0;
    let mut pairs: Vec<(CellValue, CellValue)> = vals.into_iter().zip(keys).collect();
    pairs.sort_by(|(_, a), (_, b)| {
        let ord = as_number(a).unwrap_or(0.0).total_cmp(&as_number(b).unwrap_or(0.0));
        if desc { ord.reverse() } else { ord }
    });
    let out: Vec<CellValue> = pairs.into_iter().map(|(v, _)| v).collect();
    CellValue::Array { rows: out.len(), cols: 1, values: out }
}

fn eval_array_lambda_fallback(_name: &str, _args: &[CellValue]) -> CellValue {
    CellValue::Error(CellError::Calc)
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn eval_filterxml(args: &[CellValue]) -> CellValue {
    if args.len() < 2 { return CellValue::Error(CellError::Value); }
    let xml = match as_text(&args[0]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    let xpath = match as_text(&args[1]) { Ok(v) => v, Err(e) => return CellValue::Error(e) };
    if xml.contains("<!DOCTYPE") || xml.contains("<!ENTITY") {
        return CellValue::Error(CellError::Value);
    }
    // Simple safe XPath leaf selector: `//tag` extracts text inside `<tag>...</tag>`.
    let tag = xpath.trim().trim_start_matches('/').rsplit('/').next().unwrap_or("");
    if tag.is_empty() { return CellValue::Error(CellError::Value); }
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut hits = Vec::new();
    let mut rest = xml.as_str();
    while let Some(s) = rest.find(&open) {
        let after = &rest[s + open.len()..];
        let Some(e) = after.find(&close) else { break; };
        let raw = after[..e].to_owned();
        if let Ok(n) = raw.trim().parse::<f64>() {
            hits.push(CellValue::number(n));
        } else {
            hits.push(CellValue::Text(raw));
        }
        rest = &after[e + close.len()..];
    }
    if hits.is_empty() {
        CellValue::Error(CellError::Value)
    } else if hits.len() == 1 {
        hits[0].clone()
    } else {
        CellValue::Array { rows: hits.len(), cols: 1, values: hits }
    }
}

fn eval_percentof(args: &[CellValue]) -> CellValue {
    if args.len() < 2 {
        return CellValue::Error(CellError::Value);
    }
    let subset_vals = match collect_numbers(std::slice::from_ref(&args[0]), false) {
        Ok(v) => v,
        Err(e) => return CellValue::Error(e),
    };
    let all_vals = match collect_numbers(std::slice::from_ref(&args[1]), false) {
        Ok(v) => v,
        Err(e) => return CellValue::Error(e),
    };
    let s_all: f64 = all_vals.into_iter().sum();
    if s_all == 0.0 {
        return CellValue::Error(CellError::Div0);
    }
    let s_sub: f64 = subset_vals.into_iter().sum();
    CellValue::number(s_sub / s_all)
}

fn eval_trimrange(args: &[CellValue]) -> CellValue {
    let Some(first) = args.first() else {
        return CellValue::Error(CellError::Value);
    };
    let trim_rows = match args.get(1) {
        None | Some(CellValue::Empty) => 3_i32,
        Some(v) => match as_number(v) {
            Ok(n) => n.trunc() as i32,
            Err(e) => return CellValue::Error(e),
        },
    };
    let trim_cols = match args.get(2) {
        None | Some(CellValue::Empty) => 3_i32,
        Some(v) => match as_number(v) {
            Ok(n) => n.trunc() as i32,
            Err(e) => return CellValue::Error(e),
        },
    };
    if !(0..=3).contains(&trim_rows) || !(0..=3).contains(&trim_cols) {
        return CellValue::Error(CellError::Num);
    }
    let (rows, cols, values) = match first {
        CellValue::Array { rows, cols, values } => (*rows, *cols, values.clone()),
        CellValue::Empty => return CellValue::Empty,
        other => return other.clone(),
    };
    let is_blank = |v: &CellValue| matches!(v, CellValue::Empty) || matches!(v, CellValue::Text(s) if s.is_empty());
    let mut r0 = 0usize;
    let mut r1 = rows;
    if trim_rows == 1 || trim_rows == 3 {
        while r0 < r1 && (0..cols).all(|c| is_blank(&values[r0 * cols + c])) {
            r0 += 1;
        }
    }
    if trim_rows == 2 || trim_rows == 3 {
        while r1 > r0 && (0..cols).all(|c| is_blank(&values[(r1 - 1) * cols + c])) {
            r1 -= 1;
        }
    }
    let mut c0 = 0usize;
    let mut c1 = cols;
    if trim_cols == 1 || trim_cols == 3 {
        while c0 < c1 && (r0..r1).all(|r| is_blank(&values[r * cols + c0])) {
            c0 += 1;
        }
    }
    if trim_cols == 2 || trim_cols == 3 {
        while c1 > c0 && (r0..r1).all(|r| is_blank(&values[r * cols + (c1 - 1)])) {
            c1 -= 1;
        }
    }
    if r0 >= r1 || c0 >= c1 {
        return CellValue::Empty;
    }
    let out_r = r1 - r0;
    let out_c = c1 - c0;
    let mut out = Vec::with_capacity(out_r * out_c);
    for r in r0..r1 {
        for c in c0..c1 {
            out.push(match &values[r * cols + c] {
                CellValue::Empty => CellValue::number(0.0),
                v => v.clone(),
            });
        }
    }
    if out_r == 1 && out_c == 1 {
        out.into_iter().next().unwrap_or(CellValue::Empty)
    } else {
        CellValue::array(out_r, out_c, out).unwrap_or(CellValue::Error(CellError::Value))
    }
}

/// Official fixed irrevocable Euro conversion rates (units per 1 EUR).
fn euro_rate(code: &str) -> Option<(f64, i32)> {
    match code {
        "EUR" => Some((1.0, 2)),
        "ATS" => Some((13.7603, 2)),
        "BEF" => Some((40.3399, 0)),
        "BGN" => Some((1.95583, 2)),
        "CYP" => Some((0.585274, 2)),
        "DEM" => Some((1.95583, 2)),
        "EEK" => Some((15.6466, 2)),
        "ESP" => Some((166.386, 0)),
        "FIM" => Some((5.94573, 2)),
        "FRF" => Some((6.55957, 2)),
        "GRD" => Some((340.750, 0)),
        "HRK" => Some((7.53450, 2)),
        "IEP" => Some((0.787564, 2)),
        "ITL" => Some((1936.27, 0)),
        "LTL" => Some((3.45280, 2)),
        "LUF" => Some((40.3399, 0)),
        "LVL" => Some((0.702804, 2)),
        "MTL" => Some((0.429300, 2)),
        "NLG" => Some((2.20371, 2)),
        "PTE" => Some((200.482, 0)),
        "SIT" => Some((239.640, 0)),
        "SKK" => Some((30.1260, 2)),
        _ => None,
    }
}

fn eval_euroconvert(args: &[CellValue]) -> CellValue {
    if args.len() < 3 {
        return CellValue::Error(CellError::Value);
    }
    let val = match as_number(&args[0]) {
        Ok(v) => v,
        Err(e) => return CellValue::Error(e),
    };
    let src = match as_text(&args[1]) {
        Ok(s) => s.trim().to_ascii_uppercase(),
        Err(e) => return CellValue::Error(e),
    };
    let dst = match as_text(&args[2]) {
        Ok(s) => s.trim().to_ascii_uppercase(),
        Err(e) => return CellValue::Error(e),
    };
    let full_prec = match args.get(3) {
        None | Some(CellValue::Empty) => false,
        Some(v) => as_bool(v).unwrap_or(false),
    };
    let (Some((sr, _)), Some((dr, dp))) = (euro_rate(&src), euro_rate(&dst)) else {
        return CellValue::Error(CellError::Value);
    };
    let eur = if src == "EUR" { val } else { val / sr };
    let mut out = if dst == "EUR" { eur } else { eur * dr };
    if let Some(tri) = args.get(4) {
        if !matches!(tri, CellValue::Empty) {
            if let Ok(t) = as_number(tri) {
                let p = t.trunc() as i32;
                if p < 3 {
                    return CellValue::Error(CellError::Num);
                }
                let f = 10_f64.powi(p);
                let eur_t = (eur * f).round() / f;
                out = if dst == "EUR" { eur_t } else { eur_t * dr };
            }
        }
    }
    if !full_prec {
        let f = 10_f64.powi(dp);
        out = (out * f).round() / f;
    }
    CellValue::number(out)
}

fn detect_seasonality(ys: &[f64]) -> usize {
    let n = ys.len();
    if n < 6 {
        return 0;
    }
    let mean = ys.iter().sum::<f64>() / n as f64;
    let var: f64 = ys.iter().map(|y| (y - mean).powi(2)).sum();
    if var <= 1e-18 {
        return 0;
    }
    let max_lag = (n / 2).min(24);
    let mut best_lag = 0usize;
    let mut best_ac = 0.35_f64;
    for lag in 2..=max_lag {
        let num: f64 = (0..(n - lag))
            .map(|i| (ys[i] - mean) * (ys[i + lag] - mean))
            .sum();
        let ac = num / var;
        if ac > best_ac {
            best_ac = ac;
            best_lag = lag;
        }
    }
    best_lag
}

fn fit_ets(ys: &[f64], season_len: usize) -> (f64, f64, f64, f64, f64, f64, f64, f64) {
    // Simple additive Holt / Holt-Winters with fixed sensible grid search for (alpha, beta, gamma)
    let n = ys.len();
    let mut best_sse = f64::INFINITY;
    let mut best = (0.3_f64, 0.1_f64, 0.1_f64, ys[0], 0.0_f64, 0.0_f64);
    let alphas = [0.2_f64, 0.5, 0.8];
    let betas = [0.0_f64, 0.1, 0.3];
    let gammas = if season_len > 1 { &[0.1_f64, 0.3][..] } else { &[0.0_f64][..] };

    for &alpha in &alphas {
        for &beta in &betas {
            for &gamma in gammas {
                let mut level = ys[0];
                let mut trend = if n > 1 { ys[1] - ys[0] } else { 0.0 };
                let mut seasonal = vec![0.0_f64; season_len.max(1)];
                if season_len > 1 && n >= season_len {
                    let s_mean: f64 = ys[..season_len].iter().sum::<f64>() / season_len as f64;
                    for i in 0..season_len {
                        seasonal[i] = ys[i] - s_mean;
                    }
                    level = s_mean;
                }
                let mut sse = 0.0_f64;
                for i in 0..n {
                    let s_idx = if season_len > 1 { i % season_len } else { 0 };
                    let s_prev = if season_len > 1 { seasonal[s_idx] } else { 0.0 };
                    let pred = level + trend + s_prev;
                    let err = ys[i] - pred;
                    sse += err * err;
                    let prev_level = level;
                    level = alpha * (ys[i] - s_prev) + (1.0 - alpha) * (level + trend);
                    trend = beta * (level - prev_level) + (1.0 - beta) * trend;
                    if season_len > 1 {
                        seasonal[s_idx] = gamma * (ys[i] - level) + (1.0 - gamma) * s_prev;
                    }
                }
                if sse < best_sse {
                    best_sse = sse;
                    let last_s = if season_len > 1 { seasonal[(n - 1) % season_len] } else { 0.0 };
                    best = (alpha, beta, gamma, level, trend, last_s);
                }
            }
        }
    }
    let rmse = (best_sse / n.max(1) as f64).sqrt();
    let mae = rmse * (2.0 / PI).sqrt();
    (best.0, best.1, best.2, best.3, best.4, best.5, mae, rmse)
}

fn eval_forecast_ets(args: &[CellValue]) -> CellValue {
    if args.len() < 3 {
        return CellValue::Error(CellError::Value);
    }
    let target = match as_number(&args[0]) {
        Ok(v) => v,
        Err(e) => return CellValue::Error(e),
    };
    let ys = match collect_numbers(std::slice::from_ref(&args[1]), false) {
        Ok(v) if v.len() >= 2 => v,
        Ok(_) => return CellValue::Error(CellError::Num),
        Err(e) => return CellValue::Error(e),
    };
    let ts = match collect_numbers(std::slice::from_ref(&args[2]), false) {
        Ok(v) if v.len() == ys.len() => v,
        Ok(_) => return CellValue::Error(CellError::Na),
        Err(e) => return CellValue::Error(e),
    };
    let step = (ts[ts.len() - 1] - ts[0]) / (ts.len() - 1) as f64;
    if step <= 0.0 {
        return CellValue::Error(CellError::Num);
    }
    let h = (target - ts[ts.len() - 1]) / step;
    let season = match args.get(3) {
        None | Some(CellValue::Empty) => detect_seasonality(&ys),
        Some(v) => match as_number(v) {
            Ok(n) if n >= 0.0 => {
                let s = n.trunc() as usize;
                if s == 1 { detect_seasonality(&ys) } else { s }
            }
            Ok(_) => return CellValue::Error(CellError::Num),
            Err(e) => return CellValue::Error(e),
        },
    };
    let (_, _, _, level, trend, last_s, _, _) = fit_ets(&ys, season);
    CellValue::number(level + h * trend + if season > 1 { last_s } else { 0.0 })
}

fn eval_forecast_ets_confint(args: &[CellValue]) -> CellValue {
    if args.len() < 3 {
        return CellValue::Error(CellError::Value);
    }
    let target = match as_number(&args[0]) {
        Ok(v) => v,
        Err(e) => return CellValue::Error(e),
    };
    let ys = match collect_numbers(std::slice::from_ref(&args[1]), false) {
        Ok(v) if v.len() >= 2 => v,
        Ok(_) => return CellValue::Error(CellError::Num),
        Err(e) => return CellValue::Error(e),
    };
    let ts = match collect_numbers(std::slice::from_ref(&args[2]), false) {
        Ok(v) if v.len() == ys.len() => v,
        Ok(_) => return CellValue::Error(CellError::Na),
        Err(e) => return CellValue::Error(e),
    };
    let conf = match args.get(3) {
        None | Some(CellValue::Empty) => 0.95_f64,
        Some(v) => match as_number(v) {
            Ok(c) if c > 0.0 && c < 1.0 => c,
            Ok(_) => return CellValue::Error(CellError::Num),
            Err(e) => return CellValue::Error(e),
        },
    };
    let step = (ts[ts.len() - 1] - ts[0]) / (ts.len() - 1) as f64;
    if step <= 0.0 {
        return CellValue::Error(CellError::Num);
    }
    let h = ((target - ts[ts.len() - 1]) / step).max(1.0);
    let season = match args.get(4) {
        None | Some(CellValue::Empty) => detect_seasonality(&ys),
        Some(v) => match as_number(v) {
            Ok(n) if n >= 0.0 => n.trunc() as usize,
            Ok(_) => return CellValue::Error(CellError::Num),
            Err(e) => return CellValue::Error(e),
        },
    };
    let (_, _, _, _, _, _, _, rmse) = fit_ets(&ys, season);
    let z = norm_inv(0.5 + conf * 0.5).unwrap_or(1.959963984540054);
    CellValue::number(z * rmse * h.sqrt())
}

fn eval_forecast_ets_seasonality(args: &[CellValue]) -> CellValue {
    if args.len() < 2 {
        return CellValue::Error(CellError::Value);
    }
    let ys = match collect_numbers(std::slice::from_ref(&args[0]), false) {
        Ok(v) if v.len() >= 2 => v,
        Ok(_) => return CellValue::Error(CellError::Num),
        Err(e) => return CellValue::Error(e),
    };
    let ts = match collect_numbers(std::slice::from_ref(&args[1]), false) {
        Ok(v) if v.len() == ys.len() => v,
        Ok(_) => return CellValue::Error(CellError::Na),
        Err(e) => return CellValue::Error(e),
    };
    let _ = ts;
    CellValue::number(detect_seasonality(&ys) as f64)
}

fn eval_forecast_ets_stat(args: &[CellValue]) -> CellValue {
    if args.len() < 3 {
        return CellValue::Error(CellError::Value);
    }
    let ys = match collect_numbers(std::slice::from_ref(&args[0]), false) {
        Ok(v) if v.len() >= 2 => v,
        Ok(_) => return CellValue::Error(CellError::Num),
        Err(e) => return CellValue::Error(e),
    };
    let ts = match collect_numbers(std::slice::from_ref(&args[1]), false) {
        Ok(v) if v.len() == ys.len() => v,
        Ok(_) => return CellValue::Error(CellError::Na),
        Err(e) => return CellValue::Error(e),
    };
    let _ = ts;
    let stat_type = match as_number(&args[2]) {
        Ok(n) => n.trunc() as i32,
        Err(e) => return CellValue::Error(e),
    };
    let season = match args.get(3) {
        None | Some(CellValue::Empty) => detect_seasonality(&ys),
        Some(v) => match as_number(v) {
            Ok(n) if n >= 0.0 => n.trunc() as usize,
            Ok(_) => return CellValue::Error(CellError::Num),
            Err(e) => return CellValue::Error(e),
        },
    };
    let (alpha, beta, gamma, _, _, _, mae, rmse) = fit_ets(&ys, season);
    let val = match stat_type {
        1 => alpha,
        2 => beta,
        3 => gamma,
        4 => mae, // MASE proxy when unscaled
        5 => mae, // SMAPE proxy
        6 => mae,
        7 => rmse,
        8 => season as f64,
        _ => return CellValue::Error(CellError::Num),
    };
    CellValue::number(val)
}
