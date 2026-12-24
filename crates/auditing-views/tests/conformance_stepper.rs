use auditing_views::evaluate_formula_steps;

#[test]
fn stepper_resolves_refs_parens_and_precedence() {
    let steps = evaluate_formula_steps("=(A1+2)*B1", |r| match r {
        "A1" => Some(3.0),
        "B1" => Some(4.0),
        _ => None,
    });
    assert_eq!(steps.len(), 5);
    assert_eq!(steps[0].underlined, "A1");
    assert_eq!(steps[0].result, "3");
    assert_eq!(steps[1].underlined, "B1");
    assert_eq!(steps[1].result, "4");
    assert_eq!(steps[2].underlined, "3+2");
    assert_eq!(steps[2].result, "5");
    assert_eq!(steps[3].underlined, "(5)");
    assert_eq!(steps[3].result, "5");
    assert_eq!(steps[4].underlined, "5*4");
    assert_eq!(steps[4].result, "20");
}

#[test]
fn stepper_precedence_and_div_zero() {
    let steps = evaluate_formula_steps("=2+3*4^2", |_| None);
    assert_eq!(steps[0].underlined, "4^2");
    assert_eq!(steps[0].result, "16");
    assert_eq!(steps[1].underlined, "3*16");
    assert_eq!(steps[1].result, "48");
    assert_eq!(steps[2].underlined, "2+48");
    assert_eq!(steps[2].result, "50");

    let div0 = evaluate_formula_steps("=10/0+1", |_| None);
    assert_eq!(div0[0].underlined, "10/0");
    assert_eq!(div0[0].result, "#DIV/0!");
    assert_eq!(div0.last().unwrap().result, "#DIV/0!");
}
