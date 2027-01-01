#![forbid(unsafe_code)]

use formula_parser::{parse_formula, ParseError};

fn sexp(f: &str) -> String {
    parse_formula(f).expect("expected valid formula").format_sexp()
}

#[test]
fn literals_and_string_escaping() {
    assert_eq!(sexp("=42"), "42");
    assert_eq!(sexp("=3.14"), "3.14");
    assert_eq!(sexp("=.5"), "0.5");
    assert_eq!(sexp("=1.5e-2"), "0.015");
    assert_eq!(sexp("=true"), "TRUE");
    assert_eq!(sexp("=FALSE"), "FALSE");
    assert_eq!(sexp("=\"hello\""), "\"hello\"");
    assert_eq!(sexp("=\"say \"\"hi\"\"\""), "\"say \\\"hi\\\"\"");
    assert_eq!(sexp("=#div/0!"), "#DIV/0!");
    assert_eq!(sexp("=#SPILL!"), "#SPILL!");
}

#[test]
fn spreadsheet_operator_precedence() {
    assert_eq!(sexp("=-2^2"), "(^ (- 2) 2)");
    assert_eq!(sexp("=--3"), "(- (- 3))");
    assert_eq!(sexp("=2^3^2"), "(^ (^ 2 3) 2)");
    assert_eq!(sexp("=50%^2"), "(^ (% 50) 2)");
    assert_eq!(sexp("=1+2*3"), "(+ 1 (* 2 3))");
    assert_eq!(sexp("=(1+2)*3"), "(* (+ 1 2) 3)");
    assert_eq!(sexp("=8/4*2"), "(* (/ 8 4) 2)");
    assert_eq!(sexp("=1+2&3"), "(& (+ 1 2) 3)");
    assert_eq!(sexp("=\"a\"&\"b\"=\"ab\""), "(= (& \"a\" \"b\") \"ab\")");
    assert_eq!(sexp("=1<>2"), "(<> 1 2)");
    assert_eq!(sexp("=1<=2"), "(<= 1 2)");
    assert_eq!(sexp("=1>=2"), "(>= 1 2)");
    assert_eq!(sexp("=+5"), "(+ 5)");
    assert_eq!(sexp("=2*-3"), "(* 2 (- 3))");
}

#[test]
fn references_union_intersection_and_dynamic_ops() {
    assert_eq!(sexp("=A1"), "A1");
    assert_eq!(sexp("=$B$5"), "$B$5");
    assert_eq!(sexp("=A1:B10"), "(: A1 B10)");
    assert_eq!(sexp("=A1:C3 B2:D4"), "(ISCT (: A1 C3) (: B2 D4))");
    assert_eq!(sexp("=(A1:A5,C1:C5)"), "(UNION (: A1 A5) (: C1 C5))");
    assert_eq!(sexp("=Sheet1!A1"), "Sheet1!A1");
    assert_eq!(sexp("='Q1 ''26'!$A$1:$B$2"), "(: 'Q1 ''26'!$A$1 $B$2)");
    assert_eq!(sexp("=Sheet1:Sheet3!A1:B2"), "(: Sheet1:Sheet3!A1 B2)");
    assert_eq!(sexp("=@A1:A10"), "(@ (: A1 A10))");
    assert_eq!(sexp("=A1#"), "(# A1)");
}

#[test]
fn arrays_functions_structured_refs_and_errors() {
    assert_eq!(sexp("={1,2;3,4}"), "{1,2;3,4}");
    assert_eq!(sexp("={-1,\"a\";TRUE,#N/A}"), "{-1,\"a\";TRUE,#N/A}");
    assert_eq!(sexp("=sum(A1:A5, 10)"), "(SUM (: A1 A5) 10)");
    assert_eq!(sexp("=now()"), "(NOW)");
    assert_eq!(sexp("=IF(A1,,3)"), "(IF A1 _ 3)");
    assert_eq!(sexp("=UNKNOWNFN(1,2)"), "(UNKNOWNFN 1 2)");
    assert_eq!(sexp("=TaxRate*10"), "(* TaxRate 10)");
    assert_eq!(sexp("=Sales[Amount]"), "Sales[Amount]");
    assert_eq!(sexp("=[@Price]"), "[@Price]");
    assert_eq!(sexp("=Sales[[#Totals],[Amount]]"), "Sales[[#Totals],[Amount]]");
    assert_eq!(sexp("=Sales[#All]"), "Sales[#All]");
    assert_eq!(sexp("=Sales[[#This Row],[Qty]]"), "Sales[[#This Row],[Qty]]");

    assert!(matches!(parse_formula("="), Err(ParseError::Empty)));
    assert!(matches!(parse_formula("=1+"), Err(ParseError::Syntax(_))));
    assert!(matches!(parse_formula("=SUM(1,2"), Err(ParseError::Syntax(_))));
    assert!(matches!(parse_formula("=\"abc"), Err(ParseError::Syntax(_))));
    assert!(matches!(parse_formula("={1,2;3}"), Err(ParseError::Syntax(_))));
    assert!(matches!(parse_formula("={}"), Err(ParseError::Syntax(_))));
}

#[test]
fn rejects_excessive_nesting_depth_without_stack_overflow() {
    let n = 20_000usize;
    let deep_parens = format!("={}1{}", "(".repeat(n), ")".repeat(n));
    assert!(matches!(parse_formula(&deep_parens), Err(ParseError::Syntax(_))));

    let deep_calls = format!("={}1{}", "SUM(".repeat(500), ")".repeat(500));
    assert!(matches!(parse_formula(&deep_calls), Err(ParseError::Syntax(_))));

    let deep_unary = format!("={}1", "-".repeat(1_000));
    assert!(matches!(parse_formula(&deep_unary), Err(ParseError::Syntax(_))));

    // Regression #1: postfix `%` chains must enforce MAX_PARSE_DEPTH.
    let deep_percent = format!("=1{}", "%".repeat(129));
    assert!(matches!(parse_formula(&deep_percent), Err(ParseError::Syntax(_))));
    let ok_percent = format!("=1{}", "%".repeat(128));
    assert!(parse_formula(&ok_percent).is_ok());

    // Reasonable nesting within MAX_PARSE_DEPTH still parses.
    let ok_parens = format!("={}1{}", "(".repeat(32), ")".repeat(32));
    assert!(parse_formula(&ok_parens).is_ok());
}

#[test]
fn parses_whole_row_references_and_intersections() {
    assert_eq!(sexp("=1:1"), "(: 1 1)");
    assert_eq!(sexp("=$1:$1"), "(: $1 $1)");
    assert_eq!(sexp("=SUM(1:5)"), "(SUM (: 1 5))");
    assert_eq!(sexp("=Sheet1!1:1"), "(: Sheet1!1 1)");
    assert_eq!(sexp("=Sheet1!$1:$5"), "(: Sheet1!$1 $5)");
    assert_eq!(sexp("='Q1 ''26'!1:2"), "(: 'Q1 ''26'!1 2)");
    assert_eq!(sexp("=A:A 1:1"), "(ISCT (: A A) (: 1 1))");
    assert_eq!(sexp("=1:5 B:D"), "(ISCT (: 1 5) (: B D))");
    assert!(parse_formula("=1 2").is_err());
    assert!(parse_formula("=Sheet1!1").is_err());
    assert!(parse_formula("=Sheet1!1.5:2").is_err());
    assert!(parse_formula("=Sheet1!0:1").is_err());
}
