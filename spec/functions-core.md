# Specification: `functions-core`

Status: Draft for `firewall` review
References: ECMA-376 Part 1 (§18.17.7 Functions), IEEE-754, ClearGrid `parity-invariants.md`.

## 1. Purpose
`functions-core` implements the built-in worksheet function registry (`FunctionRegistry`) implementing `calc_graph::FunctionHandler`. It has zero UI dependencies and `#![forbid(unsafe_code)]`.

## 2. Core Parity Rules
- Function name dispatch is ASCII case-insensitive (`sum` == `SUM`).
- Unknown function names return `None` from `FunctionHandler::call`, causing `calc-graph` to emit `#NAME?`.
- **Strict error propagation:** Scalar functions propagate the first error argument (`#NULL!`, `#DIV/0!`, `#VALUE!`, `#REF!`, `#NAME?`, `#NUM!`, `#N/A`, `#SPILL!`, `#CALC!`). `IFERROR`, `IFNA`, `ISERROR`, `ISERR`, `ISNA`, and `ERROR.TYPE` explicitly intercept errors per spec.
- **IEEE-754 hygiene:** All numeric outputs pass through `CellValue::number` (`-0.0 -> +0.0`, `NaN`/`±Inf -> #NUM!`, subnormal -> `+0.0`).
- **Date serials:** `DATE` uses the 1900 date system (`serial 1 = 1900-01-01`, preserving legacy slot `60 = 1900-02-29`; `1900-03-01 = 61`). `DATE(1900, 2, 29)` returns `60`.
- **Wildcard matching:** Used by `COUNTIF`, `SUMIF`, `MATCH` (exact mode), and `VLOOKUP`/`HLOOKUP`/`XLOOKUP` where applicable: `*` matches 0+ chars, `?` matches 1 char, `~` escapes `*`, `?`, `~`. Case-insensitive ASCII matching.
- **Criteria parsing:** Supports numeric literals, text literals, and comparison prefixes (`=`, `<>`, `<`, `<=`, `>`, `>=`).
- **Compatibility aliases:** `CONCATENATE`, `STDEV`, `VAR`, `PERCENTILE`, `QUARTILE`, `RANK` map cleanly to canonical equivalents.

## 3. Initial Implemented Categories (Zero Stubs)
1. **Math/Trig:** `SUM`, `PRODUCT`, `ABS`, `SIGN`, `INT`, `TRUNC`, `ROUND`, `ROUNDUP`, `ROUNDDOWN`, `CEILING`, `FLOOR`, `MOD`, `QUOTIENT`, `POWER`, `SQRT`, `EXP`, `LN`, `LOG`, `LOG10`, `SIN`, `COS`, `TAN`, `ASIN`, `ACOS`, `ATAN`, `ATAN2`, `PI`, `DEGREES`, `RADIANS`, `FACT`, `EVEN`, `ODD`, `GCD`, `LCM`, `MIN`, `MAX`, `MEDIAN`.
2. **Statistical:** `AVERAGE`, `COUNT`, `COUNTA`, `COUNTBLANK`, `COUNTIF`, `SUMIF`, `AVERAGEIF`, `STDEV.S`, `STDEV.P`, `STDEV`, `VAR.S`, `VAR.P`, `VAR`, `PERCENTILE.INC`, `PERCENTILE`, `QUARTILE.INC`, `QUARTILE`, `RANK.EQ`, `RANK`, `LARGE`, `SMALL`.
3. **Logical:** `IF`, `IFS`, `AND`, `OR`, `NOT`, `XOR`, `IFERROR`, `IFNA`, `SWITCH`.
4. **Text:** `LEN`, `LEFT`, `RIGHT`, `MID`, `LOWER`, `UPPER`, `PROPER`, `TRIM`, `CLEAN`, `CONCAT`, `CONCATENATE`, `TEXTJOIN`, `FIND`, `SEARCH`, `SUBSTITUTE`, `REPLACE`, `REPT`, `EXACT`, `VALUE`, `TEXTBEFORE`, `TEXTAFTER`, `TEXTSPLIT`, `CHAR`, `CODE`, `UNICODE`, `UNICHAR`.
5. **Date/Time:** `DATE`, `YEAR`, `MONTH`, `DAY`, `TIME`, `HOUR`, `MINUTE`, `SECOND`, `DAYS`, `EOMONTH`, `EDATE`, `WEEKDAY`, `ISOWEEKNUM`.
6. **Financial:** `PV`, `FV`, `PMT`, `NPER`, `NPV`, `IRR`, `SLN`, `DDB`.
7. **Info:** `ISBLANK`, `ISERR`, `ISERROR`, `ISLOGICAL`, `ISNA`, `ISNONTEXT`, `ISNUMBER`, `ISTEXT`, `TYPE`, `ERROR.TYPE`, `N`, `NA`.
8. **Lookup & Dynamic Arrays:** `INDEX`, `MATCH`, `VLOOKUP`, `HLOOKUP`, `XLOOKUP`, `XMATCH`, `SEQUENCE`, `UNIQUE`, `SORT`, `FILTER`, `TAKE`, `DROP`, `VSTACK`, `HSTACK`, `TRANSPOSE`, `TOCOL`, `TOROW`, `FLATTEN`.
9. **Bitwise / Engineering:** `BITAND`, `BITOR`, `BITXOR`, `BITLSHIFT`, `BITRSHIFT`, `DEC2BIN`, `DEC2HEX`, `BIN2DEC`, `HEX2DEC`, `CONVERT`.
10. **Subtotals:** `SUBTOTAL` (function_num `1..=11` and `101..=111`).

## 4. Known Long-Tail Gap Tracking
Remaining functions to reach the 478+ full ECMA-376/modern catalog (e.g., Bessel, regex PCRE2, `GROUPBY`/`PIVOTBY`, `LET`/`LAMBDA`, `FILTERXML`, `WEBSERVICE`, `IMPORTTEXT`/`IMPORTCSV`, full distribution families, bond/coupon financial suite) are explicitly tracked as a separate `ROADMAP.md` gap item `[ ] gap: functions-core-extended-478` so zero stubs exist inside `crates/functions-core`.
