# Specification: `xlsx-io`

Status: Draft for `firewall` review
References: ECMA-376 5th Edition Parts 1 (ML Reference), 2 (OPC), 3 (MCE), and 4 (Transitional), ClearGrid `parity-invariants.md`, Section 10 Security Guardrails.

## 1. Purpose
`xlsx-io` provides lossless, security-hardened ECMA-376 `.xlsx` / `.xltx` package read/write and XML serialization/deserialization. It has zero UI dependencies and `#![forbid(unsafe_code)]`.

## 2. Untrusted Input Security Constraints (Mandatory)
Every `.xlsx`/`.xltx` archive and XML part MUST be treated as untrusted input:
1. **Path traversal protection:** Reject any ZIP entry name containing `..` path segments, leading `/` or `\`, drive prefixes (`C:`), or null bytes (`\0`).
2. **Zip-bomb protection:** Enforce explicit configurable limits (`max_entries`, `max_entry_uncompressed_bytes`, `max_total_uncompressed_bytes`, `max_compression_ratio`). Default caps: `10_000` entries, `64 MiB` per entry, `256 MiB` total, ratio `100:1`. Reject archives exceeding limits before allocating buffers.
3. **XXE / DTD protection:** Reject any XML payload containing `<!DOCTYPE`, `<!ENTITY`, or external entity declarations.
4. **Canonical formula storage:** Formulas inside `<f>` elements are ALWAYS stored as canonical English ECMA-376 tokens (no leading `=`). Cached evaluated values are stored separately inside `<v>`.

## 3. Lossless OPC Package Round-Trip
- Preserves unknown/unmodeled OOXML parts byte-for-byte in `passthrough_parts` (e.g., `xl/charts/*`, `xl/drawings/*`, `xl/theme/*`, `xl/comments*`, `xl/threadedComments/*`, `xl/tables/*`, `xl/xmlMaps.xml`, custom XML parts, relationships).
- Preserves `xl/metadata.xml` (`cm` dynamic-array cell metadata flags even on scalar returns).
- Preserves workbook flags: `date1904`, sheet order, sheet visibility (`visible`, `hidden`, `veryHidden`), defined names (workbook- and sheet-scoped).
- Preserves worksheet structures: cell types (`n`, `s`, `inlineStr`, `str`, `b`, `e`), formulas `<f>` separate from cached values `<v>`, shared string table (`xl/sharedStrings.xml`), merge cells (`<mergeCell ref="..."/>`), hyperlinks, hidden rows/columns, and exact IEEE-754 17-digit numeric round-trip representation.

## 4. Template & Archive Contract
- Supports `.xlsx` (`application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml`) and `.xltx` (`application/vnd.openxmlformats-officedocument.spreadsheetml.template.main+xml`) content types.
- Pure-Rust ZIP reader/writer validates CRC-32 checksums on read and writes valid ZIP central directory headers.
- Note on encrypted packages & streaming DEFLATE: ECMA-376 Agile Encryption (AES-256 / SHA-512) and full DEFLATE decompression codec integration are tracked explicitly in `ROADMAP.md` as `[ ] gap: xlsx-agile-encryption-deflate` so zero stubs exist inside `crates/xlsx-io`.

## 5. XML Escaping & Value Semantics
- Escapes `&`, `<`, `>`, `"`, `'` on write and unescapes `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;` plus numeric character references (`&#...;`, `&#x...;`) on read.
- Normalizes `-0.0` to `+0.0`; rejects `NaN`/`±Inf` in numeric `<v>` tags (maps to `#NUM!`).
- Exact 9 error codes (`#NULL!`, `#DIV/0!`, `#VALUE!`, `#REF!`, `#NAME?`, `#NUM!`, `#N/A`, `#SPILL!`, `#CALC!`) round-trip verbatim inside `t="e"`.
- Preserves leading/trailing spaces in `<t xml:space="preserve">...</t>`.
