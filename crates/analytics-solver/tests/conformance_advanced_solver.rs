use analytics_solver::{
    minimize_nlp_box, solve_lp_general, solve_milp, Constraint, ConstraintOp, SolverError, VarType,
};

fn approx(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps * b.abs().max(1.0)
}

#[test]
fn two_phase_simplex_ge_eq_and_negative_rhs() {
    // max 2x + 3y s.t. x + y = 5, x >= 1, y >= 2 -> x=1, y=4, obj=14
    let sol = solve_lp_general(
        &[2.0, 3.0],
        &[
            Constraint { coeffs: vec![1.0, 1.0], op: ConstraintOp::Eq, rhs: 5.0 },
            Constraint { coeffs: vec![1.0, 0.0], op: ConstraintOp::Ge, rhs: 1.0 },
            Constraint { coeffs: vec![0.0, 1.0], op: ConstraintOp::Ge, rhs: 2.0 },
        ],
    )
    .unwrap();
    assert!(approx(sol.objective, 14.0, 1e-6));
    assert!(approx(sol.x[0], 1.0, 1e-6));
    assert!(approx(sol.x[1], 4.0, 1e-6));

    // Negative RHS form: -x <= -2 <=> x >= 2; x <= 4; max x -> x=4
    let neg = solve_lp_general(
        &[1.0],
        &[
            Constraint { coeffs: vec![-1.0], op: ConstraintOp::Le, rhs: -2.0 },
            Constraint { coeffs: vec![1.0], op: ConstraintOp::Le, rhs: 4.0 },
        ],
    )
    .unwrap();
    assert!(approx(neg.objective, 4.0, 1e-6));

    // Conflicting constraints: x <= 1 and x >= 3 -> Infeasible
    let inf = solve_lp_general(
        &[1.0],
        &[
            Constraint { coeffs: vec![1.0], op: ConstraintOp::Le, rhs: 1.0 },
            Constraint { coeffs: vec![1.0], op: ConstraintOp::Ge, rhs: 3.0 },
        ],
    );
    assert_eq!(inf, Err(SolverError::Infeasible));
}

#[test]
fn milp_integer_and_binary_branch_and_bound() {
    // Classic knapsack (binary): max 10x0 + 6x1 + 12x2 s.t. 5x0 + 4x1 + 6x2 <= 10
    // Optimal binary: x0=0, x1=1, x2=1 => weight=10, val=18
    let knap = solve_milp(
        &[10.0, 6.0, 12.0],
        &[Constraint { coeffs: vec![5.0, 4.0, 6.0], op: ConstraintOp::Le, rhs: 10.0 }],
        &[VarType::Binary, VarType::Binary, VarType::Binary],
    )
    .unwrap();
    assert!(approx(knap.objective, 18.0, 1e-6));
    assert!(approx(knap.x[0], 0.0, 1e-6));
    assert!(approx(knap.x[1], 1.0, 1e-6));
    assert!(approx(knap.x[2], 1.0, 1e-6));

    // Integer: max x + y s.t. 2x + y <= 5, x <= 1.8, x>=0, y>=0 => x=0, y=5 (obj=5)
    let int_sol = solve_milp(
        &[1.0, 1.0],
        &[
            Constraint { coeffs: vec![2.0, 1.0], op: ConstraintOp::Le, rhs: 5.0 },
            Constraint { coeffs: vec![1.0, 0.0], op: ConstraintOp::Le, rhs: 1.8 },
        ],
        &[VarType::Integer, VarType::Integer],
    )
    .unwrap();
    assert!(approx(int_sol.objective, 5.0, 1e-6));
    assert!(approx(int_sol.x[0], 0.0, 1e-6));
    assert!(approx(int_sol.x[1], 5.0, 1e-6));

    // Forced fractional branching: max 2x + y s.t. 2x + y <= 5, x <= 1.8 => x=1, y=3 (obj=5) or x=0, y=5 (obj=5)
    // max 3x + y s.t. 2x + y <= 5, x <= 1.8 => continuous x=1.8, y=1.4 (6.8); integer x=1, y=3 (6.0)
    let branched = solve_milp(
        &[3.0, 1.0],
        &[
            Constraint { coeffs: vec![2.0, 1.0], op: ConstraintOp::Le, rhs: 5.0 },
            Constraint { coeffs: vec![1.0, 0.0], op: ConstraintOp::Le, rhs: 1.8 },
        ],
        &[VarType::Integer, VarType::Integer],
    )
    .unwrap();
    assert!(approx(branched.objective, 6.0, 1e-6));
    assert!(approx(branched.x[0], 1.0, 1e-6));
    assert!(approx(branched.x[1], 3.0, 1e-6));
}

#[test]
fn nlp_box_projected_gradient() {
    // min (x - 3)^2 + (y + 2)^2 on [-5, 5]^2 -> (3, -2), obj=0
    let sol = minimize_nlp_box(
        |x| (x[0] - 3.0).powi(2) + (x[1] + 2.0).powi(2),
        &[0.0, 0.0],
        &[(-5.0, 5.0), (-5.0, 5.0)],
        1e-6,
        500,
    )
    .unwrap();
    assert!(approx(sol.x[0], 3.0, 1e-4));
    assert!(approx(sol.x[1], -2.0, 1e-4));
    assert!(approx(sol.objective, 0.0, 1e-6));
}
