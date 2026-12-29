# ClearGrid — Dirty XLSX Corpus 100 Report (Issue #2)

Generated: `2026-12-29 13:30:54`  
Clean-room stress corpus: 100 generated `.xlsx` books (10 categories x 10), 
no third-party proprietary files. `EXCEL.EXE` (COM, `CorruptLoad=0`) is used only as a black-box oracle.

## Summary

- **100 / 100** opened in ClearGrid without errors (panics: 0)
- **100 / 100** round-tripped to `.xlsx` in ClearGrid
- **100 / 100** round-tripped files opened in live `EXCEL.EXE` (`CorruptLoad=0`)
- **98 / 100** matched on key formula values (ClearGrid vs Excel original oracle, plus round-trip value preservation)
- **68 / 90** display-comparable files matched on key formula display text (strict; 10 load sheets and 1 unopened file skipped; host Excel locale included)
- Original generated inputs opened in Excel: **100 / 100** (oracle baseline sanity check)
- Headless ClearGrid sweep wall time: `93.2s`; Excel COM sweep: `31.8s`

## Root causes (grouped)

| Root cause | Files affected | Example file | Exact evidence |
|---|---:|---|---|
| Display: host Excel locale (comma decimal/thousands, localized TRUE) vs ClearGrid en-US formatting (values equal) | 13 | `008_merged_table_structured.xlsx` | `Merged!D2: cg_display='157.5' vs excel='157,5'` |
| Display: date/time/duration number formats not applied to formula results (raw serial; negative dates not shown as ####) | 7 | `033_date1904_system_basic.xlsx` | `Dates!A1: cg_display='0' vs excel='1904-01-01'` |
| INDIRECT/OFFSET range and missing-reference semantics differ (`SUM(INDIRECT(range))` -> `#REF!`, blank ref Empty vs 0) | 2 | `015_indirect_variants.xlsx` | `Data!C2: cg={'type': 'error', 'value': '#REF!'} vs excel={'type': 'number', 'value': 150.0} (raw='=SUM(INDIRECT("A1:A5"))', xl_formula='=SUM(INDIRECT("A1:A5"))')` |

Note: a single workbook can belong to more than one root-cause class (e.g. `050` combines structured table refs and hidden-row `SUBTOTAL(109)`).

## Per-category outcome

| Category | Open CG | Round-trip saved | Excel open | Formula values match |
|---|---:|---:|---:|---:|
| charts | 10/10 | 10/10 | 10/10 | 10/10 |
| dates | 10/10 | 10/10 | 10/10 | 10/10 |
| dynamic | 10/10 | 10/10 | 10/10 | 10/10 |
| errors | 10/10 | 10/10 | 10/10 | 10/10 |
| features | 10/10 | 10/10 | 10/10 | 10/10 |
| load | 10/10 | 10/10 | 10/10 | 10/10 |
| merged | 10/10 | 10/10 | 10/10 | 10/10 |
| shared_cross | 10/10 | 10/10 | 10/10 | 8/10 |
| structures | 10/10 | 10/10 | 10/10 | 10/10 |
| unicode | 10/10 | 10/10 | 10/10 | 10/10 |

## Per-file summary

| # | File | Category | CG open | CG save | Excel open | Values match | Root causes |
|---|---|---|---:|---:|---:|---:|---|
| 001 | `001_merged_formula_top.xlsx` | merged | OK | OK | OK | MATCH |  |
| 002 | `002_merged_styles_borders.xlsx` | merged | OK | OK | OK | MATCH |  |
| 003 | `003_merged_formula_refs.xlsx` | merged | OK | OK | OK | MATCH |  |
| 004 | `004_merged_hidden_rows_subtotal.xlsx` | merged | OK | OK | OK | MATCH |  |
| 005 | `005_merged_big_block_sizes.xlsx` | merged | OK | OK | OK | MATCH |  |
| 006 | `006_merged_unicode_wrap_richish.xlsx` | merged | OK | OK | OK | MATCH |  |
| 007 | `007_merged_cf_dv.xlsx` | merged | OK | OK | OK | MATCH |  |
| 008 | `008_merged_table_structured.xlsx` | merged | OK | OK | OK | MATCH | display_locale |
| 009 | `009_merged_chart_anchor.xlsx` | merged | OK | OK | OK | MATCH |  |
| 010 | `010_merged_multi_sheet.xlsx` | merged | OK | OK | OK | MATCH |  |
| 011 | `011_shared_formula_chain_60.xlsx` | shared_cross | OK | OK | OK | MATCH |  |
| 012 | `012_reverse_chain_60.xlsx` | shared_cross | OK | OK | OK | MATCH |  |
| 013 | `013_cross_5_sheets_chain.xlsx` | shared_cross | OK | OK | OK | MATCH |  |
| 014 | `014_cross_10_sheets_3d.xlsx` | shared_cross | OK | OK | OK | MATCH |  |
| 015 | `015_indirect_variants.xlsx` | shared_cross | OK | OK | OK | DIFF | indirect_offset |
| 016 | `016_offset_variants.xlsx` | shared_cross | OK | OK | OK | DIFF | indirect_offset |
| 017 | `017_index_match_variants.xlsx` | shared_cross | OK | OK | OK | MATCH |  |
| 018 | `018_shared_2d_blocks.xlsx` | shared_cross | OK | OK | OK | MATCH |  |
| 019 | `019_defined_names_cross_shared.xlsx` | shared_cross | OK | OK | OK | MATCH |  |
| 020 | `020_mixed_refs_50chain.xlsx` | shared_cross | OK | OK | OK | MATCH |  |
| 021 | `021_dyn_sequence_xlfn.xlsx` | dynamic | OK | OK | OK | MATCH |  |
| 022 | `022_dyn_sequence_plain.xlsx` | dynamic | OK | OK | OK | MATCH |  |
| 023 | `023_dyn_sort_xlfn.xlsx` | dynamic | OK | OK | OK | MATCH |  |
| 024 | `024_dyn_sort_unique_xlfn.xlsx` | dynamic | OK | OK | OK | MATCH |  |
| 025 | `025_dyn_filter_xlfn.xlsx` | dynamic | OK | OK | OK | MATCH |  |
| 026 | `026_dyn_unique_xlfn.xlsx` | dynamic | OK | OK | OK | MATCH |  |
| 027 | `027_dyn_spill_blocked_xlfn.xlsx` | dynamic | OK | OK | OK | MATCH |  |
| 028 | `028_dyn_spill_blocked_corner.xlsx` | dynamic | OK | OK | OK | MATCH |  |
| 029 | `029_dyn_spill_chain_ref.xlsx` | dynamic | OK | OK | OK | MATCH |  |
| 030 | `030_dyn_mixed_plain_and_xlfn.xlsx` | dynamic | OK | OK | OK | MATCH |  |
| 031 | `031_date1900_epoch_bounds.xlsx` | dates | OK | OK | OK | MATCH |  |
| 032 | `032_date1900_leap_bug.xlsx` | dates | OK | OK | OK | MATCH |  |
| 033 | `033_date1904_system_basic.xlsx` | dates | OK | OK | OK | MATCH | display_datetime_fmt |
| 034 | `034_date1904_cross_sheet.xlsx` | dates | OK | OK | OK | MATCH |  |
| 035 | `035_negative_dates.xlsx` | dates | OK | OK | OK | MATCH | display_datetime_fmt |
| 036 | `036_negative_durations.xlsx` | dates | OK | OK | OK | MATCH | display_datetime_fmt |
| 037 | `037_locale_numfmts.xlsx` | dates | OK | OK | OK | MATCH | display_datetime_fmt |
| 038 | `038_date_arithmetic_functions.xlsx` | dates | OK | OK | OK | MATCH | display_datetime_fmt |
| 039 | `039_time_serial_fractions.xlsx` | dates | OK | OK | OK | MATCH | display_datetime_fmt |
| 040 | `040_date1904_negative_mixed.xlsx` | dates | OK | OK | OK | MATCH | display_datetime_fmt |
| 041 | `041_cf_color_scale.xlsx` | features | OK | OK | OK | MATCH | display_locale |
| 042 | `042_cf_data_bar_icon_set.xlsx` | features | OK | OK | OK | MATCH | display_locale |
| 043 | `043_cf_formula_rules.xlsx` | features | OK | OK | OK | MATCH |  |
| 044 | `044_autofilter_hidden_rows_cols.xlsx` | features | OK | OK | OK | MATCH | display_locale |
| 045 | `045_freeze_hidden_sheets.xlsx` | features | OK | OK | OK | MATCH |  |
| 046 | `046_dv_comments_hyperlinks.xlsx` | features | OK | OK | OK | MATCH |  |
| 047 | `047_tables_listobjects.xlsx` | features | OK | OK | OK | MATCH |  |
| 048 | `048_row_col_sizes_outline.xlsx` | features | OK | OK | OK | MATCH |  |
| 049 | `049_cf_multiple_priority.xlsx` | features | OK | OK | OK | MATCH |  |
| 050 | `050_features_kitchen_sink.xlsx` | features | OK | OK | OK | MATCH | display_locale |
| 051 | `051_rich_shared_strings.xlsx` | unicode | OK | OK | OK | MATCH |  |
| 052 | `052_rich_inline_strings.xlsx` | unicode | OK | OK | OK | MATCH |  |
| 053 | `053_unicode_scripts.xlsx` | unicode | OK | OK | OK | MATCH |  |
| 054 | `054_emoji_surrogates.xlsx` | unicode | OK | OK | OK | MATCH |  |
| 055 | `055_xml_escaping_text_formulas.xlsx` | unicode | OK | OK | OK | MATCH |  |
| 056 | `056_formula_quotes_newlines.xlsx` | unicode | OK | OK | OK | MATCH |  |
| 057 | `057_sheet_names_unicode_quoted.xlsx` | unicode | OK | OK | OK | MATCH |  |
| 058 | `058_rtl_sheet_arabic.xlsx` | unicode | OK | OK | OK | MATCH |  |
| 059 | `059_long_strings_and_spaces.xlsx` | unicode | OK | OK | OK | MATCH |  |
| 060 | `060_unicode_comments_names_charts.xlsx` | unicode | OK | OK | OK | MATCH |  |
| 061 | `061_empty_sheets.xlsx` | structures | OK | OK | OK | MATCH |  |
| 062 | `062_sparse_huge_range.xlsx` | structures | OK | OK | OK | MATCH |  |
| 063 | `063_extreme_row_col_sizes.xlsx` | structures | OK | OK | OK | MATCH |  |
| 064 | `064_four_side_borders_styles.xlsx` | structures | OK | OK | OK | MATCH |  |
| 065 | `065_comments_hyperlinks_many.xlsx` | structures | OK | OK | OK | MATCH |  |
| 066 | `066_data_validations_all.xlsx` | structures | OK | OK | OK | MATCH |  |
| 067 | `067_tables_totals_formulas.xlsx` | structures | OK | OK | OK | MATCH | display_locale |
| 068 | `068_hidden_veryhidden_sheets_3d.xlsx` | structures | OK | OK | OK | MATCH |  |
| 069 | `069_named_ranges_3d_multi.xlsx` | structures | OK | OK | OK | MATCH |  |
| 070 | `070_structures_kitchen_sink.xlsx` | structures | OK | OK | OK | MATCH |  |
| 071 | `071_chart_bar_multi_series.xlsx` | charts | OK | OK | OK | MATCH | display_locale |
| 072 | `072_chart_line_blanks_text.xlsx` | charts | OK | OK | OK | MATCH |  |
| 073 | `073_chart_pie_unicode.xlsx` | charts | OK | OK | OK | MATCH | display_locale |
| 074 | `074_chart_two_on_sheet.xlsx` | charts | OK | OK | OK | MATCH | display_locale |
| 075 | `075_chart_cross_sheet.xlsx` | charts | OK | OK | OK | MATCH | display_locale |
| 076 | `076_chart_many_series.xlsx` | charts | OK | OK | OK | MATCH | display_locale |
| 077 | `077_chart_error_source.xlsx` | charts | OK | OK | OK | MATCH |  |
| 078 | `078_chart_unicode_sheet.xlsx` | charts | OK | OK | OK | MATCH |  |
| 079 | `079_chart_hidden_data_anchors.xlsx` | charts | OK | OK | OK | MATCH |  |
| 080 | `080_chart_dirty_combined.xlsx` | charts | OK | OK | OK | MATCH | display_locale |
| 081 | `081_error_div0_iferror.xlsx` | errors | OK | OK | OK | MATCH |  |
| 082 | `082_error_na_value.xlsx` | errors | OK | OK | OK | MATCH |  |
| 083 | `083_error_ref_name.xlsx` | errors | OK | OK | OK | MATCH |  |
| 084 | `084_error_num_null.xlsx` | errors | OK | OK | OK | MATCH |  |
| 085 | `085_cycle_two_cells.xlsx` | errors | OK | OK | OK | MATCH |  |
| 086 | `086_cycle_three_sheets.xlsx` | errors | OK | OK | OK | MATCH |  |
| 087 | `087_cycle_iterative_self_range.xlsx` | errors | OK | OK | OK | MATCH |  |
| 088 | `088_error_propagation_ranges.xlsx` | errors | OK | OK | OK | MATCH |  |
| 089 | `089_error_text_compare_functions.xlsx` | errors | OK | OK | OK | MATCH | display_locale |
| 090 | `090_error_array_spill.xlsx` | errors | OK | OK | OK | MATCH |  |
| 091 | `091_load_10000rows.xlsx` | load | OK | OK | OK | MATCH |  |
| 092 | `092_load_12000rows.xlsx` | load | OK | OK | OK | MATCH |  |
| 093 | `093_load_15000rows.xlsx` | load | OK | OK | OK | MATCH |  |
| 094 | `094_load_18000rows.xlsx` | load | OK | OK | OK | MATCH |  |
| 095 | `095_load_20000rows.xlsx` | load | OK | OK | OK | MATCH |  |
| 096 | `096_load_25000rows_2formula.xlsx` | load | OK | OK | OK | MATCH |  |
| 097 | `097_load_30000rows_2formula.xlsx` | load | OK | OK | OK | MATCH |  |
| 098 | `098_load_35000rows_2formula.xlsx` | load | OK | OK | OK | MATCH |  |
| 099 | `099_load_40000rows_2formula.xlsx` | load | OK | OK | OK | MATCH |  |
| 100 | `100_load_50000rows_2formula.xlsx` | load | OK | OK | OK | MATCH |  |

Detailed raw JSON (every file, every probe, every error): `tmp/xlsx_corpus/results.json` (gitignored scratch).
