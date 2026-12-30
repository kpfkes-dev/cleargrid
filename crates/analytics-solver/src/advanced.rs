#![forbid(unsafe_code)]

//! Advanced optimization: Two-Phase Simplex (<=, >=, =, negative RHS), MILP/Binary Branch-and-Bound,
//! and box-constrained NLP minimization via projected gradient with backtracking line search.

use crate::{LpSolution, SolverError};

const EPS: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstraintOp {
    Le,
    Ge,
    Eq,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Constraint {
    pub coeffs: Vec<f64>,
    pub op: ConstraintOp,
    pub rhs: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarType {
    Continuous,
    Integer,
    Binary,
}

fn norm_zero(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v }
}

fn pivot(tab: &mut [Vec<f64>], pivot_row: usize, enter: usize) {
    let cols = tab[0].len();
    let p = tab[pivot_row][enter];
    for v in tab[pivot_row].iter_mut().take(cols) {
        *v /= p;
    }
    let prow = tab[pivot_row].clone();
    for (i, row) in tab.iter_mut().enumerate() {
        if i == pivot_row {
            continue;
        }
        let factor = row[enter];
        if factor.abs() > 0.0 {
            for j in 0..cols {
                row[j] -= factor * prow[j];
            }
        }
    }
}

fn run_simplex(
    tab: &mut [Vec<f64>],
    basis: &mut [usize],
    num_vars: usize,
    max_iters: usize,
) -> Result<(), SolverError> {
    let m = basis.len();
    let obj_row = m;
    let rhs_col = tab[0].len() - 1;

    for _ in 0..max_iters {
        // Bland's rule entering column
        let Some(enter) = (0..num_vars).find(|&j| tab[obj_row][j] < -EPS) else {
            return Ok(());
        };
        let mut leave: Option<(usize, f64, usize)> = None;
        for i in 0..m {
            let a = tab[i][enter];
            if a > EPS {
                let ratio = tab[i][rhs_col] / a;
                let better = match leave {
                    None => true,
                    Some((_, best_r, best_b)) => {
                        ratio < best_r - EPS || ((ratio - best_r).abs() <= EPS && basis[i] < best_b)
                    }
                };
                if better {
                    leave = Some((i, ratio, basis[i]));
                }
            }
        }
        let Some((pr, _, _)) = leave else {
            return Err(SolverError::Unbounded);
        };
        pivot(tab, pr, enter);
        basis[pr] = enter;
    }
    Err(SolverError::NoConvergence)
}

/// Solves general-form LP: maximize `c^T x` subject to arbitrary `<=`, `>=`, `=` constraints and `x >= 0`.
pub fn solve_lp_general(c: &[f64], constraints: &[Constraint]) -> Result<LpSolution, SolverError> {
    let n = c.len();
    let m = constraints.len();
    if n == 0 {
        return Err(SolverError::InvalidInput);
    }
    for con in constraints {
        if con.coeffs.len() != n || !con.rhs.is_finite() || con.coeffs.iter().any(|v| !v.is_finite()) {
            return Err(SolverError::InvalidInput);
        }
    }

    // Normalize negative RHS by flipping row sign and inequality direction.
    let mut rows: Vec<(Vec<f64>, ConstraintOp, f64)> = Vec::with_capacity(m);
    for con in constraints {
        if con.rhs < 0.0 {
            let op = match con.op {
                ConstraintOp::Le => ConstraintOp::Ge,
                ConstraintOp::Ge => ConstraintOp::Le,
                ConstraintOp::Eq => ConstraintOp::Eq,
            };
            rows.push((con.coeffs.iter().map(|v| -v).collect(), op, -con.rhs));
        } else {
            rows.push((con.coeffs.clone(), con.op, con.rhs));
        }
    }

    // Count slack/surplus and artificial columns.
    let mut slack_idx = Vec::with_capacity(m);
    let mut art_idx = Vec::with_capacity(m);
    let mut next_col = n;
    for &(_, op, _) in &rows {
        match op {
            ConstraintOp::Le => {
                slack_idx.push(Some((next_col, 1.0)));
                next_col += 1;
                art_idx.push(None);
            }
            ConstraintOp::Ge => {
                slack_idx.push(Some((next_col, -1.0)));
                next_col += 1;
                art_idx.push(Some(next_col));
                next_col += 1;
            }
            ConstraintOp::Eq => {
                slack_idx.push(None);
                art_idx.push(Some(next_col));
                next_col += 1;
            }
        }
    }

    let n_non_art = next_col - art_idx.iter().filter(|x| x.is_some()).count();
    let has_art = n_non_art < next_col;
    let total_cols = next_col + 1;
    let rhs_col = next_col;

    // Assign compact indices: [0..n) decision, [n..n_non_art) slack/surplus, [n_non_art..next_col) artificial.
    let mut col_map = vec![0usize; next_col];
    for (j, slot) in col_map.iter_mut().enumerate().take(n) {
        *slot = j;
    }
    let mut cur_s = n;
    let mut cur_a = n_non_art;
    for i in 0..m {
        if let Some((orig, _)) = slack_idx[i] {
            col_map[orig] = cur_s;
            cur_s += 1;
        }
        if let Some(orig) = art_idx[i] {
            col_map[orig] = cur_a;
            cur_a += 1;
        }
    }

    let mut tab = vec![vec![0.0_f64; total_cols]; m + 1];
    let mut basis = vec![0usize; m];

    for (i, row) in tab.iter_mut().enumerate().take(m) {
        row[..n].copy_from_slice(&rows[i].0[..n]);
        if let Some((orig_s, sign)) = slack_idx[i] {
            row[col_map[orig_s]] = sign;
        }
        if let Some(orig_a) = art_idx[i] {
            let ca = col_map[orig_a];
            row[ca] = 1.0;
            basis[i] = ca;
        } else if let Some((orig_s, _)) = slack_idx[i] {
            basis[i] = col_map[orig_s];
        }
        row[rhs_col] = rows[i].2;
    }

    if has_art {
        // Phase I: maximize -sum(artificial).
        for v in tab[m].iter_mut().take(next_col).skip(n_non_art) {
            *v = 1.0;
        }
        // Canonicalize Phase-I objective row against artificial basis rows.
        for i in 0..m {
            if basis[i] >= n_non_art {
                let row_copy = tab[i].clone();
                for j in 0..total_cols {
                    tab[m][j] -= row_copy[j];
                }
            }
        }
        run_simplex(&mut tab, &mut basis, next_col, 5000)?;
        if tab[m][rhs_col] < -1e-6 {
            return Err(SolverError::Infeasible);
        }
        // Pivot out any remaining artificial variable still in basis at value 0.
        for i in 0..m {
            if basis[i] >= n_non_art
                && let Some(enter) = (0..n_non_art).find(|&j| tab[i][j].abs() > EPS) {
                    pivot(&mut tab, i, enter);
                    basis[i] = enter;
                }
        }
    }

    // Build Phase-II tableau without artificial columns.
    let p2_cols = n_non_art + 1;
    let p2_rhs = n_non_art;
    let mut p2 = vec![vec![0.0_f64; p2_cols]; m + 1];
    for i in 0..m {
        for j in 0..n_non_art {
            p2[i][j] = tab[i][j];
        }
        p2[i][p2_rhs] = tab[i][rhs_col];
    }
    for j in 0..n {
        p2[m][j] = -c[j];
    }
    // Canonicalize Phase-II objective row w.r.t. current basis.
    for i in 0..m {
        let bv = basis[i];
        if bv < n_non_art {
            let factor = p2[m][bv];
            if factor.abs() > 0.0 {
                let prow = p2[i].clone();
                for j in 0..p2_cols {
                    p2[m][j] -= factor * prow[j];
                }
            }
        }
    }

    run_simplex(&mut p2, &mut basis, n_non_art, 5000)?;

    let mut x = vec![0.0_f64; n];
    for i in 0..m {
        if basis[i] < n {
            x[basis[i]] = norm_zero(p2[i][p2_rhs]);
        }
    }
    Ok(LpSolution {
        objective: norm_zero(p2[m][p2_rhs]),
        x,
    })
}

/// Solves Mixed-Integer / Binary LP (maximize `c^T x`) via branch-and-bound over `solve_lp_general`.
pub fn solve_milp(
    c: &[f64],
    constraints: &[Constraint],
    var_types: &[VarType],
) -> Result<LpSolution, SolverError> {
    let n = c.len();
    if var_types.len() != n {
        return Err(SolverError::InvalidInput);
    }
    let mut base_cons = constraints.to_vec();
    for (j, &vt) in var_types.iter().enumerate() {
        if vt == VarType::Binary {
            let mut coeffs = vec![0.0; n];
            coeffs[j] = 1.0;
            base_cons.push(Constraint {
                coeffs,
                op: ConstraintOp::Le,
                rhs: 1.0,
            });
        }
    }

    let mut best: Option<LpSolution> = None;
    let mut stack = vec![base_cons];
    let mut nodes = 0usize;

    while let Some(cons) = stack.pop() {
        nodes += 1;
        if nodes > 500 {
            break;
        }
        let sol = match solve_lp_general(c, &cons) {
            Ok(s) => s,
            Err(SolverError::Infeasible) => continue,
            Err(e) => {
                if best.is_some() {
                    continue;
                }
                return Err(e);
            }
        };
        if let Some(ref b) = best
            && sol.objective <= b.objective + 1e-7 {
                continue;
            }
        // Find first fractional integer/binary variable.
        let frac = (0..n).find(|&j| {
            var_types[j] != VarType::Continuous && (sol.x[j] - sol.x[j].round()).abs() > 1e-6
        });
        let Some(j) = frac else {
            best = Some(sol);
            continue;
        };
        let lo = sol.x[j].floor();
        let hi = sol.x[j].ceil();

        let mut c_le = cons.clone();
        let mut coeffs_le = vec![0.0; n];
        coeffs_le[j] = 1.0;
        c_le.push(Constraint {
            coeffs: coeffs_le,
            op: ConstraintOp::Le,
            rhs: lo,
        });
        stack.push(c_le);

        let mut c_ge = cons;
        let mut coeffs_ge = vec![0.0; n];
        coeffs_ge[j] = 1.0;
        c_ge.push(Constraint {
            coeffs: coeffs_ge,
            op: ConstraintOp::Ge,
            rhs: hi,
        });
        stack.push(c_ge);
    }

    best.ok_or(SolverError::Infeasible)
}

/// Box-constrained smooth NLP minimization via central finite-difference projected gradient.
pub fn minimize_nlp_box<F>(
    mut f: F,
    x0: &[f64],
    bounds: &[(f64, f64)],
    tol: f64,
    max_iters: usize,
) -> Result<LpSolution, SolverError>
where
    F: FnMut(&[f64]) -> f64,
{
    let n = x0.len();
    if n == 0 || bounds.len() != n || tol <= 0.0 {
        return Err(SolverError::InvalidInput);
    }
    let project = |x: &mut [f64]| {
        for i in 0..n {
            x[i] = x[i].clamp(bounds[i].0, bounds[i].1);
        }
    };
    let mut x = x0.to_vec();
    project(&mut x);
    let mut fx = f(&x);
    if !fx.is_finite() {
        return Err(SolverError::NoConvergence);
    }

    let h = 1e-6;
    let mut grad = vec![0.0; n];
    let mut cand = vec![0.0; n];

    for _ in 0..max_iters {
        for i in 0..n {
            let orig = x[i];
            x[i] = (orig + h).min(bounds[i].1);
            let fp = f(&x);
            x[i] = (orig - h).max(bounds[i].0);
            let fm = f(&x);
            let span = (orig + h).min(bounds[i].1) - (orig - h).max(bounds[i].0);
            x[i] = orig;
            if span <= 0.0 || !fp.is_finite() || !fm.is_finite() {
                grad[i] = 0.0;
            } else {
                grad[i] = (fp - fm) / span;
            }
        }
        let gnorm: f64 = grad.iter().map(|g| g * g).sum::<f64>().sqrt();
        if gnorm <= tol {
            break;
        }
        let mut step = 1.0_f64;
        let mut improved = false;
        for _ in 0..30 {
            for i in 0..n {
                cand[i] = x[i] - step * grad[i];
            }
            project(&mut cand);
            let fc = f(&cand);
            if fc.is_finite() && fc < fx - 1e-12 {
                x.copy_from_slice(&cand);
                fx = fc;
                improved = true;
                break;
            }
            step *= 0.5;
        }
        if !improved {
            break;
        }
    }

    Ok(LpSolution {
        objective: norm_zero(fx),
        x,
    })
}
