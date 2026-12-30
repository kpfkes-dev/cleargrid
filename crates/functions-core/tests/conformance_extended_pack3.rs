use engine_core::{CellError, CellValue};
use functions_core::{eval_with_core_functions, CoreFunctions};
use calc_graph::FunctionHandler;

#[test]
fn regex_suite() {
    assert_eq!(
        eval_with_core_functions("=REGEXTEST(\"Order #12345\",\"[0-9]{5}\")"),
        CellValue::Bool(true)
    );
    assert_eq!(
        eval_with_core_functions("=REGEXTEST(\"hello\",\"^HELLO$\",1)"),
        CellValue::Bool(true)
    );
    assert_eq!(
        eval_with_core_functions("=REGEXEXTRACT(\"Price: $42.50\",\"[0-9]+\\.[0-9]+\")"),
        CellValue::Text("42.50".into())
    );
    assert_eq!(
        eval_with_core_functions("=REGEXEXTRACT(\"abc\",\"[0-9]+\")"),
        CellValue::Error(CellError::Na)
    );
    assert_eq!(
        eval_with_core_functions("=REGEXREPLACE(\"a1b2c3\",\"[0-9]\",\"X\")"),
        CellValue::Text("aXbXcX".into())
    );
    assert_eq!(
        eval_with_core_functions("=REGEXREPLACE(\"a1b2c3\",\"[0-9]\",\"X\",2)"),
        CellValue::Text("a1bXc3".into())
    );
}

#[test]
fn let_and_lambda_suite() {
    assert_eq!(eval_with_core_functions("=LET(x,5,x*2)"), CellValue::Number(10.0));
    assert_eq!(eval_with_core_functions("=LET(x,3,y,x+4,x*y)"), CellValue::Number(21.0));
    assert_eq!(eval_with_core_functions("=LAMBDA(x,x+1)(4)"), CellValue::Number(5.0));
    assert_eq!(eval_with_core_functions("=LAMBDA(a,b,a*b+1)(3,4)"), CellValue::Number(13.0));
}

#[test]
fn database_d_functions_and_groupby_pivotby() {
    let db = CellValue::Array {
        rows: 5,
        cols: 3,
        values: vec![
            CellValue::Text("Tree".into()), CellValue::Text("Age".into()), CellValue::Text("Yield".into()),
            CellValue::Text("Apple".into()), CellValue::Number(10.0), CellValue::Number(14.0),
            CellValue::Text("Pear".into()), CellValue::Number(12.0), CellValue::Number(10.0),
            CellValue::Text("Apple".into()), CellValue::Number(14.0), CellValue::Number(20.0),
            CellValue::Text("Cherry".into()), CellValue::Number(8.0), CellValue::Number(6.0),
        ],
    };
    let crit = CellValue::Array {
        rows: 2,
        cols: 1,
        values: vec![
            CellValue::Text("Tree".into()),
            CellValue::Text("Apple".into()),
        ],
    };
    let f = CoreFunctions;
    assert_eq!(f.call("DSUM", &[db.clone(), CellValue::Text("Yield".into()), crit.clone()]), Some(CellValue::Number(34.0)));
    assert_eq!(f.call("DAVERAGE", &[db.clone(), CellValue::Text("Yield".into()), crit.clone()]), Some(CellValue::Number(17.0)));
    assert_eq!(f.call("DCOUNT", &[db.clone(), CellValue::Text("Yield".into()), crit.clone()]), Some(CellValue::Number(2.0)));
    assert_eq!(f.call("DMAX", &[db.clone(), CellValue::Text("Yield".into()), crit.clone()]), Some(CellValue::Number(20.0)));
    assert_eq!(f.call("DMIN", &[db.clone(), CellValue::Text("Yield".into()), crit.clone()]), Some(CellValue::Number(14.0)));
    assert_eq!(f.call("DPRODUCT", &[db.clone(), CellValue::Text("Yield".into()), crit.clone()]), Some(CellValue::Number(280.0)));
    assert_eq!(f.call("DGET", &[db.clone(), CellValue::Text("Yield".into()), crit.clone()]), Some(CellValue::Error(CellError::Num)));

    let rkeys = CellValue::Array {
        rows: 4,
        cols: 1,
        values: vec![
            CellValue::Text("A".into()), CellValue::Text("B".into()),
            CellValue::Text("A".into()), CellValue::Text("B".into()),
        ],
    };
    let ckeys = CellValue::Array {
        rows: 4,
        cols: 1,
        values: vec![
            CellValue::Text("Q1".into()), CellValue::Text("Q1".into()),
            CellValue::Text("Q2".into()), CellValue::Text("Q1".into()),
        ],
    };
    let vals = CellValue::Array {
        rows: 4,
        cols: 1,
        values: vec![
            CellValue::Number(10.0), CellValue::Number(5.0),
            CellValue::Number(20.0), CellValue::Number(15.0),
        ],
    };
    let gb = f.call("GROUPBY", &[rkeys.clone(), vals.clone(), CellValue::Text("SUM".into())]).unwrap();
    assert_eq!(
        gb,
        CellValue::Array {
            rows: 3,
            cols: 2,
            values: vec![
                CellValue::Text("A".into()), CellValue::Number(30.0),
                CellValue::Text("B".into()), CellValue::Number(20.0),
                CellValue::Text("Total".into()), CellValue::Number(50.0),
            ],
        }
    );
    let pb = f.call("PIVOTBY", &[rkeys, ckeys, vals, CellValue::Text("SUM".into())]).unwrap();
    assert_eq!(
        pb,
        CellValue::Array {
            rows: 4,
            cols: 4,
            values: vec![
                CellValue::Text("".into()), CellValue::Text("Q1".into()), CellValue::Text("Q2".into()), CellValue::Text("Total".into()),
                CellValue::Text("A".into()), CellValue::Number(10.0), CellValue::Number(20.0), CellValue::Number(30.0),
                CellValue::Text("B".into()), CellValue::Number(20.0), CellValue::Text("".into()), CellValue::Number(20.0),
                CellValue::Text("Total".into()), CellValue::Number(30.0), CellValue::Number(20.0), CellValue::Number(50.0),
            ],
        }
    );
}

#[test]
fn let_and_lambda_respect_lexical_shadowing() {
    use calc_graph::FunctionHandler;
    use functions_core::{eval_with_core_functions, CoreFunctions};
    let eval_sub = |s: &str| eval_with_core_functions(s);
    // Regression #8: inner LET / LAMBDA parameters must shadow outer LET bindings.
    assert_eq!(
        CoreFunctions.eval_special_formula("=LET(x,2,LET(x,3,x))", &eval_sub),
        Some(CellValue::Number(3.0))
    );
    assert_eq!(
        CoreFunctions.eval_special_formula("=LET(x,2,LAMBDA(x,x+1)(3))", &eval_sub),
        Some(CellValue::Number(4.0))
    );
    assert_eq!(
        CoreFunctions.eval_special_formula("=LET(x,2,LET(x,x+1,x))", &eval_sub),
        Some(CellValue::Number(3.0))
    );
}
