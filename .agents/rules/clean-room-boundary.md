---
trigger: always_on
description: "Enforce clean-room legal hygiene and strict analyst/builder isolation."
---
# Clean-Room Boundary
1. Use only public specs (ECMA-376, [MS-XLS], [MS-XLSB], ISO/IEC 26300, IEEE-754, CLDR) and black-box observations.
2. Reject any spec in `spec/` containing copied proprietary source code or copyrighted UI copy.
3. Keep branding, crate names, icons, and themes original (`cleargrid`); match workflow/muscle memory cleanly.
4. Author all locale files in `locales/` freshly from scratch or public CLDR data.
5. Update `ROADMAP.md` (`[ ]` -> `[/]` -> `[x]`) only after fresh verified tool output.
