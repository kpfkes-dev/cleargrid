#![forbid(unsafe_code)]

//! ClearGrid `analytics-solver`: Goal Seek, Data Tables, Scenarios, Simplex LP Solver, Analysis ToolPak.

pub mod advanced;
pub use advanced::{
    minimize_nlp_box, solve_lp_general, solve_milp, Constraint, ConstraintOp, VarType,
};

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SolverError {
    NoConvergence,
    Unbounded,
    Infeasible,
    DivByZero,
    InvalidInput,
}

impl SolverError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NoConvergence => "#NUM!",
            Self::Unbounded => "UNBOUNDED",
            Self::Infeasible => "INFEASIBLE",
            Self::DivByZero => "#DIV/0!",
            Self::InvalidInput => "#VALUE!",
        }
    }
}

/// Solves `f(x) = target` using damped secant with bracketed bisection fallback.
pub fn goal_seek<F>(
    mut f: F,
    target: f64,
    x0: f64,
    tol: f64,
    max_iters: usize,
) -> Result<f64, SolverError>
where
    F: FnMut(f64) -> f64,
{
    if !target.is_finite() || !x0.is_finite() || !tol.is_finite() || tol <= 0.0 || max_iters == 0 {
        return Err(SolverError::InvalidInput);
    }

    let mut eval = |x: f64| -> Option<f64> {
        let v = f(x) - target;
        if v.is_finite() { Some(v) } else { None }
    };

    let mut x_prev = x0;
    let mut g_prev = eval(x_prev).ok_or(SolverError::NoConvergence)?;
    if g_prev.abs() <= tol {
        return Ok(normalize_zero(x_prev));
    }

    let step = if x0.abs() > 1.0 { x0 * 0.05 } else { 0.1 };
    let mut x_curr = x0 + step;
    let mut g_curr = eval(x_curr).ok_or(SolverError::NoConvergence)?;
    if g_curr.abs() <= tol {
        return Ok(normalize_zero(x_curr));
    }

    let mut bracket: Option<(f64, f64, f64, f64)> = None;
    if g_prev.signum() != g_curr.signum() {
        bracket = Some((x_prev, g_prev, x_curr, g_curr));
    }

    for _ in 0..max_iters {
        let denom = g_curr - g_prev;
        if denom.abs() < 1e-15 {
            if let Some(b) = bracket {
                return bisect(&mut eval, b, tol, max_iters);
            }
            return Err(SolverError::NoConvergence);
        }

        let mut x_next = x_curr - g_curr * (x_curr - x_prev) / denom;
        if !x_next.is_finite() {
            if let Some(b) = bracket {
                return bisect(&mut eval, b, tol, max_iters);
            }
            return Err(SolverError::NoConvergence);
        }

        // Clamp absurdly large jumps.
        let max_step = 1e6 * (1.0 + x_curr.abs());
        if (x_next - x_curr).abs() > max_step {
            x_next = x_curr + max_step * (x_next - x_curr).signum();
        }

        let g_next = match eval(x_next) {
            Some(v) => v,
            None => {
                if let Some(b) = bracket {
                    return bisect(&mut eval, b, tol, max_iters);
                }
                return Err(SolverError::NoConvergence);
            }
        };

        if g_next.abs() <= tol {
            return Ok(normalize_zero(x_next));
        }

        if bracket.is_none() && g_curr.signum() != g_next.signum() {
            bracket = Some((x_curr, g_curr, x_next, g_next));
        }

        x_prev = x_curr;
        g_prev = g_curr;
        x_curr = x_next;
        g_curr = g_next;
    }

    if let Some(b) = bracket {
        return bisect(&mut eval, b, tol, max_iters);
    }
    Err(SolverError::NoConvergence)
}

fn bisect<F>(
    eval: &mut F,
    (mut a, mut ga, mut b, mut gb): (f64, f64, f64, f64),
    tol: f64,
    max_iters: usize,
) -> Result<f64, SolverError>
where
    F: FnMut(f64) -> Option<f64>,
{
    for _ in 0..max_iters {
        let mid = 0.5 * (a + b);
        let gmid = eval(mid).ok_or(SolverError::NoConvergence)?;
        if gmid.abs() <= tol || (b - a).abs() <= tol {
            return Ok(normalize_zero(mid));
        }
        if gmid.signum() == ga.signum() {
            a = mid;
            ga = gmid;
        } else {
            b = mid;
            gb = gmid;
        }
        let _ = gb;
    }
    Err(SolverError::NoConvergence)
}

fn normalize_zero(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v }
}

/// Evaluates a 1-way Data Table over `inputs`.
pub fn data_table_1d<F>(inputs: &[f64], mut f: F) -> Vec<f64>
where
    F: FnMut(f64) -> f64,
{
    inputs.iter().map(|&x| f(x)).collect()
}

/// Evaluates a 2-way Data Table over `row_inputs × col_inputs`.
pub fn data_table_2d<F>(row_inputs: &[f64], col_inputs: &[f64], mut f: F) -> Vec<Vec<f64>>
where
    F: FnMut(f64, f64) -> f64,
{
    row_inputs
        .iter()
        .map(|&r| col_inputs.iter().map(|&c| f(r, c)).collect())
        .collect()
}

#[derive(Debug, Clone)]
pub struct Scenario {
    pub name: String,
    pub values: BTreeMap<String, f64>,
}

impl Scenario {
    pub fn new(name: impl Into<String>, pairs: Vec<(String, f64)>) -> Self {
        let mut values = BTreeMap::new();
        for (k, v) in pairs {
            values.insert(k, v);
        }
        Self { name: name.into(), values }
    }
}

#[derive(Debug, Default, Clone)]
pub struct ScenarioManager {
    scenarios: Vec<Scenario>,
}

impl ScenarioManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, scenario: Scenario) {
        self.scenarios.push(scenario);
    }

    pub fn evaluate<F>(&self, mut model: F) -> Vec<(String, f64)>
    where
        F: FnMut(&BTreeMap<String, f64>) -> f64,
    {
        self.scenarios
            .iter()
            .map(|s| (s.name.clone(), model(&s.values)))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LpSolution {
    pub objective: f64,
    pub x: Vec<f64>,
}

/// Solves standard-form LP: maximize `c^T x` subject to `A x <= b`, `x >= 0`.
/// Uses Dantzig Simplex tableau with Bland's rule anti-cycling.
pub fn solve_lp_simplex(c: &[f64], a: &[Vec<f64>], b: &[f64]) -> Result<LpSolution, SolverError> {
    let n = c.len();
    let m = a.len();
    if b.len() != m {
        return Err(SolverError::InvalidInput);
    }
    for row in a {
        if row.len() != n {
            return Err(SolverError::InvalidInput);
        }
    }

    let eps = 1e-10;
    for &rhs in b {
        if !rhs.is_finite() {
            return Err(SolverError::InvalidInput);
        }
        if rhs < -eps {
            return Err(SolverError::Infeasible);
        }
    }

    let cols = n + m + 1;
    let rhs_col = n + m;
    let mut tab = vec![vec![0.0_f64; cols]; m + 1];

    for i in 0..m {
        for j in 0..n {
            tab[i][j] = a[i][j];
        }
        tab[i][n + i] = 1.0;
        tab[i][rhs_col] = b[i];
    }
    for j in 0..n {
        tab[m][j] = -c[j];
    }

    let mut basis: Vec<usize> = (0..m).map(|i| n + i).collect();

    for _ in 0..5000 {
        // Bland's rule: first column with strictly negative reduced cost.
        let Some(enter) = (0..n + m).find(|&j| tab[m][j] < -eps) else {
            let mut x = vec![0.0_f64; n];
            for i in 0..m {
                if basis[i] < n {
                    x[basis[i]] = normalize_zero(tab[i][rhs_col]);
                }
            }
            return Ok(LpSolution {
                objective: normalize_zero(tab[m][rhs_col]),
                x,
            });
        };

        // Minimum ratio test with Bland's tie-breaking on basis variable index.
        let mut leave: Option<(usize, f64, usize)> = None;
        for i in 0..m {
            let coeff = tab[i][enter];
            if coeff > eps {
                let ratio = tab[i][rhs_col] / coeff;
                let better = match leave {
                    None => true,
                    Some((_, best_r, best_var)) => {
                        ratio < best_r - eps
                            || ((ratio - best_r).abs() <= eps && basis[i] < best_var)
                    }
                };
                if better {
                    leave = Some((i, ratio, basis[i]));
                }
            }
        }

        let Some((pivot_row, _, _)) = leave else {
            return Err(SolverError::Unbounded);
        };

        let pivot = tab[pivot_row][enter];
        for v in tab[pivot_row].iter_mut().take(cols) {
            *v /= pivot;
        }
        let prow = tab[pivot_row].clone();
        for (i, row) in tab.iter_mut().enumerate().take(m + 1) {
            if i == pivot_row {
                continue;
            }
            let factor = row[enter];
            if factor.abs() > 0.0 {
                for (val, &pv) in row.iter_mut().zip(prow.iter()).take(cols) {
                    *val -= factor * pv;
                }
            }
        }
        basis[pivot_row] = enter;
    }

    Err(SolverError::NoConvergence)
}

#[derive(Debug, Clone, PartialEq)]
pub struct DescriptiveStats {
    pub count: usize,
    pub sum: f64,
    pub mean: f64,
    pub median: f64,
    pub min: f64,
    pub max: f64,
    pub range: f64,
    pub sample_variance: Option<f64>,
    pub sample_std_dev: Option<f64>,
}

pub fn descriptive_stats(data: &[f64]) -> Result<DescriptiveStats, SolverError> {
    if data.is_empty() || data.iter().any(|v| !v.is_finite()) {
        return Err(SolverError::InvalidInput);
    }
    let count = data.len();
    let sum: f64 = data.iter().sum();
    let mean = sum / count as f64;

    let mut sorted = data.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let min = sorted[0];
    let max = sorted[count - 1];
    let median = if count % 2 == 1 {
        sorted[count / 2]
    } else {
        0.5 * (sorted[count / 2 - 1] + sorted[count / 2])
    };

    let (sample_variance, sample_std_dev) = if count >= 2 {
        let ss: f64 = data.iter().map(|v| (v - mean) * (v - mean)).sum();
        let var = ss / (count - 1) as f64;
        (Some(var), Some(var.sqrt()))
    } else {
        (None, None)
    };

    Ok(DescriptiveStats {
        count,
        sum,
        mean,
        median,
        min,
        max,
        range: max - min,
        sample_variance,
        sample_std_dev,
    })
}

pub fn pearson_correlation(x: &[f64], y: &[f64]) -> Result<f64, SolverError> {
    if x.len() != y.len() || x.len() < 2 {
        return Err(SolverError::InvalidInput);
    }
    let n = x.len() as f64;
    let mx: f64 = x.iter().sum::<f64>() / n;
    let my: f64 = y.iter().sum::<f64>() / n;
    let mut sxy = 0.0;
    let mut sxx = 0.0;
    let mut syy = 0.0;
    for (&xi, &yi) in x.iter().zip(y.iter()) {
        let dx = xi - mx;
        let dy = yi - my;
        sxy += dx * dy;
        sxx += dx * dx;
        syy += dy * dy;
    }
    let denom = (sxx * syy).sqrt();
    if denom == 0.0 || !denom.is_finite() {
        return Err(SolverError::DivByZero);
    }
    Ok(normalize_zero(sxy / denom))
}

#[derive(Debug, Clone, PartialEq)]
pub struct RegressionResult {
    pub slope: f64,
    pub intercept: f64,
    pub r_squared: f64,
}

pub fn linear_regression(x: &[f64], y: &[f64]) -> Result<RegressionResult, SolverError> {
    if x.len() != y.len() || x.len() < 2 {
        return Err(SolverError::InvalidInput);
    }
    let n = x.len() as f64;
    let mx: f64 = x.iter().sum::<f64>() / n;
    let my: f64 = y.iter().sum::<f64>() / n;
    let mut sxy = 0.0;
    let mut sxx = 0.0;
    let mut syy = 0.0;
    for (&xi, &yi) in x.iter().zip(y.iter()) {
        let dx = xi - mx;
        let dy = yi - my;
        sxy += dx * dy;
        sxx += dx * dx;
        syy += dy * dy;
    }
    if sxx == 0.0 || !sxx.is_finite() {
        return Err(SolverError::DivByZero);
    }
    let slope = sxy / sxx;
    let intercept = my - slope * mx;
    let r_squared = if syy == 0.0 {
        1.0
    } else {
        let r = sxy / (sxx * syy).sqrt();
        r * r
    };
    Ok(RegressionResult {
        slope: normalize_zero(slope),
        intercept: normalize_zero(intercept),
        r_squared: normalize_zero(r_squared),
    })
}

/// Inclusive upper-bound bins plus trailing overflow bucket ("More").
pub fn histogram(data: &[f64], bins: &[f64]) -> Result<Vec<usize>, SolverError> {
    if data.iter().any(|v| !v.is_finite()) || bins.iter().any(|v| !v.is_finite()) {
        return Err(SolverError::InvalidInput);
    }
    let mut counts = vec![0usize; bins.len() + 1];
    for &v in data {
        let mut placed = false;
        for (i, &upper) in bins.iter().enumerate() {
            if v <= upper {
                counts[i] += 1;
                placed = true;
                break;
            }
        }
        if !placed {
            counts[bins.len()] += 1;
        }
    }
    Ok(counts)
}

pub fn moving_average(data: &[f64], period: usize) -> Result<Vec<f64>, SolverError> {
    if period == 0 || period > data.len() {
        return Err(SolverError::InvalidInput);
    }
    let mut out = Vec::with_capacity(data.len() - period + 1);
    let mut window_sum: f64 = data[..period].iter().sum();
    out.push(window_sum / period as f64);
    for i in period..data.len() {
        window_sum += data[i] - data[i - period];
        out.push(window_sum / period as f64);
    }
    Ok(out)
}

/// Single exponential smoothing: `F_0 = A_0`, `F_t = alpha * A_t + (1 - alpha) * F_{t-1}`.
pub fn exponential_smoothing(data: &[f64], alpha: f64) -> Result<Vec<f64>, SolverError> {
    if data.is_empty() || !(0.0..=1.0).contains(&alpha) {
        return Err(SolverError::InvalidInput);
    }
    let mut out = Vec::with_capacity(data.len());
    out.push(data[0]);
    for i in 1..data.len() {
        let prev = out[i - 1];
        out.push(alpha * data[i] + (1.0 - alpha) * prev);
    }
    Ok(out)
}

/// Two-sample F-ratio: `s1^2 / s2^2`.
pub fn variance_ratio(x: &[f64], y: &[f64]) -> Result<f64, SolverError> {
    let dx = descriptive_stats(x)?;
    let dy = descriptive_stats(y)?;
    let vx = dx.sample_variance.ok_or(SolverError::DivByZero)?;
    let vy = dy.sample_variance.ok_or(SolverError::DivByZero)?;
    if vy == 0.0 || !vy.is_finite() {
        return Err(SolverError::DivByZero);
    }
    Ok(normalize_zero(vx / vy))
}
