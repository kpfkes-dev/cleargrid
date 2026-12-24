# Specification: `formula-parser`

Status: Draft for `firewall` review
References: ECMA-376 Part 1 (§18.17.2 Formula Syntax, §18.17.2.4 Operator Precedence, §18.17.2.5 Structured References), ClearGrid `parity-invariants.md`.

## 1. Purpose
`formula-parser` tokenizes and parses canonical English ECMA-376 formulas (`,` argument separator, `.` decimal point, `;` array row separator, `,` array column separator) into a typed, deterministic AST (`Expr`). It has zero UI dependencies and `#![forbid(unsafe_code)]`.

## 2. Entry Normalization
- A leading `=` is optional when calling `parse_formula`. If present, it is consumed once.
- Empty or whitespace-only input returns `ParseError::Empty`.
- Leading/trailing whitespace around the formula is ignored.

## 3. Tokenization (Lexer)
- **Numbers:** ASCII digits with optional decimal point and optional scientific exponent (`1`, `3.14`, `.5`, `1e5`, `2.5E-3`, `1.`).
- **Strings:** Double-quoted `"..."`; doubled `""` inside a string unescapes to a literal `"`. Unterminated string -> `ParseError::Syntax`.
- **Booleans:** ASCII case-insensitive `TRUE` / `FALSE` (only when not immediately followed by `(` or identifier continuation).
- **Error literals:** Exact 9 codes from `engine-core` (`#NULL!`, `#DIV/0!`, `#VALUE!`, `#REF!`, `#NAME?`, `#NUM!`, `#N/A`, `#SPILL!`, `#CALC!`), ASCII case-insensitive.
- **Quoted sheet prefix:** `'Sheet Name'!` with `''` unescaped to `'`. Unterminated quote -> `ParseError::Syntax`.
- **Identifiers / Functions / Refs:** `[A-Za-z_\\][A-Za-z0-9_.\\]*`.
  - When followed by `(` -> function call name (stored canonical uppercase ASCII).
  - When matching A1 cell reference (`$A$1`, `A1`, `XFD1048576`) -> cell reference.
  - Otherwise -> defined name / identifier (if unresolved at eval time, evaluator emits `#NAME?`, NOT a syntax error).
- **Structured references:** `TableName[...]` or local `[...]` supporting nested brackets for sections: `[#All]`, `[#Data]`, `[#Headers]`, `[#Totals]`, `[#This Row]`, `[@Col]`, `[[Col1]:[Col2]]`.
- **Operators & Punctuation:**
  - `:` (range), single space between primary/range operands (intersection), `,` (union inside parenthesized reference context; argument separator inside function calls; column separator inside array literals)
  - `@` (implicit intersection prefix)
  - `#` (dynamic array spill range postfix, e.g., `A1#`)
  - Unary `+`, `-`
  - Postfix `%`
  - `^`, `*`, `/`, `+`, `-`, `&`
  - Comparisons: `=`, `<>`, `<`, `>`, `<=`, `>=`
  - Delimiters: `(`, `)`, `{`, `}`, `;`, `!`

## 4. Operator Precedence (Highest to Lowest)
1. Primary: literals, cell/sheet/3D refs, structured refs, defined names, function calls, parenthesized expressions `(expr)`, array literals `{...}`
2. Reference range `:` (left-associative)
3. Reference intersection ` ` (single/multi whitespace between reference-capable expressions, left-associative)
4. Reference union `,` (inside parenthesized expressions, e.g. `(A1:A5,C1:C5)`)
5. Implicit intersection prefix `@` (right-associative prefix)
6. Spill range postfix `#` (e.g., `A1#`, `OFFSET(...)#`)
7. Unary prefix `-`, `+` (right-associative, **binds tighter than `^`**, so `-2^2` parses as `(-2)^2 = 4`, and `--3` parses as `-(-3)`)
8. Postfix percent `%` (binds tighter than `^`, so `50%^2` parses as `(50%)^2 = 0.25`)
9. Exponentiation `^` (left-associative in spreadsheet parity: `2^3^2` parses as `(2^3)^2 = 64`)
10. Multiplicative `*`, `/` (left-associative)
11. Additive `+`, `-` (left-associative)
12. String concatenation `&` (left-associative)
13. Comparisons `=`, `<>`, `<`, `>`, `<=`, `>=` (left-associative, all equal precedence)

## 5. Array Literals
- Enclosed in `{ ... }`.
- Columns separated by `,`, rows separated by `;`.
- Elements must be constants (number, string, boolean, error literal, or unary `+`/`-` applied to a number).
- Ragged rows (different column counts) or empty array literals `{}` -> `ParseError::Syntax`.

## 6. Function Calls & Missing Arguments
- `FUNC(arg1, arg2, ...)` supports zero arguments (`NOW()`), and omitted/empty arguments (`IF(A1,,3)`, `INDEX(A1:B2,,2)`) represented as `Expr::Missing`.
- Unclosed parenthesis -> `ParseError::Syntax`.

## 7. Sheet & 3D References
- `Sheet1!A1`, `'Q1 ''26'!$B$2:$C$5`, `Sheet1:Sheet3!A1:B2`, `'Sales Q1':'Sales Q3'!A1:A10`.
- Parsed into `RefTarget` preserving sheet prefix(es) and unescaped sheet names.
- Out-of-bounds A1 coordinates (`XFE1`, `A1048577`) produce `#REF!` error node or `ParseError::InvalidRef` (explicitly distinguished from syntax errors).

## 8. `#NAME?` vs Syntax Error
- Bare unknown identifiers (`FOO`, `MY_MISSING_NAME`) and unknown function calls (`UNKNOWNFN(1, 2)`) MUST parse cleanly as valid AST nodes (`Name` / `FuncCall`), leaving `#NAME?` resolution to `calc-graph`/`functions-core`.
- Malformed grammar (`1+`, `SUM(1,2`, `"unterminated`, `{1,2;3}`, `=`) MUST return `ParseError::Syntax`.
- For constant-only numeric/string/bool expressions, the crate provides a canonical `format_sexp` AST serializer so oracle tests verify exact grouping and precedence without depending on `calc-graph`.
