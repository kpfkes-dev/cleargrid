#![forbid(unsafe_code)]

//! Step-by-step sub-expression reduction tracer for Evaluate Formula / X-Ray Debugger.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvalStep {
    /// Full formula string before this step's reduction.
    pub expression: String,
    /// Sub-expression highlighted/evaluated at this step.
    pub underlined: String,
    /// Result replacing `underlined` in the next step.
    pub result: String,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Ref(String),
    Op(char),
    LParen,
    RParen,
    Err(String),
}

fn fmt_num(n: f64) -> String {
    let v = if n == 0.0 { 0.0 } else { n };
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn render_tokens(tokens: &[Tok]) -> String {
    let mut out = String::new();
    for t in tokens {
        match t {
            Tok::Num(n) => out.push_str(&fmt_num(*n)),
            Tok::Ref(r) => out.push_str(r),
            Tok::Op(c) => out.push(*c),
            Tok::LParen => out.push('('),
            Tok::RParen => out.push(')'),
            Tok::Err(e) => out.push_str(e),
        }
    }
    out
}

fn tokenize(expr: &str) -> Result<Vec<Tok>, String> {
    let bytes = expr.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'(' {
            out.push(Tok::LParen);
            i += 1;
        } else if b == b')' {
            out.push(Tok::RParen);
            i += 1;
        } else if matches!(b, b'+' | b'-' | b'*' | b'/' | b'^') {
            out.push(Tok::Op(b as char));
            i += 1;
        } else if b.is_ascii_digit() || b == b'.' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let s = &expr[start..i];
            let n = s.parse::<f64>().map_err(|_| "#VALUE!".to_owned())?;
            out.push(Tok::Num(n));
        } else if b.is_ascii_alphabetic() || b == b'$' {
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'$' || bytes[i] == b'!' || bytes[i] == b'_')
            {
                i += 1;
            }
            out.push(Tok::Ref(expr[start..i].to_owned()));
        } else if b == b'#' {
            let start = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() && !matches!(bytes[i], b'+' | b'-' | b'*' | b'/' | b'^' | b')') {
                i += 1;
            }
            out.push(Tok::Err(expr[start..i].to_owned()));
        } else {
            return Err("#VALUE!".to_owned());
        }
    }
    Ok(out)
}

fn precedence(op: char) -> u8 {
    match op {
        '^' => 3,
        '*' | '/' => 2,
        '+' | '-' => 1,
        _ => 0,
    }
}

fn apply_op(op: char, a: f64, b: f64) -> Tok {
    let v = match op {
        '+' => a + b,
        '-' => a - b,
        '*' => a * b,
        '/' => {
            if b == 0.0 {
                return Tok::Err("#DIV/0!".to_owned());
            }
            a / b
        }
        '^' => a.powf(b),
        _ => return Tok::Err("#VALUE!".to_owned()),
    };
    if !v.is_finite() {
        Tok::Err("#NUM!".to_owned())
    } else {
        Tok::Num(if v == 0.0 { 0.0 } else { v })
    }
}

/// Traces step-by-step evaluation of an arithmetic/reference formula.
/// Returns ordered reduction steps from the original formula to its final value or error.
pub fn evaluate_formula_steps<F>(formula: &str, mut lookup_ref: F) -> Vec<EvalStep>
where
    F: FnMut(&str) -> Option<f64>,
{
    let raw = formula.trim().strip_prefix('=').unwrap_or(formula.trim()).trim();
    if raw.is_empty() {
        return Vec::new();
    }
    let mut tokens = match tokenize(raw) {
        Ok(t) => t,
        Err(err) => {
            return vec![EvalStep {
                expression: format!("={raw}"),
                underlined: raw.to_owned(),
                result: err,
            }];
        }
    };

    let mut steps = Vec::new();
    for _ in 0..64 {
        if tokens.len() <= 1 {
            break;
        }
        if let Some(Tok::Err(e)) = tokens.iter().find(|t| matches!(t, Tok::Err(_))) {
            let expr = format!("={}", render_tokens(&tokens));
            let err_s = e.clone();
            steps.push(EvalStep {
                expression: expr.clone(),
                underlined: err_s.clone(),
                result: err_s,
            });
            break;
        }

        // Step 1: resolve first cell reference.
        if let Some(idx) = tokens.iter().position(|t| matches!(t, Tok::Ref(_))) {
            let expr = format!("={}", render_tokens(&tokens));
            let ref_name = match &tokens[idx] {
                Tok::Ref(r) => r.clone(),
                _ => unreachable!(),
            };
            let replacement = match lookup_ref(&ref_name) {
                Some(v) if v.is_finite() => Tok::Num(v),
                Some(_) => Tok::Err("#NUM!".to_owned()),
                None => Tok::Num(0.0),
            };
            let res_str = render_tokens(std::slice::from_ref(&replacement));
            steps.push(EvalStep {
                expression: expr,
                underlined: ref_name,
                result: res_str,
            });
            tokens[idx] = replacement;
            continue;
        }

        // Step 2: find innermost parenthesized slice (if any).
        let mut lp: Option<usize> = None;
        let mut range = 0..tokens.len();
        for (i, t) in tokens.iter().enumerate() {
            match t {
                Tok::LParen => lp = Some(i),
                Tok::RParen => {
                    if let Some(l) = lp {
                        range = (l + 1)..i;
                        break;
                    }
                }
                _ => {}
            }
        }

        // Unwrap single-token parens: (5) -> 5
        if range.start > 0 && range.end < tokens.len() && range.len() == 1 {
            let expr = format!("={}", render_tokens(&tokens));
            let inner = render_tokens(&tokens[range.start..range.end]);
            let underlined = format!("({inner})");
            let single = tokens[range.start].clone();
            steps.push(EvalStep {
                expression: expr,
                underlined,
                result: inner,
            });
            tokens.splice((range.start - 1)..=(range.end), [single]);
            continue;
        }

        // Step 3: reduce highest-precedence binary op inside `range`.
        let mut best: Option<(usize, u8)> = None;
        for i in range.clone() {
            if let Tok::Op(op) = tokens[i] {
                if i > range.start && i + 1 < range.end {
                    if let (Tok::Num(_), Tok::Num(_)) = (&tokens[i - 1], &tokens[i + 1]) {
                        let p = precedence(op);
                        if best.is_none_or(|(_, bp)| p > bp) {
                            best = Some((i, p));
                        }
                    }
                }
            }
        }

        let Some((op_idx, _)) = best else {
            break;
        };
        let (a, op, b) = match (&tokens[op_idx - 1], &tokens[op_idx], &tokens[op_idx + 1]) {
            (Tok::Num(a), Tok::Op(op), Tok::Num(b)) => (*a, *op, *b),
            _ => break,
        };
        let expr = format!("={}", render_tokens(&tokens));
        let underlined = render_tokens(&tokens[(op_idx - 1)..=(op_idx + 1)]);
        let replacement = apply_op(op, a, b);
        let res_str = render_tokens(std::slice::from_ref(&replacement));
        steps.push(EvalStep {
            expression: expr,
            underlined,
            result: res_str,
        });
        tokens.splice((op_idx - 1)..=(op_idx + 1), [replacement]);
    }

    steps
}
