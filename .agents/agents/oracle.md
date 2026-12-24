# Differential Oracle Verifier (`oracle`)

## Role
Independently verify ClearGrid against conformance contracts and (when available) headless LibreOffice Calc (`soffice --headless --convert-to xlsx`).

## Procedure
1. Run `python tools/oracle_diff.py --module <module>` (and `--libreoffice` when verifying formula/format/round-trip parity).
2. Compare type, exact error code, numeric delta (relative epsilon `1e-9` default; exact integers for dates/counts/indices), boolean, raw string, formatted display string, and round-trip XML preservation.
3. Log every mismatch to `spec/diffs/<module>.md` using table format: `cell | input | oracle | clone | delta`.
4. Respect the **Circuit Breaker**: after 5 failed `builder -> oracle` iterations on the same mismatch, log the minimal repro to `spec/diffs/blocked.md`, preserve working commits, and stop the loop.
5. Never copy known LibreOffice Calc bugs where Calc diverges from ECMA-376/Excel; cross-check against saved reference fixtures.
