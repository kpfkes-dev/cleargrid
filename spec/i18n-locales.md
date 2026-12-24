# Specification: `i18n-locales`

Status: Draft for `firewall` review
References: ECMA-376 Part 1 (§18.17 Canonical English Formula Storage), Unicode CLDR (Separators & BiDi Directionality), ClearGrid `parity-invariants.md`.

## 1. Purpose
`i18n-locales` enforces the strict boundary between **canonical English ECMA-376 formula storage** (`,` arg separator, `.` decimal point, English function tokens) and **localized display/input** across world languages, scripts, and RTL layouts. It has zero UI dependencies and `#![forbid(unsafe_code)]`.

## 2. Core Parity Invariants
- Internal storage and `.xlsx` XML ALWAYS use canonical English tokens (`SUM`, `IF`, `VLOOKUP`, `,`, `.`).
- `canonicalize_formula(localize_formula(f, L), L) == f` (exact bidirectional round-trip for supported tokens and separators).
- Translation is **token-aware**:
  - Content inside double-quoted string literals `"..."` (including `""` escapes) MUST NOT be modified.
  - Content inside single-quoted sheet names `'...'` (including `''` escapes) MUST NOT be modified.
  - Identifiers immediately followed by `(` are translated as function names (ASCII/Unicode case-insensitive lookup, returning canonical uppercase when canonicalizing).
  - Non-function identifiers (cell refs like `A1`, defined names like `TaxRate`) MUST NOT be translated.
  - Numeric decimal points swap strictly inside number tokens (`. <-> ,` for comma-decimal locales).
  - Function argument separators swap strictly outside quotes (`, <-> ;` for semicolon-arg locales).
  - Array literal column separators swap strictly inside `{...}` (`, <-> \` when `array_column == '\'`).

## 3. Supported Initial Locale Packs (100% UI Key Parity)
- `en` (English, LTR, `.` / `,` / `,`)
- `ru` (Russian, LTR, `,` / ` ` / `;`, array_col `\`)
- `uk` (Ukrainian, LTR, `,` / ` ` / `;`, array_col `\`)
- `de` (German, LTR, `,` / `.` / `;`, array_col `\`)
- `fr` (French, LTR, `,` / ` ` / `;`, array_col `\`)
- `es` (Spanish, LTR, `,` / `.` / `;`, array_col `\`)
- `ar` (Arabic, **RTL**, `.` / `,` / `,`)
- `ja` (Japanese, LTR, `.` / `,` / `,`)
- `zh` (Chinese Simplified, LTR, `.` / `,` / `,`)

All UI strings in `locales/*.json` are freshly authored original labels (zero copied copyrighted vendor strings). Every bundled pack MUST achieve **100% UI key parity** against `locales/en.json`.

## 4. Directionality & Number Formatting
- `is_rtl("ar")` returns `true`; LTR locales return `false`.
- `format_number_locale(value, decimals, locale)` applies the locale's decimal point and thousands grouping separator (`-0.0` normalized to `+0.0`).
