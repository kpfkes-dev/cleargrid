# Specification: `legacy-formats`

Status: Draft for `firewall` review
References: `[MS-XLS]` (BIFF8 RK number encoding & record framing), `[MS-XLSB]` (binary OOXML record primitives), ISO/IEC 26300 (`.ods` value typing), RFC 4180 (CSV), SpreadsheetML 2003 XML, ClearGrid `parity-invariants.md`.

## 1. Purpose
`legacy-formats` provides zero-UI, `#![forbid(unsafe_code)]` clean-room parsers and importers for non-`.xlsx` spreadsheet formats and interactive CSV/TSV/Fixed-Width import primitives.

## 2. CSV / TSV / Fixed-Width Import Engine
- **Encoding detection:**
  - `EF BB BF` -> `Utf8Bom`
  - `FF FE` -> `Utf16Le`
  - `FE FF` -> `Utf16Be`
  - Valid UTF-8 without BOM -> `Utf8`
  - Invalid UTF-8 byte sequence -> `Windows1251OrLatin1`
- **Delimiter auto-detection:** Scores candidate delimiters (`,`, `;`, `\t`, `|`) across sample lines outside double-quoted spans; selects the delimiter with highest consistent per-row column count (> 1).
- **RFC 4180 CSV parser:** Handles quoted fields, escaped quotes `""`, embedded delimiters, embedded CRLF/LF newlines inside quotes, and trailing empty fields (`a,b,` -> 3 cells).
- **Type inference:** Maps empty -> `Empty`, `TRUE`/`FALSE` (case-insensitive) -> `Bool`, finite numeric tokens (normalizing `-0.0 -> +0.0`, rejecting `NaN`/`Inf` as `Text`) -> `Number`, otherwise `Text`.
- **Fixed-width slicer:** Splits each line by caller-provided column widths (UTF-8 char boundaries) and trims trailing ASCII whitespace.

## 3. SpreadsheetML 2003 XML Reader
- Enforces `xlsx_io::validate_xml_safety` (rejects `<!DOCTYPE` and `<!ENTITY` — XXE protection).
- Extracts `<Worksheet ss:Name="...">`, `<Row>`, `<Cell>`, and `<Data ss:Type="...">` (`Number`, `Boolean`, `String`, `Error`, `DateTime`).
- Preserves exact error codes via `engine_core::parse_error_code`.
- Unescapes XML entities (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`, numeric refs).

## 4. `[MS-XLS]` BIFF8 RK Number & Record Primitives
- **RK 32-bit packed number decoding (`[MS-XLS]` §2.5.122):**
  - Bit 0 (`fX100`): divide resulting value by `100.0`.
  - Bit 1 (`fInt`): if `1`, bits `2..32` are a signed 30-bit integer (`raw as i32 >> 2`). If `0`, bits `2..32` form the top 30 bits of an IEEE-754 `f64` (`((raw & 0xFFFF_FFFC) as u64) << 32`).
  - Output passes through `engine_core::CellValue::number` (`-0.0 -> +0.0`, subnormal -> `+0.0`).
- **BIFF8 record framing:** Reads `(record_id: u16, length: u16, payload: &[u8])` with strict bounds checks (zero panics on truncated/fuzzed input).

## 5. `[MS-XLSB]` & `.ods` Support
- **ODS cell value typing:** Maps `office:value-type` (`float`, `currency`, `percentage`, `boolean`, `string`, `date`) cleanly into `CellValue`.
- **XLSB variable-length record header:** Decodes 1–2 byte record IDs and 1–4 byte VLQ sizes per `[MS-XLSB]` §2.1.4 with bounds checks.
- Full multi-stream OLE2 CFB container reader for `.xls` and full ZIP DEFLATE container decoding for `.ods`/`.xlsb` depend on `[ ] gap: xlsx-agile-encryption-deflate` (scheduled next right after `legacy-formats`).
