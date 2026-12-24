use analytics_solver::{
    data_table_1d, data_table_2d, descriptive_stats, exponential_smoothing, goal_seek, histogram,
    linear_regression, moving_average, pearson_correlation, solve_lp_simplex, variance_ratio,
    Scenario, ScenarioManager, SolverError,
};

fn approx(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps * b.abs().max(1.0)
}

#[test]
fn goal_seek_and_what_if_tools() {
    let r = goal_seek(|x| x * x - 2.0, 0.0, 1.0, 1e-9, 100).unwrap();
    assert!(approx(r, std::f64::consts::SQRT_2, 1e-7));

    let c = goal_seek(|x| x * x * x - 8.0, 0.0, 1.5, 1e-9, 100).unwrap();
    assert!(approx(c, 2.0, 1e-7));

    let lin = goal_seek(|x| 3.0 * x + 5.0, 20.0, 0.0, 1e-9, 100).unwrap();
    assert!(approx(lin, 5.0, 1e-7));

    assert_eq!(
        goal_seek(|x| x * x + 1.0, 0.0, 1.0, 1e-9, 100),
        Err(SolverError::NoConvergence)
    );
    assert_eq!(
        goal_seek(|_| 5.0, 10.0, 1.0, 1e-9, 100),
        Err(SolverError::NoConvergence)
    );

    let t1 = data_table_1d(&[1.0, 2.0, 3.0], |x| x * x);
    assert_eq!(t1, vec![1.0, 4.0, 9.0]);

    let t2 = data_table_2d(&[1.0, 2.0], &[10.0, 20.0, 30.0], |r, c| r * c);
    assert_eq!(t2, vec![vec![10.0, 20.0, 30.0], vec![20.0, 40.0, 60.0]]);

    let mut mgr = ScenarioManager::new();
    mgr.add(Scenario::new("Base", vec![("price".into(), 10.0), ("qty".into(), 5.0)]));
    mgr.add(Scenario::new("Bull", vec![("price".into(), 12.0), ("qty".into(), 8.0)]));
    let summary = mgr.evaluate(|s| s.get("price").unwrap_or(&0.0) * s.get("qty").unwrap_or(&0.0));
    assert_eq!(summary, vec![("Base".into(), 50.0), ("Bull".into(), 96.0)]);
}

#[test]
fn simplex_lp_solver() {
    // max 3x + 2y s.t. x+y<=4, x<=2, y<=3
    let sol = solve_lp_simplex(
        &[3.0, 2.0],
        &[vec![1.0, 1.0], vec![1.0, 0.0], vec![0.0, 1.0]],
        &[4.0, 2.0, 3.0],
    )
    .unwrap();
    assert!(approx(sol.objective, 10.0, 1e-7));
    assert!(approx(sol.x[0], 2.0, 1e-7));
    assert!(approx(sol.x[1], 2.0, 1e-7));

    // max 5x + 4y s.t. 6x+4y<=24, x+2y<=6
    let sol2 = solve_lp_simplex(&[5.0, 4.0], &[vec![6.0, 4.0], vec![1.0, 2.0]], &[24.0, 6.0])
        .unwrap();
    assert!(approx(sol2.objective, 21.0, 1e-7));
    assert!(approx(sol2.x[0], 3.0, 1e-7));
    assert!(approx(sol2.x[1], 1.5, 1e-7));

    // Unbounded
    assert_eq!(solve_lp_simplex(&[1.0], &[], &[]), Err(SolverError::Unbounded));

    // Infeasible (0*x <= -1)
    assert_eq!(
        solve_lp_simplex(&[1.0], &[vec![0.0]], &[-1.0]),
        Err(SolverError::Infeasible)
    );
}

#[test]
fn analysis_toolpak_stats() {
    let data = [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0];
    let ds = descriptive_stats(&data).unwrap();
    assert_eq!(ds.count, 8);
    assert!(approx(ds.sum, 40.0, 1e-9));
    assert!(approx(ds.mean, 5.0, 1e-9));
    assert!(approx(ds.median, 4.5, 1e-9));
    assert!(approx(ds.min, 2.0, 1e-9));
    assert!(approx(ds.max, 9.0, 1e-9));
    assert!(approx(ds.range, 7.0, 1e-9));
    assert!(approx(ds.sample_variance.unwrap(), 32.0 / 7.0, 1e-9));
    assert!(approx(ds.sample_std_dev.unwrap(), (32.0_f64 / 7.0).sqrt(), 1e-9));

    let single = descriptive_stats(&[5.0]).unwrap();
    assert_eq!(single.sample_variance, None);

    assert!(approx(
        pearson_correlation(&[1.0, 2.0, 3.0, 4.0], &[2.0, 4.0, 6.0, 8.0]).unwrap(),
        1.0,
        1e-9
    ));
    assert_eq!(
        pearson_correlation(&[1.0, 2.0, 3.0, 4.0], &[5.0, 5.0, 5.0, 5.0]),
        Err(SolverError::DivByZero)
    );

    let reg = linear_regression(&[1.0, 2.0, 3.0], &[2.0, 4.0, 5.0]).unwrap();
    assert!(approx(reg.slope, 1.5, 1e-9));
    assert!(approx(reg.intercept, 2.0 / 3.0, 1e-9));
    assert!(approx(reg.r_squared, 27.0 / 28.0, 1e-9));

    assert_eq!(
        histogram(&[5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 35.0], &[10.0, 20.0, 30.0]).unwrap(),
        vec![2, 2, 2, 1]
    );
    assert_eq!(
        moving_average(&[10.0, 20.0, 30.0, 40.0, 50.0], 3).unwrap(),
        vec![20.0, 30.0, 40.0]
    );
    assert_eq!(
        exponential_smoothing(&[10.0, 20.0, 30.0], 0.5).unwrap(),
        vec![10.0, 15.0, 22.5]
    );
    assert!(approx(
        variance_ratio(&[1.0, 3.0, 5.0], &[2.0, 3.0, 4.0]).unwrap(),
        4.0,
        1e-9
    ));
}
