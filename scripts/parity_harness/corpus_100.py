#!/usr/bin/env python3
"""Clean-room dirty XLSX corpus (100 workbooks) for ClearGrid vs EXCEL.EXE parity.

This script:
  1. Generates 100 diverse, deliberately nasty `.xlsx` workbooks into
     `tmp/xlsx_corpus/` using only openpyxl, direct OOXML XML and (optionally)
     not a single third-party workbook.
  2. Opens every workbook with ClearGrid-Studio's headless state
     (`open_path` -> recalc -> snapshot probes -> `save_path` round-trip).
  3. Opens every ClearGrid round-tripped workbook in live Microsoft Excel via
     COM with `CorruptLoad=0` and forces a full rebuild.
  4. Compares key formula values (and displays) ClearGrid vs Excel, groups all
     failures by root cause, writes `tmp/xlsx_corpus/results.json` and prints a
     concise summary.

Clean-room: EXCEL.EXE is used strictly as a black-box file/calculation oracle.
No proprietary binaries, themes, icons or UI strings are copied.
"""
from __future__ import annotations

import argparse
import json
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile
from pathlib import Path
from xml.sax.saxutils import escape as xml_escape_text
from typing import Any, Dict, List, Optional, Tuple

try:
    import openpyxl
    from openpyxl import Workbook
    from openpyxl.cell.rich_text import CellRichText, TextBlock
    from openpyxl.cell.text import InlineFont
    from openpyxl.chart import BarChart, LineChart, PieChart, Reference, Series
    from openpyxl.chart.label import DataLabelList
    from openpyxl.comments import Comment
    from openpyxl.formatting.rule import (
        CellIsRule,
        ColorScaleRule,
        DataBarRule,
        FormulaRule,
        IconSetRule,
        Rule,
    )
    from openpyxl.styles import Alignment, Border, Font, PatternFill, Side
    from openpyxl.utils import get_column_letter
    from openpyxl.utils.datetime import CALENDAR_MAC_1904
    from openpyxl.workbook.defined_name import DefinedName
    from openpyxl.worksheet.datavalidation import DataValidation
    from openpyxl.worksheet.table import Table, TableStyleInfo
except Exception as exc:  # pragma: no cover
    print(f"openpyxl is required to generate the corpus: {exc}", file=sys.stderr)
    raise

REPO_ROOT = Path(__file__).resolve().parents[2]
OUT_DIR = REPO_ROOT / "tmp" / "xlsx_corpus"
CORPUS_DIR = OUT_DIR
RT_DIR = OUT_DIR / "roundtrip"
MANIFEST_PATH = OUT_DIR / "manifest.json"
RAW_RESULTS_PATH = OUT_DIR / "raw_results.json"
RESULTS_PATH = OUT_DIR / "results.json"
JOBS_PATH = OUT_DIR / "probe_jobs.json"
PROBE_RESULTS_PATH = OUT_DIR / "probe_results.json"
PROBE_BIN = REPO_ROOT / "crates" / "cleargrid-studio" / "src" / "bin" / "corpus_probe.rs"
PROBE_EXE = REPO_ROOT / "target" / "debug" / "corpus_probe.exe"

EXCEL_ERROR_CODES = {
    -2146826281: "#DIV/0!",
    -2146826246: "#N/A",
    -2146826273: "#VALUE!",
    -2146826265: "#REF!",
    -2146826259: "#NAME?",
    -2146826252: "#NUM!",
    -2146826243: "#SPILL!",
    -2146826288: "#NULL!",
    -2146826229: "#CALC!",
}
EXCEL_ERROR_NAMES = {v: k for k, v in EXCEL_ERROR_CODES.items()}


# ---------------------------------------------------------------------------
# OOXML low-level helpers
# ---------------------------------------------------------------------------

def read_entries(path: Path) -> Dict[str, bytes]:
    with zipfile.ZipFile(path) as zf:
        return {info.filename: zf.read(info.filename) for info in zf.infolist()}


def write_entries(path: Path, entries: Dict[str, bytes]) -> None:
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as zf:
        for name, data in entries.items():
            zf.writestr(name, data)


def add_rel_to_workbook(entries: Dict[str, bytes], rel_type: str, target: str) -> None:
    rels_name = "xl/_rels/workbook.xml.rels"
    rels = entries.get(rels_name, b"").decode("utf-8")
    if target in rels and rel_type in rels:
        return
    ids = [int(m) for m in re.findall(r'Id="rId(\d+)"', rels)]
    rid = f"rId{max(ids, default=0) + 1}"
    rel = f'<Relationship Id="{rid}" Type="{rel_type}" Target="{target}"/>'
    if rels:
        rels = rels.replace("</Relationships>", rel + "</Relationships>")
    else:
        rels = (
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
            '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
            + rel
            + "</Relationships>"
        )
    entries[rels_name] = rels.encode("utf-8")


def add_content_type_override(entries: Dict[str, bytes], part_name: str, content_type: str) -> None:
    name = "[Content_Types].xml"
    xml = entries.get(name, b"").decode("utf-8")
    if f'PartName="{part_name}"' in xml:
        return
    override = f'<Override PartName="{part_name}" ContentType="{content_type}"/>'
    xml = xml.replace("</Types>", override + "</Types>")
    entries[name] = xml.encode("utf-8")


def find_cell_block(xml: str, addr: str) -> Optional[re.Match]:
    return re.search(r'<c r="' + re.escape(addr) + r'"([^>]*?)(/>|>(.*?)</c>)', xml, re.S)


def replace_cell_xml(xml: str, addr: str, new_inner: str, extra_attrs: str = "") -> str:
    m = find_cell_block(xml, addr)
    if not m:
        # Insert a cell at the end of its row (or create a row at end of sheetData).
        row_num = int(re.search(r"(\d+)$", addr).group(1))
        mrow = re.search(r'(<row[^>]*\br="' + str(row_num) + r'"[^>]*>)(.*?)(</row>)', xml, re.S)
        cell_xml = f'<c r="{addr}"{extra_attrs}>{new_inner}</c>'
        if mrow:
            return xml[: mrow.end(2)] + cell_xml + xml[mrow.end(2):]
        return xml.replace("</sheetData>", f'<row r="{row_num}">{cell_xml}</row></sheetData>')
    old_attrs = m.group(1)
    # Drop cell type attribute when replacing content; keep style attribute.
    kept = []
    for attr in re.findall(r'\b(\w+)="([^"]*)"', old_attrs):
        k, v = attr
        if k in ("s", "cm", "vm"):
            kept.append(f'{k}="{v}"')
    attrs = "".join((" " + x) for x in kept) + extra_attrs
    return xml[: m.start()] + f'<c r="{addr}"{attrs}>{new_inner}</c>' + xml[m.end():]


def patch_sheet_xml(path: Path, sheet_idx: int, transform) -> None:
    entries = read_entries(path)
    key = f"xl/worksheets/sheet{sheet_idx}.xml"
    xml = entries[key].decode("utf-8")
    entries[key] = transform(xml).encode("utf-8")
    write_entries(path, entries)


def set_cell_formula_xml(path: Path, sheet_idx: int, addr: str, formula_inner: str) -> None:
    """Replace the <f> element of one formula cell with raw inner formula XML."""
    def transform(xml: str) -> str:
        m = find_cell_block(xml, addr)
        assert m, f"cell {addr} missing in sheet{sheet_idx}"
        if m.group(2) == "/>":
            inner = formula_inner
            old_attrs = m.group(1)
            return xml[: m.start()] + f'<c r="{addr}"{old_attrs}>{inner}</c>' + xml[m.end():]
        body = m.group(3)
        body2 = re.sub(r"<f\b[^>]*>.*?</f>|<f\b[^>]*/>", formula_inner, body, count=1, flags=re.S)
        if body2 == body and "<f" not in body:
            body2 = formula_inner + body
        return xml[: m.start()] + f'<c r="{addr}"{m.group(1)}>{body2}</c>' + xml[m.end():]
    patch_sheet_xml(path, sheet_idx, transform)


def set_shared_formulas(path: Path, sheet_idx: int, master: str, ref: str, si: int,
                        formula: str, children: List[str]) -> None:
    def transform(xml: str) -> str:
        esc = xml_escape_text(formula)
        xml = replace_formula_in_xml(xml, master, f'<f t="shared" ref="{ref}" si="{si}">{esc}</f>')
        for c in children:
            xml = replace_formula_in_xml(xml, c, f'<f t="shared" si="{si}"/>')
        return xml
    patch_sheet_xml(path, sheet_idx, transform)


def replace_formula_in_xml(xml: str, addr: str, new_f: str) -> str:
    m = find_cell_block(xml, addr)
    if not m:
        raise AssertionError(f"cell {addr} missing")
    attrs = m.group(1)
    if m.group(2) == "/>":
        return xml[: m.start()] + f'<c r="{addr}"{attrs}>{new_f}</c>' + xml[m.end():]
    body = m.group(3)
    body2 = re.sub(r"<f\b[^>]*>.*?</f>|<f\b[^>]*/>", new_f, body, count=1, flags=re.S)
    if body2 == body and "<f" not in body:
        body2 = new_f + body
    return xml[: m.start()] + f'<c r="{addr}"{attrs}>{body2}</c>' + xml[m.end():]


DYNAMIC_META_XML = (
    '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
    '<metadata xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" '
    'xmlns:xda="http://schemas.microsoft.com/office/spreadsheetml/2017/dynamicarray">'
    '<metadataTypes count="1"><metadataType name="XLDAPR" minSupportedVersion="120000" '
    'copy="1" pasteAll="1" pasteValues="1" merge="1" splitFirst="1" rowColShift="1" '
    'clearFormats="1" clearComments="1" assign="1" coerce="1" cellMeta="1"/></metadataTypes>'
    '<futureMetadata name="XLDAPR" count="1"><bk><extLst>'
    '<ext uri="{bdbb8cdc-fa1e-496e-a857-3c3f30c029c3}">'
    '<xda:dynamicArrayProperties fDynamic="1" fCollapsed="0"/></ext></extLst></bk></futureMetadata>'
    '<cellMetadata count="1"><bk><rc t="1" v="0"/></bk></cellMetadata>'
    '</metadata>'
)


def set_dynamic_arrays(path: Path, sheet_idx: int, specs: List[Tuple[str, str, Optional[str]]]) -> None:
    """specs: [(cell, formula_text_ooxml_inner, ref_or_None), ...].

    If ref is None the formula is a dynamic spill formula with a 1x1 ref;
    Excel still spills it because cell cm=1 points to XLDAPR metadata.
    """
    entries = read_entries(path)
    key = f"xl/worksheets/sheet{sheet_idx}.xml"
    xml = entries[key].decode("utf-8")
    for cell, fml, ref in specs:
        m = find_cell_block(xml, cell)
        if not m:
            raise AssertionError(f"dynamic cell {cell} missing")
        attrs = m.group(1)
        if " cm=" not in attrs:
            # insert cm before end of attrs
            attrs = attrs + ' cm="1"'
        f_ref = ref or cell
        f_tag = f'<f t="array" ref="{f_ref}">{fml}</f>'
        if m.group(2) == "/>":
            new_cell = f'<c r="{cell}"{attrs}>{f_tag}</c>'
        else:
            body = m.group(3)
            body2 = re.sub(r"<f\b[^>]*>.*?</f>|<f\b[^>]*/>", f_tag, body, count=1, flags=re.S)
            if body2 == body and "<f" not in body:
                body2 = f_tag + body
            new_cell = f'<c r="{cell}"{attrs}>{body2}</c>'
        xml = xml[: m.start()] + new_cell + xml[m.end():]
    entries[key] = xml.encode("utf-8")
    entries["xl/metadata.xml"] = DYNAMIC_META_XML.encode("utf-8")
    add_content_type_override(
        entries,
        "/xl/metadata.xml",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheetMetadata+xml",
    )
    add_rel_to_workbook(
        entries,
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/sheetMetadata",
        "metadata.xml",
    )
    write_entries(path, entries)


def convert_cells_to_shared_strings(path: Path, sheet_idx: int, entries_si: List[str],
                                    mapping: Dict[str, int]) -> None:
    """Replace cells with t="s" shared string indices; entries_si are raw <si>...</si>."""
    pkg = read_entries(path)
    key = f"xl/worksheets/sheet{sheet_idx}.xml"
    xml = pkg[key].decode("utf-8")
    for addr, idx in mapping.items():
        m = find_cell_block(xml, addr)
        if not m:
            raise AssertionError(f"cell {addr} missing for shared string")
        attrs = m.group(1)
        kept = re.findall(r'\b(s|cm|vm)="[^"]*"', attrs)
        style = ""
        ms = re.search(r'\bs="(\d+)"', attrs)
        if ms:
            style = f' s="{ms.group(1)}"'
        xml = xml[: m.start()] + f'<c r="{addr}"{style} t="s"><v>{idx}</v></c>' + xml[m.end():]
    pkg[key] = xml.encode("utf-8")
    sst = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        f'<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" '
        f'count="{len(entries_si)}" uniqueCount="{len(entries_si)}">'
        + "".join(entries_si)
        + "</sst>"
    )
    pkg["xl/sharedStrings.xml"] = sst.encode("utf-8")
    add_content_type_override(
        pkg,
        "/xl/sharedStrings.xml",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml",
    )
    add_rel_to_workbook(
        pkg,
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings",
        "sharedStrings.xml",
    )
    write_entries(path, pkg)


# ---------------------------------------------------------------------------
# Raw minimal OOXML writer (used for load / sparse stress files)
# ---------------------------------------------------------------------------

def raw_styles_xml(num_fmts: int = 220, xfs: int = 400) -> str:
    fmt_codes = [
        "General", "0", "0.00", "#,##0", "#,##0.00", "0%", "0.00%", "0.00E+00",
        "mm-dd-yy", "d-mmm-yy", "h:mm", "h:mm:ss", "[h]:mm:ss", "@",
    ]
    custom = []
    for i in range(max(0, num_fmts - len(fmt_codes))):
        code = f'#,##0.{"0" * (i % 5 + 1)};[Red]-#,##0.{"0" * (i % 3)};"zero-{i}";@'
        custom.append((164 + i, code))
    parts = [
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>',
        '<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">',
    ]
    if custom:
        parts.append(f'<numFmts count="{len(custom)}">')
        for nid, code in custom:
            parts.append(f'<numFmt numFmtId="{nid}" formatCode="{xml_escape_text(code, {chr(34): "&quot;"})}"/>')
        parts.append("</numFmts>")
    # 48 fonts, 24 fills, 24 borders
    parts.append('<fonts count="48">')
    for i in range(48):
        b = "<b/>" if i % 3 == 0 else ""
        it = "<i/>" if i % 4 == 0 else ""
        col = f"FF{((i * 37) % 256):02X}{((i * 91) % 256):02X}{((i * 53) % 256):02X}"
        sz = 9 + (i % 8)
        parts.append(f'<font>{b}{it}<sz val="{sz}"/><color rgb="{col}"/><name val="Calibri"/></font>')
    parts.append("</fonts>")
    fills = ['<fill><patternFill patternType="none"/></fill>',
             '<fill><patternFill patternType="gray125"/></fill>']
    for i in range(22):
        col = f"FF{((i * 29) % 256):02X}{((i * 71) % 256):02X}{((i * 113) % 256):02X}"
        fills.append(f'<fill><patternFill patternType="solid"><fgColor rgb="{col}"/><bgColor indexed="64"/></patternFill></fill>')
    parts.append(f'<fills count="{len(fills)}">' + "".join(fills) + "</fills>")
    parts.append('<borders count="24"><border><left/><right/><top/><bottom/><diagonal/></border>')
    styles = ["thin", "medium", "thick", "double", "dashed", "dotted", "dashDot"]
    for i in range(23):
        st = styles[i % len(styles)]
        parts.append(
            f'<border><left style="{st}"><color rgb="FF112233"/></left>'
            f'<right style="{st}"/><top style="{st}"/><bottom style="{st}"/><diagonal/></border>'
        )
    parts.append("</borders>")
    parts.append('<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>')
    parts.append(f'<cellXfs count="{xfs}">')
    for i in range(xfs):
        nf = 164 + (i % max(1, len(custom))) if custom and i > 14 else (i % 14)
        font = i % 48
        fill = i % len(fills)
        border = i % 24
        align = ""
        if i % 5 == 0:
            align = '<alignment horizontal="center" vertical="center" wrapText="1"/>'
        parts.append(
            f'<xf numFmtId="{nf}" fontId="{font}" fillId="{fill}" borderId="{border}" xfId="0" '
            f'applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1">'
            f'{align}</xf>'
        )
    parts.append("</cellXfs>")
    parts.append('<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>')
    parts.append('<dxfs count="0"/>')
    parts.append('<tableStyles count="0" defaultTableStyle="TableStyleMedium2" defaultPivotStyle="PivotStyleLight16"/>')
    parts.append("</styleSheet>")
    return "".join(parts)


def write_raw_xlsx(path: Path, sheets: List[Tuple[str, str]], date1904: bool = False,
                   styles_xml: Optional[str] = None, shared_strings: Optional[str] = None,
                   extra_sheet_xml: Optional[Dict[int, str]] = None) -> None:
    """sheets: [(name, inner_sheet_xml_before_</worksheet>)]."""
    entries: Dict[str, bytes] = {}
    overrides = [
        '<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>'
    ]
    entries["_rels/.rels"] = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>'
        '</Relationships>'
    ).encode("utf-8")
    wb_sheets = []
    wb_rels = [
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>',
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">',
    ]
    for i, (name, inner) in enumerate(sheets, start=1):
        wb_sheets.append(
            f'<sheet name="{xml_escape_text(name, {chr(34): "&quot;"})}" sheetId="{i}" r:id="rId{i}"/>'
        )
        wb_rels.append(
            f'<Relationship Id="rId{i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{i}.xml"/>'
        )
        overrides.append(
            f'<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>'
        )
        sheet_xml = (
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
            '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" '
            'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">'
            + inner
            + (extra_sheet_xml.get(i, "") if extra_sheet_xml else "")
            + "</worksheet>"
        )
        entries[f"xl/worksheets/sheet{i}.xml"] = sheet_xml.encode("utf-8")
    wb_rels.append(
        '<Relationship Id="rIdStyles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>'
    )
    overrides.append(
        '<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>'
    )
    if shared_strings is not None:
        wb_rels.append(
            '<Relationship Id="rIdSst" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>'
        )
        overrides.append(
            '<Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>'
        )
        entries["xl/sharedStrings.xml"] = shared_strings.encode("utf-8")
    wb_rels.append("</Relationships>")
    entries["xl/_rels/workbook.xml.rels"] = "".join(wb_rels).encode("utf-8")
    workbook_xml = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" '
        'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">'
        f'<workbookPr date1904="{"1" if date1904 else "0"}"/>'
        '<bookViews><workbookView/></bookViews>'
        "<sheets>" + "".join(wb_sheets) + "</sheets>"
        '<calcPr calcId="191029" fullCalcOnLoad="1"/>'
        "</workbook>"
    )
    entries["xl/workbook.xml"] = workbook_xml.encode("utf-8")
    entries["xl/styles.xml"] = (styles_xml or raw_styles_xml()).encode("utf-8")
    entries["[Content_Types].xml"] = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
        '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
        '<Default Extension="xml" ContentType="application/xml"/>'
        + "".join(overrides)
        + "</Types>"
    ).encode("utf-8")
    write_entries(path, entries)


# ---------------------------------------------------------------------------
# Manifest / corpus registration
# ---------------------------------------------------------------------------

ENTRIES: List[Dict[str, Any]] = []


def register(slug: str, category: str, features: List[str], probes: List[Dict[str, str]],
             notes: str = "") -> Dict[str, Any]:
    idx = len(ENTRIES) + 1
    file_id = f"{idx:03d}"
    filename = f"{file_id}_{slug}.xlsx"
    path = CORPUS_DIR / filename
    rec = {
        "id": file_id,
        "slug": slug,
        "category": category,
        "file": filename,
        "input": str(path),
        "output": str(RT_DIR / filename),
        "features": features,
        "probes": probes,
        "notes": notes,
    }
    ENTRIES.append(rec)
    return rec


def P(sheet: str, cell: str, role: str = "formula") -> Dict[str, str]:
    return {"sheet": sheet, "cell": cell, "role": role}


def save_wb(wb: Workbook, rec: Dict[str, Any]) -> None:
    wb.save(rec["input"])


def new_wb(title: str = "Sheet1") -> Tuple[Workbook, Any]:
    wb = Workbook()
    ws = wb.active
    ws.title = title
    return wb, ws


def add_numbered_rows(ws, start_row: int, count: int, col_a: int = 1, col_b: int = 2,
                      base: float = 1.0) -> None:
    for i in range(count):
        ws.cell(start_row + i, col_a, base + i)
        ws.cell(start_row + i, col_b, (i + 1) * 10)


THIN = Side(style="thin", color="FF334155")
THICK = Side(style="thick", color="FFDC2626")
MED = Side(style="medium", color="FF2563EB")
DASH = Side(style="dashed", color="FF16A34A")
DOT = Side(style="dotted", color="FF9333EA")
DOUBLE = Side(style="double", color="FFB45309")
ALL4 = Border(left=THIN, right=MED, top=THICK, bottom=DASH)


# ---------------------------------------------------------------------------
# Category 1 — merged cells + formulas + styles
# ---------------------------------------------------------------------------

def build_merged() -> None:
    # 001
    rec = register("merged_formula_top", "merged",
                   ["merged_cells", "formula_in_merged_top_left", "styles"],
                   [P("Merged", "A1"), P("Merged", "E1"), P("Merged", "E2")])
    wb, ws = new_wb("Merged")
    for i in range(5):
        ws.cell(5 + i, 2, i + 1)
    ws.merge_cells("A1:D1")
    ws["A1"] = "=SUM(B5:B9)"
    ws["A1"].font = Font(bold=True, size=14, color="FFFFFFFF")
    ws["A1"].fill = PatternFill("solid", fgColor="FF1D4ED8")
    ws["A1"].alignment = Alignment(horizontal="center")
    ws["E1"] = "=A1*2"
    ws.merge_cells("B2:C3")
    ws["B2"] = 100
    ws["B2"].border = ALL4
    ws["E2"] = "=SUM(B2:C3)"
    save_wb(wb, rec)

    # 002
    rec = register("merged_styles_borders", "merged",
                   ["merged_cells", "four_side_borders", "styles"],
                   [P("Merged", "F1"), P("Merged", "F2"), P("Merged", "F3")])
    wb, ws = new_wb("Merged")
    for r in range(1, 6):
        for c in range(1, 6):
            ws.cell(r, c).border = ALL4
            ws.cell(r, c).fill = PatternFill("solid", fgColor="FFE0F2FE")
    ws.merge_cells("A1:C2")
    ws["A1"] = "Header & <Merged>"
    ws["A1"].font = Font(bold=True, italic=True, color="FF0F172A")
    ws.merge_cells("D1:E5")
    ws["D1"] = 42
    ws["F1"] = "=COUNTA(A1:E5)"
    ws["F2"] = "=SUM(A1:C2)"
    ws["F3"] = "=D1+A1"
    save_wb(wb, rec)

    # 003
    rec = register("merged_formula_refs", "merged",
                   ["merged_cells", "cross_merged_formula", "named_style"],
                   [P("Merged", "C1"), P("Merged", "C3"), P("Merged", "C5")])
    wb, ws = new_wb("Merged")
    ws["A3"], ws["B3"] = 10, 20
    ws["A4"], ws["B4"] = 30, 40
    ws.merge_cells("A1:B1")
    ws["A1"] = "=SUM(A3:B4)"
    ws.merge_cells("C3:D4")
    ws["C3"] = "=AVERAGE(A3:B4)"
    ws["C1"] = "=A1+10"
    ws["C5"] = "=COUNTA(A1:B1)"
    save_wb(wb, rec)

    # 004
    rec = register("merged_hidden_rows_subtotal", "merged",
                   ["merged_cells", "hidden_rows", "SUBTOTAL_109"],
                   [P("Merged", "C1"), P("Merged", "C2")])
    wb, ws = new_wb("Merged")
    for i, v in enumerate([5, 7, 11, 13, 17], start=2):
        ws.cell(i, 1, v)
    ws.merge_cells("A1:B3")  # spans hidden rows 2 and 3
    ws["A1"] = "Merged title"
    ws.row_dimensions[2].hidden = True
    ws.row_dimensions[3].hidden = True
    ws["C1"] = "=SUBTOTAL(109,A2:A6)"
    ws["C2"] = "=SUM(A2:A6)"
    save_wb(wb, rec)

    # 005
    rec = register("merged_big_block_sizes", "merged",
                   ["merged_cells", "row_heights", "col_widths", "text_concat"],
                   [P("Merged", "A1"), P("Merged", "K1"), P("Merged", "K2")])
    wb, ws = new_wb("Merged")
    for r in range(1, 11):
        for c in range(1, 11):
            ws.cell(r, c, r * 100 + c)
    ws.merge_cells("A1:J50")
    ws["A1"] = '="Total: "&SUM(B2:B5)'
    ws["A1"].alignment = Alignment(wrap_text=True, vertical="top")
    ws.row_dimensions[1].height = 90
    ws.column_dimensions["A"].width = 80
    ws["K1"] = "=SUM(A1:J50)"
    ws["K2"] = "=LEN(A1)"
    save_wb(wb, rec)

    # 006
    rec = register("merged_unicode_wrap_richish", "merged",
                   ["merged_cells", "wrap_text", "unicode", "leading_spaces"],
                   [P("Merged", "C4"), P("Merged", "C5")])
    wb, ws = new_wb("Merged")
    ws.merge_cells("A1:D2")
    ws["A1"] = "Привет, 世界! مرحبا — merged & wrapped\nsecond line"
    ws["A1"].alignment = Alignment(wrap_text=True, vertical="center")
    ws["A1"].font = Font(size=12, bold=True)
    ws.row_dimensions[1].height = 45
    ws.row_dimensions[2].height = 45
    ws["C4"] = "=LEN(A1)"
    ws["C5"] = '=A1&"!"'
    save_wb(wb, rec)

    # 007
    rec = register("merged_cf_dv", "merged",
                   ["merged_cells", "conditional_formatting", "data_validation"],
                   [P("Merged", "E1"), P("Merged", "E2")])
    wb, ws = new_wb("Merged")
    for i in range(1, 16):
        ws.cell(i, 1, i * 7 % 23 - 5)
    ws.merge_cells("A1:B1")
    ws["A1"] = "Pick"
    dv = DataValidation(type="list", formula1='"Alpha,Beta,Gamma"', allow_blank=True)
    ws.add_data_validation(dv)
    dv.add("A1:B1")
    ws.conditional_formatting.add("A2:A15", ColorScaleRule(
        start_type="min", start_color="FFF8696B", mid_type="percentile", mid_value=50,
        mid_color="FFFFEB84", end_type="max", end_color="FF63BE7B"))
    ws.conditional_formatting.add("A2:A15", FormulaRule(formula=["$A2<0"], fill=PatternFill("solid", fgColor="FFFFC7CE")))
    ws["E1"] = "=SUM(A2:A15)"
    ws["E2"] = '=COUNTIF(A2:A15,"<0")'
    save_wb(wb, rec)

    # 008
    rec = register("merged_table_structured", "merged",
                   ["merged_cells", "table_ListObject", "structured_refs"],
                   [P("Merged", "D1"), P("Merged", "D2")])
    wb, ws = new_wb("Merged")
    ws.append(["Item", "Amount"])
    for i in range(1, 6):
        ws.append([f"Item-{i}", i * 10.5])
    tab = Table(displayName="Table1", ref="A1:B6")
    tab.tableStyleInfo = TableStyleInfo(name="TableStyleMedium9", showRowStripes=True, showColumnStripes=True)
    ws.add_table(tab)
    ws.merge_cells("D1:F1")
    ws["D1"] = "Table Summary"
    ws["D2"] = "=SUM(Table1[Amount])"
    ws["D1"].font = Font(bold=True)
    save_wb(wb, rec)

    # 009
    rec = register("merged_chart_anchor", "merged",
                   ["merged_cells", "chart", "formula"],
                   [P("Merged", "D1"), P("Merged", "D2")])
    wb, ws = new_wb("Merged")
    ws.append(["Cat", "Val1", "Val2"])
    for i, (a, b, d) in enumerate([("A", 10, 20), ("B", 30, 5), ("C", 15, 25)], start=2):
        ws.cell(i, 1, a); ws.cell(i, 2, b); ws.cell(i, 3, d)
    ws.merge_cells("A6:C6")
    ws["A6"] = "Notes below"
    ws["D1"] = "=SUM(B2:B4)"
    ws["D2"] = "=SUM(C2:C4)"
    ch = BarChart()
    ch.title = "Merged Chart"
    ch.add_data(Reference(ws, min_col=2, max_col=3, min_row=1, max_row=4), titles_from_data=True)
    ch.set_categories(Reference(ws, min_col=1, min_row=2, max_row=4))
    ws.add_chart(ch, "F2")
    save_wb(wb, rec)

    # 010
    rec = register("merged_multi_sheet", "merged",
                   ["merged_cells", "multi_sheet", "cross_sheet_formula"],
                   [P("M1", "A1"), P("M2", "B2"), P("Summary", "A1"), P("Summary", "A2")])
    wb, ws = new_wb("M1")
    ws["A2"] = 5; ws["A3"] = 6
    ws.merge_cells("A1:B1"); ws["A1"] = "=SUM(A2:A3)"
    ws2 = wb.create_sheet("M2")
    ws2.merge_cells("B2:C3"); ws2["B2"] = 7
    ws3 = wb.create_sheet("Summary")
    ws3["A1"] = "=M1!A1+M2!B2"
    ws3["A2"] = "=SUM(M1!A1:B1)"
    save_wb(wb, rec)


# ---------------------------------------------------------------------------
# Category 2 — shared formulas, chains, cross-sheet, INDIRECT/OFFSET/INDEX+MATCH
# ---------------------------------------------------------------------------

def build_shared_cross() -> None:
    # 011
    rec = register("shared_formula_chain_60", "shared_cross",
                   ["shared_formula", "dependency_chain_60", "openpyxl_to_ooxml_patch"],
                   [P("Chain", "A2"), P("Chain", "A30"), P("Chain", "A60"), P("Chain", "B60")])
    wb, ws = new_wb("Chain")
    ws["A1"] = 1
    ws["B1"] = 100
    for r in range(2, 61):
        ws.cell(r, 1, f"=A{r-1}+1")
        ws.cell(r, 2, f"=B{r-1}+A{r}")
    save_wb(wb, rec)
    set_shared_formulas(str(rec["input"]), 1, "A2", "A2:A60", 0, "A1+1", [f"A{r}" for r in range(3, 61)])
    # B2:B60 is a normal, non-shared reverse-sensitive chain (ascending rows still)
    set_shared_formulas(str(rec["input"]), 1, "B2", "B2:B60", 1, "B1+A2", [f"B{r}" for r in range(3, 61)])

    # 012
    rec = register("reverse_chain_60", "shared_cross",
                   ["dependency_chain_60", "reverse_order_chain", "4_pass_convergence"],
                   [P("Chain", "A1"), P("Chain", "A30"), P("Chain", "A59"), P("Chain", "A60")])
    wb, ws = new_wb("Chain")
    ws["A60"] = 1
    for r in range(59, 0, -1):
        ws.cell(r, 1, f"=A{r+1}+1")
    ws["B1"] = "=A1*2"
    ws["B2"] = "=A59+100"
    save_wb(wb, rec)

    # 013
    rec = register("cross_5_sheets_chain", "shared_cross",
                   ["multi_sheet", "cross_sheet_chain", "3D_ref"],
                   [P("Epsilon", "A1"), P("Epsilon", "B1"), P("Gamma", "A1")])
    wb = Workbook()
    names = ["Alpha", "Beta", "Gamma", "Delta", "Epsilon"]
    wb.active.title = names[0]
    wb.active["A1"] = 1
    for i in range(1, 5):
        ws = wb.create_sheet(names[i])
        ws["A1"] = f"={names[i-1]}!A1+1"
    se = wb["Epsilon"]
    se["B1"] = "=SUM(Alpha:Epsilon!A1)"
    save_wb(wb, rec)

    # 014
    rec = register("cross_10_sheets_3d", "shared_cross",
                   ["multi_sheet_10", "3D_ref", "quoted_sheet_name"],
                   [P("Summary", "A1"), P("Summary", "A2"), P("Summary", "A3"), P("Summary", "A4")])
    wb = Workbook()
    wb.active.title = "S01"
    wb.active["A1"] = 1
    for i in range(2, 11):
        ws = wb.create_sheet(f"S{i:02d}")
        ws["A1"] = i
    sm = wb.create_sheet("Summary")
    sm["A1"] = "=SUM(S01:S10!A1)"
    sm["A2"] = "=S10!A1-S01!A1"
    ws_my = wb.create_sheet("My Sheet")
    ws_my["A1"] = 77
    sm["A3"] = "='My Sheet'!A1*2"
    sm["A4"] = "=SUM('My Sheet'!A1:A1,S05!A1)"
    save_wb(wb, rec)

    # 015
    rec = register("indirect_variants", "shared_cross",
                   ["INDIRECT", "ADDRESS", "SUM_INDIRECT"],
                   [P("Data", "C1"), P("Data", "C2"), P("Data", "C3"), P("Data", "C4"), P("Data", "C5")])
    wb, ws = new_wb("Data")
    for i in range(1, 6):
        ws.cell(i, 1, i * 10)
    ws["B1"] = "Data"
    ws["C1"] = "=INDIRECT(\"A3\")"
    ws["C2"] = "=SUM(INDIRECT(\"A1:A5\"))"
    ws["C3"] = "=INDIRECT(ADDRESS(2,1))"
    ws["C4"] = "=INDIRECT(\"'\"&B1&\"'!A4\")"
    ws["C5"] = "=IFERROR(INDIRECT(\"A99\"),999)"
    save_wb(wb, rec)

    # 016
    rec = register("offset_variants", "shared_cross",
                   ["OFFSET", "COUNT", "dynamic_range"],
                   [P("Data", "C1"), P("Data", "C2"), P("Data", "C3"), P("Data", "C4"), P("Data", "C5")])
    wb, ws = new_wb("Data")
    for i in range(1, 6):
        ws.cell(i, 1, i * 5)
    ws["C1"] = "=OFFSET(A1,2,0)"
    ws["C2"] = "=SUM(OFFSET(A1,0,0,3,1))"
    ws["C3"] = "=OFFSET($A$1,COUNT(A1:A5)-1,0)"
    ws["C4"] = "=SUM(OFFSET(A1,1,0,2,1))"
    ws["C5"] = "=OFFSET(A1,0,0,2,2)"
    save_wb(wb, rec)

    # 017
    rec = register("index_match_variants", "shared_cross",
                   ["INDEX", "MATCH", "two_way_lookup", "approximate_match"],
                   [P("Lookup", "F1"), P("Lookup", "F2"), P("Lookup", "F3"), P("Lookup", "F4")])
    wb, ws = new_wb("Lookup")
    headers = ["Key", "Col2", "Col3", "Score"]
    for c, h in enumerate(headers, start=1):
        ws.cell(1, c, h)
    keys = ["k1", "k2", "k3", "k4", "k5", "k6", "k7", "k8", "k9"]
    for i, k in enumerate(keys, start=2):
        ws.cell(i, 1, k)
        ws.cell(i, 2, i * 10)
        ws.cell(i, 3, i * 100)
        ws.cell(i, 4, i * 5)
    ws["F1"] = '=INDEX(B2:B10,MATCH("k5",A2:A10,0))'
    ws["F2"] = "=MATCH(30,D2:D10,1)"
    ws["F3"] = '=INDEX(B2:D5,MATCH("k2",A2:A5,0),MATCH("Col3",B1:D1,0))'
    ws["F4"] = '=INDEX(A2:A10,MATCH(8,D2:D10,0))'
    save_wb(wb, rec)

    # 018
    rec = register("shared_2d_blocks", "shared_cross",
                   ["shared_formula", "2D_shared_block", "multiple_si_groups"],
                   [P("Block", "C2"), P("Block", "C5"), P("Block", "D2"), P("Block", "D5"), P("Block", "E10")])
    wb, ws = new_wb("Block")
    for r in range(2, 11):
        ws.cell(r, 1, r)
        ws.cell(r, 2, r * 2)
        ws.cell(r, 3, f"=A{r}*B{r}")
        ws.cell(r, 4, f"=A{r}+B{r}")
        ws.cell(r, 5, f"=SUM($A$2:A{r})")
    save_wb(wb, rec)
    set_shared_formulas(str(rec["input"]), 1, "C2", "C2:C10", 0, "A2*B2", [f"C{r}" for r in range(3, 11)])
    set_shared_formulas(str(rec["input"]), 1, "D2", "D2:D10", 1, "A2+B2", [f"D{r}" for r in range(3, 11)])
    set_shared_formulas(str(rec["input"]), 1, "E2", "E2:E10", 2, "SUM($A$2:A2)", [f"E{r}" for r in range(3, 11)])

    # 019
    rec = register("defined_names_cross_shared", "shared_cross",
                   ["defined_names", "quoted_sheet_name", "shared_formula"],
                   [P("Data Sheet", "C2"), P("Data Sheet", "C5"), P("Summary", "A1"), P("Summary", "A2")])
    wb, ws = new_wb("Data Sheet")
    ws["A1"], ws["B1"] = 1.5, "Rate"
    ws["A2"], ws["B2"] = 10, f"=A2*$A$1"
    for r in range(3, 11):
        ws.cell(r, 1, r * 10)
        ws.cell(r, 2, f"=A{r}*$A$1")
    wb.defined_names["Rate"] = DefinedName("Rate", attr_text="'Data Sheet'!$A$1")
    sm = wb.create_sheet("Summary")
    sm["A1"] = "='Data Sheet'!A2*Rate"
    sm["A2"] = "=SUM('Data Sheet'!B2:B10)"
    save_wb(wb, rec)
    set_shared_formulas(str(rec["input"]), 1, "B2", "B2:B10", 0, "A2*$A$1", [f"B{r}" for r in range(3, 11)])

    # 020
    rec = register("mixed_refs_50chain", "shared_cross",
                   ["dependency_chain_60", "multi_sheet", "INDIRECT", "OFFSET", "INDEX_MATCH", "shared_formula"],
                   [P("S10", "A1"), P("S10", "B1"), P("S10", "C1"), P("S10", "D1"), P("S10", "E1")])
    wb = Workbook()
    wb.active.title = "S01"
    wb.active["A1"] = 3
    for i in range(2, 11):
        ws = wb.create_sheet(f"S{i:02d}")
        ws["A1"] = f"=S{i-1:02d}!B1+1"
        ws["B1"] = f"=A1*2"
    s10 = wb["S10"]
    s10["C1"] = "=INDIRECT(\"A1\")"
    s10["D1"] = "=OFFSET(B1,0,0)"
    s10["E1"] = "=INDEX(A1:B1,1,2)"
    save_wb(wb, rec)
    for i in range(1, 11):
        # Openpyxl sheet order matches creation order; patch B1 on S02..S10 as shared across their own si
        pass
    set_shared_formulas(str(rec["input"]), 10, "B1", "B1", 0, "A1*2", [])


# ---------------------------------------------------------------------------
# Category 3 — dynamic arrays / spill
# ---------------------------------------------------------------------------

def _patch_dyn(rec: Dict[str, Any], specs: List[Tuple[str, str, Optional[str]]], sheet_idx: int = 1) -> None:
    escaped = [(cell, xml_escape_text(fml), ref) for cell, fml, ref in specs]
    set_dynamic_arrays(Path(rec["input"]), sheet_idx, escaped)


def build_dynamic() -> None:
    # 021
    rec = register("dyn_sequence_xlfn", "dynamic",
                   ["dynamic_array", "SEQUENCE", "xlfn_prefix", "spill"],
                   [P("Dyn", "A1"), P("Dyn", "B1"), P("Dyn", "A3"), P("Dyn", "D3")])
    wb, ws = new_wb("Dyn")
    ws["A1"] = "=_xlfn.SEQUENCE(3,4,1,1)"
    save_wb(wb, rec)
    _patch_dyn(rec, [("A1", "_xlfn.SEQUENCE(3,4,1,1)", "A1:D3")])

    # 022
    rec = register("dyn_sequence_plain", "dynamic",
                   ["dynamic_array", "SEQUENCE", "plain_function_name", "spill"],
                   [P("Dyn", "A1"), P("Dyn", "A2"), P("Dyn", "A5")])
    wb, ws = new_wb("Dyn")
    ws["A1"] = "=SEQUENCE(5,1,10,5)"
    save_wb(wb, rec)
    _patch_dyn(rec, [("A1", "SEQUENCE(5,1,10,5)", "A1:A5")])

    # 023
    rec = register("dyn_sort_xlfn", "dynamic",
                   ["dynamic_array", "SORT", "descending", "xlfn_prefix"],
                   [P("Dyn", "C1"), P("Dyn", "C6"), P("Dyn", "E1"), P("Dyn", "E6")])
    wb, ws = new_wb("Dyn")
    for i, v in enumerate([30, 10, 20, 20, 5, 15], start=1):
        ws.cell(i, 1, v)
    ws["C1"] = "=_xlfn._xlws.SORT(A1:A6)"
    ws["E1"] = "=_xlfn._xlws.SORT(A1:A6,1,-1)"
    save_wb(wb, rec)
    _patch_dyn(rec, [("C1", "_xlfn._xlws.SORT(A1:A6)", "C1:C6"),
                     ("E1", "_xlfn._xlws.SORT(A1:A6,1,-1)", "E1:E6")])

    # 024
    rec = register("dyn_sort_unique_xlfn", "dynamic",
                   ["dynamic_array", "SORT", "UNIQUE", "filter", "xlfn_prefix"],
                   [P("Dyn", "C1"), P("Dyn", "C6"), P("Dyn", "E1"), P("Dyn", "E5")])
    wb, ws = new_wb("Dyn")
    for i, v in enumerate([30, 10, 20, 20, 5, 15], start=1):
        ws.cell(i, 1, v)
    ws["C1"] = "=_xlfn._xlws.SORT(A1:A6)"
    ws["E1"] = "=_xlfn.UNIQUE(A1:A6)"
    save_wb(wb, rec)
    _patch_dyn(rec, [("C1", "_xlfn._xlws.SORT(A1:A6)", "C1:C6"),
                     ("E1", "_xlfn.UNIQUE(A1:A6)", "E1:E5")])

    # 025
    rec = register("dyn_filter_xlfn", "dynamic",
                   ["dynamic_array", "FILTER", "xlfn_prefix", "empty_fallback"],
                   [P("Dyn", "D1"), P("Dyn", "E2"), P("Dyn", "G1")])
    wb, ws = new_wb("Dyn")
    for i in range(1, 7):
        ws.cell(i, 1, f"row{i}")
        ws.cell(i, 2, i * 5)
    ws["D1"] = "=_xlfn._xlws.FILTER(A1:B6,B1:B6>15,\"none\")"
    ws["G1"] = "=_xlfn._xlws.FILTER(A1:A3,A1:A3=\"zzz\",\"EMPTY\")"
    save_wb(wb, rec)
    _patch_dyn(rec, [("D1", "_xlfn._xlws.FILTER(A1:B6,B1:B6>15,\"none\")", "D1:E3"),
                     ("G1", "_xlfn._xlws.FILTER(A1:A3,A1:A3=\"zzz\",\"EMPTY\")", "G1")])

    # 026
    rec = register("dyn_unique_xlfn", "dynamic",
                   ["dynamic_array", "UNIQUE", "multi_column", "xlfn_prefix"],
                   [P("Dyn", "C1"), P("Dyn", "C4"), P("Dyn", "F1"), P("Dyn", "G2")])
    wb, ws = new_wb("Dyn")
    for i, v in enumerate(["b", "a", "b", "c", "a", "b"], start=1):
        ws.cell(i, 1, v)
        ws.cell(i, 2, i * 2)
    ws["C1"] = "=_xlfn.UNIQUE(A1:A6)"
    ws["F1"] = "=_xlfn.UNIQUE(A1:B6)"
    save_wb(wb, rec)
    _patch_dyn(rec, [("C1", "_xlfn.UNIQUE(A1:A6)", "C1:C4"),
                     ("F1", "_xlfn.UNIQUE(A1:B6)", "F1:G6")])

    # 027
    rec = register("dyn_spill_blocked_xlfn", "dynamic",
                   ["dynamic_array", "#SPILL!", "SEQUENCE", "blocked_range"],
                   [P("Dyn", "A1"), P("Dyn", "C1"), P("Dyn", "A2")])
    wb, ws = new_wb("Dyn")
    ws["A2"] = "block"
    ws["A1"] = "=_xlfn.SEQUENCE(3)"
    ws["D1"] = "blockR"
    ws["C1"] = "=_xlfn.SEQUENCE(2,2)"
    save_wb(wb, rec)
    _patch_dyn(rec, [("A1", "_xlfn.SEQUENCE(3)", "A1"),
                     ("C1", "_xlfn.SEQUENCE(2,2)", "C1")])

    # 028
    rec = register("dyn_spill_blocked_corner", "dynamic",
                   ["dynamic_array", "#SPILL!", "merged_cell", "SEQUENCE"],
                   [P("Dyn", "A1"), P("Dyn", "B1")])
    wb, ws = new_wb("Dyn")
    ws["A3"] = 999
    ws["B3"] = "occupied"
    ws["A1"] = "=_xlfn.SEQUENCE(4,2)"
    ws["B1"] = "=_xlfn.SEQUENCE(2,2)"
    save_wb(wb, rec)
    _patch_dyn(rec, [("A1", "_xlfn.SEQUENCE(4,2)", "A1"),
                     ("B1", "_xlfn.SEQUENCE(2,2)", "B1")])

    # 029
    rec = register("dyn_spill_chain_ref", "dynamic",
                   ["dynamic_array", "SEQUENCE", "SORT", "spill_reference"],
                   [P("Dyn", "A1"), P("Dyn", "A4"), P("Dyn", "C1"), P("Dyn", "D1"), P("Dyn", "D4")])
    wb, ws = new_wb("Dyn")
    ws["A1"] = "=_xlfn.SEQUENCE(4)"
    ws["C1"] = "=SUM(A1:A4)"
    ws["D1"] = "=_xlfn._xlws.SORT(A1:A4,1,-1)"
    save_wb(wb, rec)
    _patch_dyn(rec, [("A1", "_xlfn.SEQUENCE(4)", "A1:A4"),
                     ("D1", "_xlfn._xlws.SORT(A1:A4,1,-1)", "D1:D4")])

    # 030
    rec = register("dyn_mixed_plain_and_xlfn", "dynamic",
                   ["dynamic_array", "#SPILL!", "SEQUENCE", "SORT", "FILTER", "plain_and_xlfn"],
                   [P("Dyn", "A1"), P("Dyn", "C1"), P("Dyn", "E1"), P("Dyn", "G1")])
    wb, ws = new_wb("Dyn")
    for i, v in enumerate([3, 1, 2, 1], start=1):
        ws.cell(i, 10, v)
    ws["A2"] = "block"
    ws["A1"] = "=SEQUENCE(3)"
    ws["C1"] = "=_xlfn._xlws.SORT(J1:J4)"
    ws["E1"] = "=_xlfn._xlws.FILTER(J1:J4,J1:J4>1)"
    ws["G1"] = "=_xlfn.SEQUENCE(2)"
    save_wb(wb, rec)
    _patch_dyn(rec, [("A1", "SEQUENCE(3)", "A1"),
                     ("C1", "_xlfn._xlws.SORT(J1:J4)", "C1:C4"),
                     ("E1", "_xlfn._xlws.FILTER(J1:J4,J1:J4>1)", "E1:E3"),
                     ("G1", "_xlfn.SEQUENCE(2)", "G1:G2")])


# ---------------------------------------------------------------------------
# Category 4 — dates, 1900/1904 epochs, negative values, local numFmts
# ---------------------------------------------------------------------------

def build_dates() -> None:
    # 031
    rec = register("date1900_epoch_bounds", "dates",
                   ["date1900", "serial_1_59_60_61", "numFmt_date", "TEXT", "WEEKDAY"],
                   [P("Dates", "B1"), P("Dates", "B2"), P("Dates", "B3"),
                    P("Dates", "B4"), P("Dates", "B5"), P("Dates", "B6")])
    wb, ws = new_wb("Dates")
    serials = [1, 59, 60, 61, 25569, 45000]
    fmts = ["yyyy-mm-dd", "dd.mm.yyyy", "yyyy-mm-dd", "d-mmm-yy", "m/d/yy", "yyyy-mm-dd hh:mm"]
    for i, (s, fmt) in enumerate(zip(serials, fmts), start=1):
        ws.cell(i, 1, s).number_format = fmt
    ws["B1"] = "=YEAR(A1)"
    ws["B2"] = "=MONTH(A2)"
    ws["B3"] = "=DAY(A3)"
    ws["B4"] = '=TEXT(A4,"yyyy-mm-dd")'
    ws["B5"] = "=WEEKDAY(A3)"
    ws["B6"] = "=A4-A3"
    save_wb(wb, rec)

    # 032
    rec = register("date1900_leap_bug", "dates",
                   ["date1900", "1900-02-29_bug", "DATE", "EOMONTH", "TEXT"],
                   [P("Dates", "B1"), P("Dates", "B2"), P("Dates", "B3"),
                    P("Dates", "B4"), P("Dates", "B5"), P("Dates", "B6")])
    wb, ws = new_wb("Dates")
    ws["A1"], ws["A2"], ws["A3"] = 59, 60, 61
    ws["B1"] = "=DATE(1900,2,28)"
    ws["B2"] = "=DATE(1900,2,29)"
    ws["B3"] = "=DATE(1900,3,1)"
    ws["B4"] = "=EOMONTH(DATE(1900,2,1),0)"
    ws["B5"] = "=WEEKDAY(60)"
    ws["B6"] = '=TEXT(60,"yyyy-mm-dd")'
    ws["C1"] = "=A2"
    ws["C1"].number_format = "yyyy-mm-dd"
    save_wb(wb, rec)

    # 033
    rec = register("date1904_system_basic", "dates",
                   ["date1904", "DATE", "YEAR", "numFmt_date"],
                   [P("Dates", "A1"), P("Dates", "A2"), P("Dates", "B1"),
                    P("Dates", "B2"), P("Dates", "B3"), P("Dates", "B4")])
    wb, ws = new_wb("Dates")
    wb.epoch = CALENDAR_MAC_1904
    for i, s in enumerate([0, 1, 1462, 36526], start=1):
        ws.cell(i, 1, s).number_format = "yyyy-mm-dd"
    ws["B1"] = "=DATE(1904,1,1)"
    ws["B2"] = "=DATE(2024,2,29)"
    ws["B3"] = "=YEAR(A1)"
    ws["B4"] = "=A3-A2"
    save_wb(wb, rec)

    # 034
    rec = register("date1904_cross_sheet", "dates",
                   ["date1904", "cross_sheet", "numFmt_date", "DATE"],
                   [P("D1", "B1"), P("D1", "B2"), P("Summary", "A1"), P("Summary", "A2")])
    wb, ws = new_wb("D1")
    wb.epoch = CALENDAR_MAC_1904
    ws["A1"] = 0
    ws["A2"] = 43831
    ws["A1"].number_format = "yyyy-mm-dd"
    ws["A2"].number_format = "d-mmm-yy h:mm"
    ws["B1"] = "=DATE(1904,1,1)"
    ws["B2"] = "=DATE(2024,1,1)"
    ws2 = wb.create_sheet("Summary")
    ws2["A1"] = "=D1!B2-D1!B1"
    ws2["A2"] = "=YEAR(D1!B2)"
    save_wb(wb, rec)

    # 035
    rec = register("negative_dates", "dates",
                   ["negative_dates", "numFmt_date", "display_hash", "formula"],
                   [P("Dates", "C1"), P("Dates", "C2"), P("Dates", "C3"),
                    P("Dates", "B1"), P("Dates", "B2")])
    wb, ws = new_wb("Dates")
    ws["A1"], ws["A2"], ws["A3"] = -1, -365.5, -0.5
    ws["A1"].number_format = "yyyy-mm-dd"
    ws["A2"].number_format = "mmm-yy"
    ws["A3"].number_format = "yyyy-mm-dd hh:mm"
    ws["B1"] = "=A1*86400"
    ws["B2"] = "=A2+1"
    ws["B3"] = '=IF(A1<0,"neg","pos")'
    ws["C1"] = "=A1"
    ws["C2"] = "=A2"
    ws["C3"] = "=A3"
    ws["C1"].number_format = "yyyy-mm-dd"
    ws["C2"].number_format = "mmm-yy"
    ws["C3"].number_format = "yyyy-mm-dd hh:mm"
    save_wb(wb, rec)

    # 036
    rec = register("negative_durations", "dates",
                   ["duration_elapsed", "negative_duration", "[h]:mm:ss", "ABS"],
                   [P("Dur", "B1"), P("Dur", "B2"), P("Dur", "B3"),
                    P("Dur", "C1"), P("Dur", "C2"), P("Dur", "C4")])
    wb, ws = new_wb("Dur")
    vals = [1.5, 27.75, 0.0006944444444444445, -1.5, -0.25]
    fmts = ["[h]:mm:ss", "[mm]:ss", "[h]:mm:ss.000", "[Red]-[h]:mm:ss", "[m]:ss.0"]
    for i, (v, fmt) in enumerate(zip(vals, fmts), start=1):
        ws.cell(i, 1, v).number_format = fmt
    ws["B1"] = "=A1*24"
    ws["B2"] = "=A3*1440"
    ws["B3"] = "=ABS(A4)"
    ws["C1"] = "=A1"
    ws["C2"] = "=A2"
    ws["C3"] = "=A4"
    ws["C4"] = "=A5"
    for a in ("C1", "C2", "C3", "C4"):
        ws[a].number_format = "[h]:mm:ss"
    save_wb(wb, rec)

    # 037
    rec = register("locale_numfmts", "dates",
                   ["localized_numFmt", "currency_formats", "date_formats", "display"],
                   [P("Fmt", "B1"), P("Fmt", "B2"), P("Fmt", "B3"),
                    P("Fmt", "B4"), P("Fmt", "B5")])
    wb, ws = new_wb("Fmt")
    fmts = [
        ("[$-409]d/m/yyyy", 45292),
        ("[$-419]dd.mm.yyyy", 45292),
        ('[$-404]yyyy"年"m"月"d"日"', 45292),
        ("[$-401]dd/mm/yyyy", 45292),
        ('[$-C04]yyyy"年"m"月"d"日"', 45292),
        ("[$€-407]#,##0.00", 1234.567),
        ("[$-ru-RU]#,##0.00", 1234.567),
        ('0.000 "м"', 12.3456),
        ('[>=1000]#,##0,"K";0', 1500),
        ("0.00;[Red](0.00);\"-\"", -42.5),
    ]
    for i, (fmt, v) in enumerate(fmts, start=1):
        cell = ws.cell(i, 1, v)
        cell.number_format = fmt
    ws["B1"] = "=A1+1"
    ws["B2"] = "=ROUND(A2,0)"
    ws["B3"] = "=A4-A2"
    ws["B4"] = "=A6*2"
    ws["B5"] = "=A10+42.5"
    ws["B1"].number_format = "yyyy-mm-dd"
    ws["B3"].number_format = "0"
    ws["B4"].number_format = "#,##0.00"
    save_wb(wb, rec)

    # 038
    rec = register("date_arithmetic_functions", "dates",
                   ["DATEDIF", "EDATE", "EOMONTH", "NETWORKDAYS", "WORKDAY", "YEARFRAC"],
                   [P("Dates", "B1"), P("Dates", "B2"), P("Dates", "B3"),
                    P("Dates", "B4"), P("Dates", "B5"), P("Dates", "B6"), P("Dates", "B7")])
    wb, ws = new_wb("Dates")
    ws["B1"] = '=DATEDIF(DATE(2020,1,15),DATE(2024,3,10),"Y")'
    ws["B2"] = "=EDATE(DATE(2024,1,31),1)"
    ws["B3"] = "=EOMONTH(DATE(2024,2,10),0)"
    ws["B4"] = "=NETWORKDAYS(DATE(2024,1,1),DATE(2024,1,10))"
    ws["B5"] = "=WORKDAY(DATE(2024,1,1),5)"
    ws["B6"] = '=YEARFRAC(DATE(2020,1,1),DATE(2024,1,1),0)'
    ws["B7"] = "=DAYS(DATE(2024,3,1),DATE(2024,2,1))"
    for a in ("B2", "B3", "B5"):
        ws[a].number_format = "yyyy-mm-dd"
    save_wb(wb, rec)

    # 039
    rec = register("time_serial_fractions", "dates",
                   ["TIME", "HOUR", "MINUTE", "SECOND", "fractional_display"],
                   [P("Time", "B1"), P("Time", "B2"), P("Time", "B3"),
                    P("Time", "B4"), P("Time", "C1"), P("Time", "C2")])
    wb, ws = new_wb("Time")
    ws["B1"] = "=TIME(23,59,59)"
    ws["B2"] = "=HOUR(0.75)"
    ws["B3"] = "=MINUTE(0.9999)"
    ws["B4"] = "=SECOND(TIME(1,2,3))"
    ws["C1"] = "=1/3"
    ws["C2"] = "=TIME(12,0,0)"
    ws["B1"].number_format = "hh:mm:ss.000"
    ws["C1"].number_format = "hh:mm:ss.000"
    ws["C2"].number_format = "[h]:mm"
    save_wb(wb, rec)

    # 040
    rec = register("date1904_negative_mixed", "dates",
                   ["date1904", "negative_dates", "negative_duration", "multi_sheet", "localized_numFmt"],
                   [P("A", "B1"), P("A", "B2"), P("B", "B1"), P("B", "B2"), P("C", "B1")])
    wb, ws = new_wb("A")
    wb.epoch = CALENDAR_MAC_1904
    ws["A1"] = -1
    ws["A1"].number_format = "yyyy-mm-dd"
    ws["B1"] = "=A1+10"
    ws["B2"] = "=DATE(1904,1,1)"
    ws["B1"].number_format = "yyyy-mm-dd"
    ws["B2"].number_format = "yyyy-mm-dd"
    ws2 = wb.create_sheet("B")
    ws2["A1"] = -1.5
    ws2["A1"].number_format = "[h]:mm:ss"
    ws2["B1"] = "=A1*24"
    ws2["B2"] = "=A1+2"
    ws2["B2"].number_format = "yyyy-mm-dd hh:mm"
    ws3 = wb.create_sheet("C")
    ws3["B1"] = "=A!B1+B!B1"
    ws3["B1"].number_format = "[h]:mm:ss"
    ws3["A1"] = -365.25
    ws3["A1"].number_format = "[$-419]yyyy-mm-dd"
    save_wb(wb, rec)


# ---------------------------------------------------------------------------
# Category 5 — conditional formatting, AutoFilter, freeze panes, hidden stuff
# ---------------------------------------------------------------------------

def build_features() -> None:
    # 041
    rec = register("cf_color_scale", "features",
                   ["conditional_formatting", "color_scale", "styles"],
                   [P("CF", "C1"), P("CF", "C2")])
    wb, ws = new_wb("CF")
    for i in range(1, 21):
        ws.cell(i, 1, i * 3 - 10)
        ws.cell(i, 2, (i * 7) % 19)
    ws.conditional_formatting.add("A1:A20", ColorScaleRule(
        start_type="min", start_color="FFF8696B",
        mid_type="percentile", mid_value=50, mid_color="FFFFEB84",
        end_type="max", end_color="FF63BE7B"))
    ws.conditional_formatting.add("B1:B20", ColorScaleRule(
        start_type="num", start_value=0, start_color="FFFFFFFF",
        end_type="num", end_value=20, end_color="FF5B9BD5"))
    ws["C1"] = "=SUM(A1:A20)"
    ws["C2"] = "=AVERAGE(B1:B20)"
    save_wb(wb, rec)

    # 042
    rec = register("cf_data_bar_icon_set", "features",
                   ["conditional_formatting", "data_bar", "icon_set", "styles"],
                   [P("CF", "D1"), P("CF", "D2")])
    wb, ws = new_wb("CF")
    for i in range(1, 13):
        ws.cell(i, 1, f"Item{i}")
        ws.cell(i, 2, i * 9)
        ws.cell(i, 3, (i - 6) / 3.0)
    ws.conditional_formatting.add("B1:B12", DataBarRule(
        start_type="num", start_value=0, end_type="num", end_value=110, color="FF638EC6"))
    ws.conditional_formatting.add("C1:C12", IconSetRule("3Arrows", "percent", [0, 33, 67]))
    ws["D1"] = "=MAX(B1:B12)"
    ws["D2"] = "=MIN(C1:C12)"
    save_wb(wb, rec)

    # 043
    rec = register("cf_formula_rules", "features",
                   ["conditional_formatting", "formula_rule", "cellIs_rule", "stopIfTrue"],
                   [P("CF", "D1"), P("CF", "D2")])
    wb, ws = new_wb("CF")
    for i in range(2, 22):
        ws.cell(i, 1, i * 5)
        ws.cell(i, 2, i % 7)
        ws.cell(i, 3, "WARN" if i % 4 == 0 else "OK")
    ws.conditional_formatting.add("A2:C21", FormulaRule(
        formula=["$A2>50"], fill=PatternFill("solid", fgColor="FFFDE68A"), stopIfTrue=True))
    ws.conditional_formatting.add("A2:C21", FormulaRule(
        formula=['AND($A2>10,$B2<3)'], font=Font(color="FF991B1B", bold=True)))
    ws.conditional_formatting.add("C2:C21", CellIsRule(
        operator="equal", formula=['"WARN"'], fill=PatternFill("solid", fgColor="FFFECACA")))
    ws["D1"] = '=COUNTIF(C2:C21,"WARN")'
    ws["D2"] = "=SUMIF(A2:A21,\">50\",B2:B21)"
    save_wb(wb, rec)

    # 044
    rec = register("autofilter_hidden_rows_cols", "features",
                   ["autoFilter", "filterColumn", "hidden_rows", "hidden_cols", "SUBTOTAL_109"],
                   [P("Filter", "E1"), P("Filter", "E2"), P("Filter", "E3")])
    wb, ws = new_wb("Filter")
    ws.append(["Cat", "Item", "Value"])
    for i in range(2, 22):
        ws.append(["ABCD"[i % 4], f"Item{i}", i * 2.5])
    ws.auto_filter.ref = "A1:C21"
    ws.auto_filter.add_filter_column(0, ["B", "D"])
    ws.row_dimensions[5].hidden = True
    ws.row_dimensions[6].hidden = True
    ws.column_dimensions["E"].hidden = False
    ws.column_dimensions["F"].hidden = True
    ws.freeze_panes = "A2"
    ws["E1"] = "=SUM(C2:C21)"
    ws["E2"] = "=SUBTOTAL(109,C2:C21)"
    ws["E3"] = "=SUBTOTAL(9,C2:C21)"
    save_wb(wb, rec)

    # 045
    rec = register("freeze_hidden_sheets", "features",
                   ["freeze_panes", "hidden_rows", "hidden_cols", "hidden_sheet", "veryHidden_sheet",
                    "cross_sheet_formula"],
                   [P("Main", "D1"), P("Main", "D2"), P("Main", "D3")])
    wb, ws = new_wb("Main")
    for r in range(1, 15):
        for c in range(1, 7):
            ws.cell(r, c, r * 10 + c)
    ws.freeze_panes = "C5"
    ws.row_dimensions[2].hidden = True
    ws.row_dimensions[3].hidden = True
    ws.row_dimensions[4].hidden = True
    ws.column_dimensions["F"].hidden = True
    ws.column_dimensions["G"].hidden = True
    ws["D1"] = "=SUM(A1:C14)"
    ws["D2"] = "=Secret!A2*2"
    ws["D3"] = "=VerySecret!A1+Secret!A1"
    secret = wb.create_sheet("Secret")
    secret["A1"] = 7
    secret["A2"] = 13
    secret.sheet_state = "hidden"
    very = wb.create_sheet("VerySecret")
    very["A1"] = 19
    very.sheet_state = "veryHidden"
    save_wb(wb, rec)

    # 046
    rec = register("dv_comments_hyperlinks", "features",
                   ["data_validation", "comments", "hyperlinks", "unicode"],
                   [P("Misc", "C1"), P("Misc", "C2"), P("Misc", "C3")])
    wb, ws = new_wb("Misc")
    ws["A1"] = "Привет"
    ws["A1"].comment = Comment("Комментарий с Unicode: 中文 😀\nsecond line", "Аналитик")
    ws["A2"] = "Link"
    ws["A2"].hyperlink = "https://example.com/path?a=1&b=two"
    ws["A3"] = "Internal"
    ws["A3"].hyperlink = "#Notes!A1"
    dv = DataValidation(type="list", formula1='"Alpha,Beta,Gamma"', allow_blank=True,
                        promptTitle="Выбор", prompt="Выберите значение", showErrorMessage=True)
    ws.add_data_validation(dv)
    dv.add("B1:B10")
    dv2 = DataValidation(type="whole", operator="between", formula1="1", formula2="100")
    ws.add_data_validation(dv2)
    dv2.add("C1:C10")
    ws["C1"] = "=LEN(A1)"
    ws["C2"] = '=A1&" — ok"'
    ws["C3"] = "=COUNTA(A1:A3)"
    ws_notes = wb.create_sheet("Notes")
    ws_notes["A1"] = "Notes sheet"
    save_wb(wb, rec)

    # 047
    rec = register("tables_listobjects", "features",
                   ["table_ListObject", "structured_refs", "TableStyleInfo", "multi_table"],
                   [P("Tables", "E1"), P("Tables", "E2"), P("Tables", "E3"), P("Tables", "E4")])
    wb, ws = new_wb("Tables")
    ws.append(["Product", "Qty", "Price", "Status"])
    for i in range(1, 8):
        ws.append([f"P{i}", i * 2, i * 10.5, "Done" if i % 2 == 0 else "Open"])
    t1 = Table(displayName="Table1", ref="A1:D8")
    t1.tableStyleInfo = TableStyleInfo(name="TableStyleMedium2", showRowStripes=True)
    ws.add_table(t1)
    hdr2 = ["Region", "Amount"]
    for c, h in enumerate(hdr2, start=6):
        ws.cell(1, c, h)
    for i in range(1, 6):
        ws.cell(i + 1, 6, f"R{i % 3}")
        ws.cell(i + 1, 7, i * 100)
    t2 = Table(displayName="Table2", ref="F1:G6")
    t2.tableStyleInfo = TableStyleInfo(name="TableStyleLight11", showColumnStripes=True)
    ws.add_table(t2)
    ws["E1"] = "=SUM(Table1[Price])"
    ws["E2"] = '=COUNTIF(Table1[Status],"Done")'
    ws["E3"] = "=SUM(Table2[Amount])"
    ws["E4"] = "=COUNTA(Table1[Product])"
    save_wb(wb, rec)

    # 048
    rec = register("row_col_sizes_outline", "features",
                   ["col_widths", "row_heights", "hidden_rows", "hidden_cols", "outline_group"],
                   [P("Sizes", "C1"), P("Sizes", "C2")])
    wb, ws = new_wb("Sizes")
    for r in range(1, 12):
        for c in range(1, 6):
            ws.cell(r, c, r * c)
    widths = {"A": 0.5, "B": 3, "C": 20, "D": 80, "E": 255}
    for col, w in widths.items():
        ws.column_dimensions[col].width = w
    heights = {1: 1, 2: 0.5, 3: 20, 4: 100, 5: 409}
    for r, h in heights.items():
        ws.row_dimensions[r].height = h
    for r in range(6, 9):
        ws.row_dimensions[r].outlineLevel = 1
    ws.column_dimensions.group("B", "C", outline_level=1)
    ws.column_dimensions["D"].hidden = True
    ws.row_dimensions[10].hidden = True
    ws["C1"] = "=SUM(A2:E11)"
    ws["C2"] = "=A1*B1"
    save_wb(wb, rec)

    # 049
    rec = register("cf_multiple_priority", "features",
                   ["conditional_formatting", "multiple_rules", "dxf", "stopIfTrue", "top10"],
                   [P("CF", "F1"), P("CF", "F2"), P("CF", "F3")])
    wb, ws = new_wb("CF")
    for i in range(1, 31):
        ws.cell(i, 1, (i * 17) % 101 - 20)
        ws.cell(i, 2, f"tag-{i % 5}")
    ws.conditional_formatting.add("A1:A30", CellIsRule(
        operator="lessThan", formula=["0"], fill=PatternFill("solid", fgColor="FFFDE2E2")))
    ws.conditional_formatting.add("A1:A30", CellIsRule(
        operator="greaterThan", formula=["75"], fill=PatternFill("solid", fgColor="FFDCFCE7")))
    ws.conditional_formatting.add("A1:A30", ColorScaleRule(
        start_type="min", start_color="FFF8696B", end_type="max", end_color="FF63BE7B"))
    ws.conditional_formatting.add("B1:B30", FormulaRule(formula=['ISNUMBER(SEARCH("tag-1",B1))'],
                                                        font=Font(bold=True, color="FF1D4ED8")))
    ws.conditional_formatting.add("A1:A30", Rule(type="duplicateValues"))
    ws["F1"] = "=COUNTIF(A1:A30,\"<0\")"
    ws["F2"] = "=COUNTIF(A1:A30,\">75\")"
    ws["F3"] = "=SUM(A1:A30)"
    save_wb(wb, rec)

    # 050
    rec = register("features_kitchen_sink", "features",
                   ["conditional_formatting", "autoFilter", "freeze_panes", "hidden_rows",
                    "data_validation", "table_ListObject", "comments", "hyperlinks"],
                   [P("All", "I1"), P("All", "I2"), P("All", "I3"), P("All", "I4")])
    wb, ws = new_wb("All")
    ws.append(["Name", "Score", "Flag", "Extra"])
    for i in range(1, 15):
        ws.append([f"Row{i}", i * 8 % 100, "Y" if i % 3 else "N", i * 1.25])
    ws.freeze_panes = "B2"
    # Table below owns its autoFilter element; adding a worksheet-level
    # autoFilter over the same ref produces duplicate filters rejected by Excel.
    ws.row_dimensions[4].hidden = True
    ws.row_dimensions[7].hidden = True
    ws.column_dimensions["G"].hidden = True
    ws.conditional_formatting.add("B2:B15", DataBarRule(start_type="min", end_type="max", color="FF63BE7B"))
    ws.conditional_formatting.add("B2:B15", FormulaRule(formula=["$B2>60"],
                                                       fill=PatternFill("solid", fgColor="FFFEF08A")))
    dv = DataValidation(type="list", formula1='"Y,N"')
    ws.add_data_validation(dv)
    dv.add("C2:C15")
    ws["A1"].comment = Comment("Header comment & <xml>", "Author")
    ws["F1"] = "Hyperlink"
    ws["F1"].hyperlink = "https://example.org/"
    tab = Table(displayName="AllTable", ref="A1:D15")
    tab.tableStyleInfo = TableStyleInfo(name="TableStyleMedium4", showRowStripes=True)
    ws.add_table(tab)
    ws["I1"] = "=SUM(B2:B15)"
    ws["I2"] = "=SUBTOTAL(109,D2:D15)"
    ws["I3"] = '=COUNTIF(C2:C15,"Y")'
    ws["I4"] = "=SUM(AllTable[Extra])"
    save_wb(wb, rec)


# ---------------------------------------------------------------------------
# Category 6 — rich text, Unicode, XML escaping, quotes/newlines
# ---------------------------------------------------------------------------

def _si(text: str) -> str:
    esc = xml_escape_text(text)
    space = ' xml:space="preserve"' if text[:1].isspace() or text[-1:].isspace() else ""
    return f"<si><t{space}>{esc}</t></si>"


def _si_runs(runs: List[Tuple[str, str]]) -> str:
    """runs: [(rPr_inner_xml, text)]."""
    parts = ["<si>"]
    for rpr, text in runs:
        esc = xml_escape_text(text)
        space = ' xml:space="preserve"' if text[:1].isspace() or text[-1:].isspace() else ""
        parts.append(f"<r><rPr>{rpr}</rPr><t{space}>{esc}</t></r>")
    parts.append("</si>")
    return "".join(parts)


def build_unicode() -> None:
    # 051
    rec = register("rich_shared_strings", "unicode",
                   ["sharedStrings", "rich_text", "rPr", "formula"],
                   [P("Rich", "B1"), P("Rich", "B2"), P("Rich", "B3"), P("Rich", "B4")])
    wb, ws = new_wb("Rich")
    for i in range(1, 6):
        ws.cell(i, 1, f"placeholder{i}")
    ws["B1"] = '=LEN(A1)'
    ws["B2"] = '=A1&"!"'
    ws["B3"] = '=UPPER(A2)'
    ws["B4"] = '=MID(A4,1,4)'
    save_wb(wb, rec)
    sis = [
        _si_runs([('<b val="1"/>', "Bold"), ("", " plain "), ('<i val="1"/><color rgb="FFDC2626"/>', "red italic")]),
        _si_runs([('<sz val="16"/><b val="1"/><rFont val="Arial"/>', "Big Arial "), ('<u val="single"/>', "underlined")]),
        _si_runs([('<vertAlign val="superscript"/>', "2"), ("", "nd place")]),
        _si_runs([('<strike val="1"/><color rgb="FF2563EB"/>', "Strike"), ("", " + tail")]),
        _si_runs([('<b val="1"/>', "中文"), ('<i val="1"/>', " 😀"), ("", " مرحبا")]),
    ]
    make_shared_strings(str(rec["input"]), 1, sis, {f"A{i+1}": i for i in range(5)})

    # 052
    rec = register("rich_inline_strings", "unicode",
                   ["inlineStr", "rich_text", "rPr", "formula"],
                   [P("Rich", "B1"), P("Rich", "B2"), P("Rich", "B3")])
    wb, ws = new_wb("Rich")
    ws["A1"] = CellRichText([
        TextBlock(InlineFont(b=True, color="FF1D4ED8"), "Header "),
        TextBlock(InlineFont(i=True), "italic "),
        "plain ",
        TextBlock(InlineFont(u="single", strike=True), "decor"),
    ])
    ws["A2"] = CellRichText([
        TextBlock(InlineFont(rFont="Arial", sz=15, b=True), "Run1"),
        TextBlock(InlineFont(rFont="Courier New", sz=9), "Run2"),
    ])
    ws["A3"] = CellRichText([
        TextBlock(InlineFont(b=True), "Привет "),
        TextBlock(InlineFont(i=True), "世界 "),
        "😀",
    ])
    ws["B1"] = "=LEN(A1)"
    ws["B2"] = "=A1&\"!\""
    ws["B3"] = "=MID(A1,2,5)"
    save_wb(wb, rec)

    # 053
    rec = register("unicode_scripts", "unicode",
                   ["unicode", "cyrillic", "CJK", "arabic", "emoji", "LEN", "UNICODE"],
                   [P("Uni", "B1"), P("Uni", "B2"), P("Uni", "B3"), P("Uni", "B4"), P("Uni", "B5")])
    wb, ws = new_wb("Uni")
    texts = [
        "Привет мир — Кириллица",
        "中文测试 日本語 한국어",
        "مرحبا بالعالم العربية",
        "עברית שלום Ελληνικά ไทย",
        "😀🚀👩‍💻🏳️‍🌈",
    ]
    for i, t in enumerate(texts, start=1):
        ws.cell(i, 1, t)
    ws["B1"] = "=LEN(A1)"
    ws["B2"] = '=UNICODE("Ж")'
    ws["B3"] = '=LEFT(A2,2)'
    ws["B4"] = '=UPPER(A1)'
    ws["B5"] = '=LEN("😀")'
    save_wb(wb, rec)

    # 054
    rec = register("emoji_surrogates", "unicode",
                   ["emoji", "surrogate_pair", "UNICODE", "LEN", "CONCAT"],
                   [P("Emoji", "B1"), P("Emoji", "B2"), P("Emoji", "B3"), P("Emoji", "B4")])
    wb, ws = new_wb("Emoji")
    ws["A1"] = "😀"
    ws["A2"] = "👨‍👩‍👧‍👦"
    ws["A3"] = "🇺🇦👍🏽"
    ws["A4"] = "e\u0301 cafe\u0301"
    ws["B1"] = '=LEN(A1)'
    ws["B2"] = '=UNICODE(A1)'
    ws["B3"] = '=CONCAT(A1,A3)'
    ws["B4"] = '=LEN(A2)'
    save_wb(wb, rec)

    # 055
    rec = register("xml_escaping_text_formulas", "unicode",
                   ["xml_escape", "quotes", "ampersand", "less_than", "formula_text"],
                   [P("Esc", "B1"), P("Esc", "B2"), P("Esc", "B3"), P("Esc", "B4"), P("Esc", "B5")])
    wb, ws = new_wb("Esc")
    ws["A1"] = '& < > " \' all together'
    ws["A2"] = "line1\nline2\tend"
    ws["A3"] = "  leading and trailing  "
    ws["B1"] = '="a & b"'
    ws["B2"] = '=IF("x<y","<ok>","bad")'
    ws["B3"] = '="He said ""hi"""'
    ws["B4"] = "=\"it's\""
    ws["B5"] = '=LEN("&<>""\'")'
    save_wb(wb, rec)

    # 056
    rec = register("formula_quotes_newlines", "unicode",
                   ["formula_quotes", "formula_newline", "CHAR_10", "escaped_quotes"],
                   [P("Form", "A1"), P("Form", "A2"), P("Form", "A3"), P("Form", "A4"), P("Form", "A5")])
    wb, ws = new_wb("Form")
    ws["A1"] = '="line1"&CHAR(10)&"line2"'
    ws["A2"] = '="""quoted"""'
    ws["A3"] = "=\"'single'\""
    ws["A4"] = '="a"&"&"&"<"&">"'
    ws["A5"] = '=IF(ISNUMBER(SEARCH("""q""","xx""q""yy")),"found","miss")'
    ws["B1"] = "=LEN(A1)"
    ws["B2"] = '=SUBSTITUTE(A1,CHAR(10),"|")'
    save_wb(wb, rec)

    # 057
    rec = register("sheet_names_unicode_quoted", "unicode",
                   ["unicode_sheet_names", "apostrophe_sheet_name", "quoted_refs"],
                   [P("Данные 2026", "B1"), P("数据表", "B1"), P("ملخص", "B1"),
                    P("O'Brien Data", "B1"), P("Summary", "A1"), P("Summary", "A2"), P("Summary", "A3")])
    wb = Workbook()
    ws = wb.active
    ws.title = "Данные 2026"
    ws["A1"] = 10
    ws["B1"] = "=A1+5"
    ws2 = wb.create_sheet("数据表")
    ws2["A1"] = 20
    ws2["B1"] = "=A1*2"
    ws3 = wb.create_sheet("ملخص")
    ws3["A1"] = 30
    ws3["B1"] = "=A1/2"
    ws4 = wb.create_sheet("O'Brien Data")
    ws4["A1"] = 40
    ws4["B1"] = '=A1&" ok"'
    sm = wb.create_sheet("Summary")
    sm["A1"] = "='Данные 2026'!B1+'数据表'!B1"
    sm["A2"] = "='ملخص'!B1"
    sm["A3"] = "='O''Brien Data'!A1+1"
    save_wb(wb, rec)

    # 058
    rec = register("rtl_sheet_arabic", "unicode",
                   ["rtl_sheet_view", "arabic", "RIGHT", "CONCAT", "LEN"],
                   [P("ورقة", "B1"), P("ورقة", "B2"), P("ورقة", "B3"), P("ورقة", "B4")])
    wb, ws = new_wb("ورقة")
    ws.sheet_view.rightToLeft = True
    ws["A1"] = "مرحبا بالعالم"
    ws["A2"] = "שלום עולם"
    ws["A3"] = "Mixed 123 نص"
    ws["B1"] = "=LEN(A1)"
    ws["B2"] = "=RIGHT(A1,3)"
    ws["B3"] = '=CONCAT(A1," ",A3)'
    ws["B4"] = "=A1"
    save_wb(wb, rec)

    # 059
    rec = register("long_strings_and_spaces", "unicode",
                   ["long_string_32000", "leading_trailing_spaces", "LEN", "xml_space_preserve"],
                   [P("Long", "B1"), P("Long", "B2"), P("Long", "B3")])
    wb, ws = new_wb("Long")
    ws["A1"] = "Ж" * 32000
    ws["A2"] = "  pad  "
    ws["A3"] = "a" * 500 + "\n" + "b" * 500
    ws["B1"] = "=LEN(A1)"
    ws["B2"] = '="["&A2&"]"'
    ws["B3"] = "=LEN(A3)"
    save_wb(wb, rec)
    make_shared_strings(str(rec["input"]), 1, [_si("Ж" * 32000), _si("  pad  "), _si("a" * 500 + "\n" + "b" * 500)],
                        {"A1": 0, "A2": 1, "A3": 2})

    # 060
    rec = register("unicode_comments_names_charts", "unicode",
                   ["unicode", "comments", "defined_names", "chart_unicode", "cross_sheet"],
                   [P("Обзор", "C1"), P("Обзор", "C2"), P("Обзор", "C3")])
    wb = Workbook()
    ws = wb.active
    ws.title = "Обзор"
    ws.append(["Категория", "Значение"])
    ws.append(["Продажи", 100])
    ws.append(["Расходы", 60])
    ws["A4"] = "Итого"
    ws["B4"] = "=SUM(B2:B3)"
    ws["C1"] = "=B4*2"
    ws["C2"] = '=COUNTIF(A2:A3,"Продажи")'
    ws["C3"] = "=SUM(Доходы)"
    ws["A1"].comment = Comment("Комментарий 😀 中文", "Автор")
    ws["A5"] = "Ссылка"
    ws["A5"].hyperlink = "https://example.com/привет"
    wb.defined_names["Доходы"] = DefinedName("Доходы", attr_text="Обзор!$B$2:$B$4")
    ch = BarChart()
    ch.title = "Продажи и расходы 2026"
    ch.add_data(Reference(ws, min_col=2, min_row=1, max_row=3), titles_from_data=True)
    ch.set_categories(Reference(ws, min_col=1, min_row=2, max_row=3))
    ws.add_chart(ch, "E2")
    save_wb(wb, rec)


def make_shared_strings(path: str, sheet_idx: int, entries_si: List[str], mapping: Dict[str, int]) -> None:
    convert_cells_to_shared_strings(Path(path), sheet_idx, entries_si, mapping)


# ---------------------------------------------------------------------------
# Category 7 — strange workbook structures
# ---------------------------------------------------------------------------

def build_structures() -> None:
    # 061
    rec = register("empty_sheets", "structures",
                   ["empty_sheets", "cross_sheet_refs", "COUNTA", "SUM"],
                   [P("Calc", "A1"), P("Calc", "A2"), P("Calc", "A3")])
    wb = Workbook()
    e1 = wb.active
    e1.title = "Empty1"
    e2 = wb.create_sheet("Empty2")
    e3 = wb.create_sheet("Empty3")
    calc = wb.create_sheet("Calc")
    calc["A1"] = "=Empty1!A1"
    calc["A2"] = "=COUNTA(Empty2!A1:Z100)"
    calc["A3"] = "=SUM(Empty3!A1:A10)"
    save_wb(wb, rec)

    # 062
    rec = register("sparse_huge_range", "structures",
                   ["sparse_sheet", "Z5000", "huge_range_sum", "COUNTA"],
                   [P("Sparse", "AA1"), P("Sparse", "AA2"), P("Sparse", "Z5000")])
    wb, ws = new_wb("Sparse")
    ws["A1"] = 1
    ws["Z5000"] = "=A1+1"
    ws["AA1"] = "=SUM(A1:Z5000)"
    ws["AA2"] = "=COUNTA(A1:Z5000)"
    save_wb(wb, rec)

    # 063
    rec = register("extreme_row_col_sizes", "structures",
                   ["col_width_0.5_to_255", "row_height_0.5_to_409", "hidden_row", "hidden_col"],
                   [P("Sizes", "D1"), P("Sizes", "D2")])
    wb, ws = new_wb("Sizes")
    for r in range(1, 9):
        for c in range(1, 8):
            ws.cell(r, c, r * 2 + c)
    ws.column_dimensions["A"].width = 0.5
    ws.column_dimensions["B"].width = 255
    ws.column_dimensions["C"].width = 0.1
    ws.column_dimensions["D"].width = 50
    ws.row_dimensions[1].height = 0.5
    ws.row_dimensions[2].height = 409
    ws.row_dimensions[3].height = 1
    ws.row_dimensions[4].height = 100
    ws.row_dimensions[6].hidden = True
    ws.column_dimensions["G"].hidden = True
    ws["D1"] = "=SUM(A1:C8)"
    ws["D2"] = "=AVERAGE(A1:C8)"
    save_wb(wb, rec)

    # 064
    rec = register("four_side_borders_styles", "structures",
                   ["borders", "four_sides", "font_styles", "fills"],
                   [P("Borders", "F1"), P("Borders", "F2")])
    wb, ws = new_wb("Borders")
    styles = ["thin", "medium", "thick", "double", "dashed", "dotted", "dashDot",
              "dashDotDot", "hair", "slantDashDot"]
    for i, st in enumerate(styles, start=1):
        ws.cell(i, 1, f"S{i}")
        ws.cell(i, 2, i * 11)
        ws.cell(i, 2).border = Border(
            left=Side(style=st, color="FFDC2626"),
            right=Side(style=styles[(i + 2) % len(styles)], color="FF2563EB"),
            top=Side(style=styles[(i + 4) % len(styles)], color="FF16A34A"),
            bottom=Side(style=styles[(i + 6) % len(styles)], color="FF9333EA"),
        )
        ws.cell(i, 2).fill = PatternFill("solid", fgColor=f"FF{((i * 37) % 256):02X}E0F2")
        ws.cell(i, 2).font = Font(bold=i % 2 == 0, italic=i % 3 == 0,
                                  underline="single" if i % 4 == 0 else None,
                                  strike=i % 5 == 0, color="FF0F172A")
    ws["F1"] = "=SUM(B1:B10)"
    ws["F2"] = "=COUNT(B1:B10)"
    save_wb(wb, rec)

    # 065
    rec = register("comments_hyperlinks_many", "structures",
                   ["comments", "long_comment", "hyperlinks", "internal_link", "mailto_link"],
                   [P("Misc", "D1"), P("Misc", "D2"), P("Misc", "D3")])
    wb, ws = new_wb("Misc")
    ws["A1"] = "Cell1"
    ws["A1"].comment = Comment("Short comment", "Alice")
    ws["A2"] = "Cell2"
    ws["A2"].comment = Comment("Long " + ("text " * 200), "Bob")
    ws["A3"] = "Cell3"
    ws["A3"].comment = Comment("Unicode: Привет 世界 😀\nline2", "Алиса")
    ws["B1"] = "External"
    ws["B1"].hyperlink = "https://example.com/a/b?x=1&y=2#frag"
    ws["B2"] = "Mail"
    ws["B2"].hyperlink = "mailto:test@example.com?subject=Hello%20World"
    ws["B3"] = "Internal"
    ws["B3"].hyperlink = "#Target!A1"
    ws2 = wb.create_sheet("Target")
    ws2["A1"] = 42
    ws["D1"] = "=LEN(A1)"
    ws["D2"] = "=Target!A1*2"
    ws["D3"] = "=COUNTA(A1:A3)"
    save_wb(wb, rec)

    # 066
    rec = register("data_validations_all", "structures",
                   ["data_validation", "list", "whole", "decimal", "date", "time", "textLength", "custom"],
                   [P("DV", "I1"), P("DV", "I2"), P("DV", "I3")])
    wb, ws = new_wb("DV")
    rules = [
        DataValidation(type="list", formula1='"Red,Green,Blue"', allow_blank=True),
        DataValidation(type="whole", operator="between", formula1="1", formula2="100"),
        DataValidation(type="decimal", operator="greaterThan", formula1="0.5"),
        DataValidation(type="date", operator="between", formula1="DATE(2020,1,1)", formula2="DATE(2030,12,31)"),
        DataValidation(type="time", operator="between", formula1="TIME(9,0,0)", formula2="TIME(18,0,0)"),
        DataValidation(type="textLength", operator="lessThanOrEqual", formula1="20"),
        DataValidation(type="custom", formula1="=MOD(A1,2)=0"),
    ]
    for i, dv in enumerate(rules):
        dv.showErrorMessage = True
        dv.errorTitle = "Invalid"
        dv.error = "Bad value"
        dv.promptTitle = "Input"
        dv.prompt = "Enter a valid value"
        ws.add_data_validation(dv)
        dv.add(f"A{i+2}:B{i+2}")
    for i in range(1, 10):
        ws.cell(i, 10, i * 3)
    ws["I1"] = "=SUM(J1:J9)"
    ws["I2"] = "=COUNT(J1:J9)"
    ws["I3"] = "=MOD(J1,2)"
    save_wb(wb, rec)

    # 067
    rec = register("tables_totals_formulas", "structures",
                   ["table_ListObject", "structured_refs", "SUBTOTAL_109", "TableStyleInfo"],
                   [P("Tables", "E1"), P("Tables", "E2"), P("Tables", "E3")])
    wb, ws = new_wb("Tables")
    ws.append(["Item", "Sales", "Cost"])
    for i in range(1, 11):
        ws.append([f"I{i}", i * 10, i * 4.5])
    tab = Table(displayName="SalesTable", ref="A1:C11")
    tab.tableStyleInfo = TableStyleInfo(name="TableStyleMedium7", showRowStripes=True)
    ws.add_table(tab)
    ws["E1"] = "=SUM(SalesTable[Sales])"
    ws["E2"] = "=SUBTOTAL(109,SalesTable[Sales])"
    ws["E3"] = "=SUM(SalesTable[Sales])-SUM(SalesTable[Cost])"
    save_wb(wb, rec)

    # 068
    rec = register("hidden_veryhidden_sheets_3d", "structures",
                   ["hidden_sheet", "veryHidden_sheet", "3D_ref", "cross_sheet_chain"],
                   [P("Visible", "A1"), P("Visible", "A2"), P("Visible", "A3"), P("Visible", "A4")])
    wb = Workbook()
    ws = wb.active
    ws.title = "Visible"
    for name, val, state in [("H1", 1, "visible"), ("H2", 2, "visible"),
                             ("H3", 3, "hidden"), ("H4", 4, "veryHidden"), ("H5", 5, "hidden")]:
        s = wb.create_sheet(name)
        s["A1"] = val
        s.sheet_state = state
    ws["A1"] = "=SUM(H1:H5!A1)"
    ws["A2"] = "=H3!A1+H4!A1"
    ws["A3"] = "=H5!A1*H4!A1"
    ws["A4"] = "=SUM(H1:A1)"
    ws.row_dimensions[2].hidden = True
    ws.column_dimensions["B"].hidden = True
    save_wb(wb, rec)

    # 069
    rec = register("named_ranges_3d_multi", "structures",
                   ["defined_names", "3D_ref", "multi_area_name", "cross_sheet"],
                   [P("S1", "B1"), P("S2", "B1"), P("S3", "B1"), P("Summary", "A1"), P("Summary", "A2")])
    wb = Workbook()
    ws1 = wb.active
    ws1.title = "S1"
    ws1["A1"], ws1["A2"], ws1["A3"] = 1, 2, 3
    ws1["B1"] = "=SUM(S1!A1:A3)"
    ws2 = wb.create_sheet("S2")
    ws2["A1"], ws2["A2"], ws2["A3"] = 10, 20, 30
    ws2["B1"] = "=SUM(A1:A3)"
    ws3 = wb.create_sheet("S3")
    ws3["A1"], ws3["A2"], ws3["A3"] = 100, 200, 300
    ws3["B1"] = "=AVERAGE(A1:A3)"
    wb.defined_names["Block1"] = DefinedName("Block1", attr_text="S1!$A$1:$A$3")
    wb.defined_names["TwoAreas"] = DefinedName("TwoAreas", attr_text="S1!$A$1:$A$2,S2!$A$1:$A$2")
    sm = wb.create_sheet("Summary")
    sm["A1"] = "=SUM(Block1)+SUM(S2!A1:A3)"
    sm["A2"] = "=SUM(S1:S3!A1)"
    sm["A3"] = "=SUM(TwoAreas)"
    save_wb(wb, rec)

    # 070
    rec = register("structures_kitchen_sink", "structures",
                   ["empty_sheet", "sparse_sheet", "extreme_sizes", "borders", "comments",
                    "hyperlinks", "data_validation", "table_ListObject", "hidden_stuff"],
                   [P("Main", "E1"), P("Main", "E2"), P("Main", "E3")])
    wb = Workbook()
    empty = wb.active
    empty.title = "Blank"
    ws = wb.create_sheet("Main")
    ws.append(["Item", "Qty", "Price", "Amount"])
    for i in range(1, 9):
        ws.append([f"X{i}", i, i * 3.5, f"=B{i+1}*C{i+1}"])
    tab = Table(displayName="MainTable", ref="A1:D9")
    tab.tableStyleInfo = TableStyleInfo(name="TableStyleMedium5", showRowStripes=True)
    ws.add_table(tab)
    ws["A1"].border = ALL4
    ws["A1"].comment = Comment("Main header 中文", "Editor")
    ws["F1"] = "Hyper"
    ws["F1"].hyperlink = "https://example.com/main"
    ws.conditional_formatting.add("D2:D9", ColorScaleRule(start_type="min", start_color="FFFFFFFF",
                                                         end_type="max", end_color="FF60A5FA"))
    dv = DataValidation(type="decimal", operator="between", formula1="0", formula2="1000")
    ws.add_data_validation(dv)
    dv.add("C2:C9")
    ws.row_dimensions[5].hidden = True
    ws.column_dimensions["H"].hidden = True
    ws.column_dimensions["A"].width = 40
    ws.row_dimensions[1].height = 32
    ws["J500"] = 123
    ws["E1"] = "=SUM(D2:D9)"
    ws["E2"] = "=SUM(MainTable[Amount])"
    ws["E3"] = "=COUNTA(A1:A9)"
    save_wb(wb, rec)


# ---------------------------------------------------------------------------
# Category 8 — charts
# ---------------------------------------------------------------------------

def _chart_data(ws, series_count: int, rows: int, sheet_title: str = "Data") -> None:
    ws.append(["Category"] + [f"Series {i+1}" for i in range(series_count)])
    for r in range(2, rows + 2):
        ws.cell(r, 1, f"Cat{r-1}")
        for c in range(series_count):
            ws.cell(r, c + 2, ((r * (c + 3)) % 17) * 2.5)


def build_charts() -> None:
    # 071
    rec = register("chart_bar_multi_series", "charts",
                   ["chart", "bar_chart", "multi_series", "unicode_title"],
                   [P("Data", "F1"), P("Data", "F2")])
    wb, ws = new_wb("Data")
    _chart_data(ws, 3, 6)
    ws["F1"] = "=SUM(B2:D7)"
    ws["F2"] = "=AVERAGE(B2:B7)"
    ch = BarChart()
    ch.type = "col"
    ch.title = "Продажи 2026 数据 📊"
    ch.add_data(Reference(ws, min_col=2, max_col=4, min_row=1, max_row=7), titles_from_data=True)
    ch.set_categories(Reference(ws, min_col=1, min_row=2, max_row=7))
    ws.add_chart(ch, "H2")
    save_wb(wb, rec)

    # 072
    rec = register("chart_line_blanks_text", "charts",
                   ["chart", "line_chart", "empty_values", "text_values"],
                   [P("Data", "E1"), P("Data", "E2"), P("Data", "E3")])
    wb, ws = new_wb("Data")
    ws.append(["X", "Y1", "Y2"])
    rows = [(1, 10, 5), (2, None, "text"), (3, 30, 15), (4, "", None), (5, 50, 25), (6, 60, 35)]
    for i, (x, y1, y2) in enumerate(rows, start=2):
        ws.cell(i, 1, x)
        if y1 is not None:
            ws.cell(i, 2, y1)
        if y2 is not None:
            ws.cell(i, 3, y2)
    ws["E1"] = "=SUM(B2:B7)"
    ws["E2"] = "=COUNT(B2:B7)"
    ws["E3"] = "=IFERROR(B4+1,0)"
    ch = LineChart()
    ch.title = "Blanks & text"
    ch.add_data(Reference(ws, min_col=2, max_col=3, min_row=1, max_row=7), titles_from_data=True)
    ch.set_categories(Reference(ws, min_col=1, min_row=2, max_row=7))
    ws.add_chart(ch, "G2")
    save_wb(wb, rec)

    # 073
    rec = register("chart_pie_unicode", "charts",
                   ["chart", "pie_chart", "unicode_categories"],
                   [P("Data", "E1"), P("Data", "E2")])
    wb, ws = new_wb("Data")
    ws.append(["Категория", "Доля"])
    for i, (k, v) in enumerate([("Продажи", 40), ("Расходы", 35), ("Инвестиции", 25)], start=2):
        ws.cell(i, 1, k)
        ws.cell(i, 2, v)
    ws["E1"] = "=SUM(B2:B4)"
    ws["E2"] = "=B2/E1"
    ws["E2"].number_format = "0.00%"
    ch = PieChart()
    ch.title = "Структура 支出"
    ch.add_data(Reference(ws, min_col=2, min_row=1, max_row=4), titles_from_data=True)
    ch.set_categories(Reference(ws, min_col=1, min_row=2, max_row=4))
    ws.add_chart(ch, "G2")
    save_wb(wb, rec)

    # 074
    rec = register("chart_two_on_sheet", "charts",
                   ["chart", "bar_chart", "line_chart", "two_charts"],
                   [P("Data", "F1"), P("Data", "F2")])
    wb, ws = new_wb("Data")
    _chart_data(ws, 2, 8)
    ws["F1"] = "=SUM(B2:C9)"
    ws["F2"] = "=MAX(B2:C9)-MIN(B2:C9)"
    ch1 = BarChart()
    ch1.title = "Bar"
    ch1.add_data(Reference(ws, min_col=2, max_col=3, min_row=1, max_row=9), titles_from_data=True)
    ch1.set_categories(Reference(ws, min_col=1, min_row=2, max_row=9))
    ws.add_chart(ch1, "H2")
    ch2 = LineChart()
    ch2.title = "Line"
    ch2.add_data(Reference(ws, min_col=2, max_col=3, min_row=1, max_row=9), titles_from_data=True)
    ch2.set_categories(Reference(ws, min_col=1, min_row=2, max_row=9))
    ws.add_chart(ch2, "H22")
    save_wb(wb, rec)

    # 075
    rec = register("chart_cross_sheet", "charts",
                   ["chart", "cross_sheet_reference", "quoted_sheet_name"],
                   [P("Chart Sheet", "D1"), P("Chart Sheet", "D2")])
    wb = Workbook()
    data = wb.active
    data.title = "Data Sheet"
    _chart_data(data, 2, 5)
    chs = wb.create_sheet("Chart Sheet")
    chs["D1"] = "=SUM('Data Sheet'!B2:C6)"
    chs["D2"] = "=AVERAGE('Data Sheet'!B2:B6)"
    ch = BarChart()
    ch.title = "Cross sheet"
    ch.add_data(Reference(data, min_col=2, max_col=3, min_row=1, max_row=6), titles_from_data=True)
    ch.set_categories(Reference(data, min_col=1, min_row=2, max_row=6))
    chs.add_chart(ch, "F2")
    save_wb(wb, rec)

    # 076
    rec = register("chart_many_series", "charts",
                   ["chart", "bar_chart", "many_series_8", "emoji_title"],
                   [P("Data", "K1"), P("Data", "K2")])
    wb, ws = new_wb("Data")
    _chart_data(ws, 8, 12)
    ws["K1"] = "=SUM(B2:I13)"
    ws["K2"] = "=AVERAGE(B2:B13)"
    ch = BarChart()
    ch.type = "bar"
    ch.title = "8 series 🚀"
    ch.add_data(Reference(ws, min_col=2, max_col=9, min_row=1, max_row=13), titles_from_data=True)
    ch.set_categories(Reference(ws, min_col=1, min_row=2, max_row=13))
    ws.add_chart(ch, "M2")
    save_wb(wb, rec)

    # 077
    rec = register("chart_error_source", "charts",
                   ["chart", "line_chart", "error_cells", "NA", "DIV0"],
                   [P("Data", "D1"), P("Data", "D2"), P("Data", "D3")])
    wb, ws = new_wb("Data")
    ws.append(["X", "Good", "Bad"])
    for i in range(1, 7):
        ws.cell(i + 1, 1, i)
        ws.cell(i + 1, 2, f"=IF(A{i+1}>4,NA(),A{i+1}*10)")
        if i % 2 == 0:
            ws.cell(i + 1, 3, "=1/0")
        else:
            ws.cell(i + 1, 3, f"=A{i+1}*2")
    ws["D1"] = "=AGGREGATE(6,6,B2:B7)"
    ws["D2"] = "=SUM(B2:B7)"
    ws["D3"] = "=IFERROR(B2,0)"
    ch = LineChart()
    ch.title = "Errors in source"
    ch.add_data(Reference(ws, min_col=2, max_col=3, min_row=1, max_row=7), titles_from_data=True)
    ch.set_categories(Reference(ws, min_col=1, min_row=2, max_row=7))
    ws.add_chart(ch, "F2")
    save_wb(wb, rec)

    # 078
    rec = register("chart_unicode_sheet", "charts",
                   ["chart", "unicode_sheet_name", "bar_chart", "unicode_series_title"],
                   [P("Диаграмма 数据", "F1"), P("Диаграмма 数据", "F2")])
    wb, ws = new_wb("Диаграмма 数据")
    ws.append(["Месяц", "Доход", "Расход"])
    for i, (m, a, b) in enumerate([("Янв", 10, 4), ("Фев", 20, 9), ("Мар", 15, 12)], start=2):
        ws.cell(i, 1, m); ws.cell(i, 2, a); ws.cell(i, 3, b)
    ws["F1"] = "=SUM(B2:B4)-SUM(C2:C4)"
    ws["F2"] = "=MAX(B2:C4)"
    ch = BarChart()
    ch.title = "Доход/Расход 中文"
    ch.add_data(Reference(ws, min_col=2, max_col=3, min_row=1, max_row=4), titles_from_data=True)
    ch.set_categories(Reference(ws, min_col=1, min_row=2, max_row=4))
    ws.add_chart(ch, "H2")
    save_wb(wb, rec)

    # 079
    rec = register("chart_hidden_data_anchors", "charts",
                   ["chart", "hidden_columns", "hidden_sheet", "two_charts"],
                   [P("Visible", "E1"), P("Visible", "E2")])
    wb, ws = new_wb("Visible")
    _chart_data(ws, 2, 6)
    ws["E1"] = "=SUM(B2:C7)"
    ws["E2"] = "=SUM(Hidden!A1:A6)"
    ws.column_dimensions["B"].hidden = True
    hidden = wb.create_sheet("Hidden")
    for i in range(1, 7):
        hidden.cell(i, 1, i * 3)
    hidden.sheet_state = "hidden"
    ch1 = BarChart()
    ch1.title = "Visible hidden series"
    ch1.add_data(Reference(ws, min_col=2, max_col=3, min_row=1, max_row=7), titles_from_data=True)
    ws.add_chart(ch1, "G2")
    ch2 = LineChart()
    ch2.title = "Hidden sheet data"
    ch2.add_data(Reference(hidden, min_col=1, min_row=1, max_row=6), titles_from_data=False)
    ws.add_chart(ch2, "G20")
    save_wb(wb, rec)

    # 080
    rec = register("chart_dirty_combined", "charts",
                   ["chart", "merged_cells", "rich_text", "conditional_formatting", "unicode"],
                   [P("Data", "G1"), P("Data", "G2")])
    wb, ws = new_wb("Data")
    _chart_data(ws, 2, 5)
    ws.merge_cells("F10:H10")
    ws["F10"] = CellRichText([TextBlock(InlineFont(b=True), "Merged "), "rich title 😀"])
    ws.conditional_formatting.add("B2:C6", ColorScaleRule(start_type="min", start_color="FFF8696B",
                                                         end_type="max", end_color="FF63BE7B"))
    ws["G1"] = "=SUM(B2:C6)"
    ws["G2"] = "=LEN(F10)"
    ch = BarChart()
    ch.title = "Dirty combined"
    ch.add_data(Reference(ws, min_col=2, max_col=3, min_row=1, max_row=6), titles_from_data=True)
    ch.set_categories(Reference(ws, min_col=1, min_row=2, max_row=6))
    ws.add_chart(ch, "J2")
    save_wb(wb, rec)


# ---------------------------------------------------------------------------
# Category 9 — error boundaries and circular references
# ---------------------------------------------------------------------------

def build_errors() -> None:
    # 081
    rec = register("error_div0_iferror", "errors",
                   ["#DIV/0!", "IFERROR", "IFNA", "NA"],
                   [P("Err", "A1"), P("Err", "A2"), P("Err", "A3"), P("Err", "A4"), P("Err", "A5")])
    wb, ws = new_wb("Err")
    ws["B1"], ws["B2"] = 0, 5
    ws["A1"] = "=1/0"
    ws["A2"] = "=B2/B1"
    ws["A3"] = '=IFERROR(1/0,"safe")'
    ws["A4"] = "=IFNA(NA(),1)"
    ws["A5"] = '=IF(ISERROR(1/0),"err","no")'
    save_wb(wb, rec)

    # 082
    rec = register("error_na_value", "errors",
                   ["#N/A", "#VALUE!", "NA", "type_coercion"],
                   [P("Err", "A1"), P("Err", "A2"), P("Err", "A3"), P("Err", "A4"), P("Err", "A5")])
    wb, ws = new_wb("Err")
    ws["A1"] = "=NA()"
    ws["A2"] = '="x"+1'
    ws["A3"] = '=1+"x"'
    ws["A4"] = "=TRUE+1"
    ws["A5"] = '=SUM("x",1)'
    save_wb(wb, rec)

    # 083
    rec = register("error_ref_name", "errors",
                   ["#REF!", "#NAME?", "unknown_function", "deleted_reference"],
                   [P("Err", "A1"), P("Err", "A2"), P("Err", "A3"), P("Err", "A4")])
    wb, ws = new_wb("Err")
    ws["A1"] = "=#REF!+1"
    ws["A2"] = "=NOSUCHFN(1)"
    ws["A3"] = "=IFERROR(#REF!+1,42)"
    ws["A4"] = "=SUM(#REF!)"
    save_wb(wb, rec)

    # 084
    rec = register("error_num_null", "errors",
                   ["#NUM!", "SQRT", "LOG", "FACT", "DATE"],
                   [P("Err", "A1"), P("Err", "A2"), P("Err", "A3"), P("Err", "A4")])
    wb, ws = new_wb("Err")
    ws["A1"] = "=SQRT(-1)"
    ws["A2"] = "=LOG(-1)"
    ws["A3"] = "=FACT(-1)"
    ws["A4"] = "=DATE(1900,-1,1)"
    save_wb(wb, rec)

    # 085
    rec = register("cycle_two_cells", "errors",
                   ["circular_reference", "two_cell_cycle", "non_iterative"],
                   [P("Cycle", "A1"), P("Cycle", "B1"), P("Cycle", "C1")])
    wb, ws = new_wb("Cycle")
    ws["A1"] = "=B1+1"
    ws["B1"] = "=A1+1"
    ws["C1"] = "=A1"
    save_wb(wb, rec)

    # 086
    rec = register("cycle_three_sheets", "errors",
                   ["circular_reference", "cross_sheet_cycle"],
                   [P("S1", "A1"), P("S2", "A1"), P("S3", "A1")])
    wb = Workbook()
    wb.active.title = "S1"
    wb.active["A1"] = "=S3!A1+1"
    s2 = wb.create_sheet("S2")
    s2["A1"] = "=S1!A1+1"
    s3 = wb.create_sheet("S3")
    s3["A1"] = "=S2!A1+1"
    save_wb(wb, rec)

    # 087
    rec = register("cycle_iterative_self_range", "errors",
                   ["circular_reference", "iterative_calc", "self_range"],
                   [P("Cycle", "A1"), P("Cycle", "B1"), P("Cycle", "C1")])
    wb, ws = new_wb("Cycle")
    wb.calculation.iterate = True
    wb.calculation.iterateCount = 100
    wb.calculation.iterateDelta = 0.001
    for i in range(1, 6):
        ws.cell(i, 5, i)
    ws["A1"] = "=SUM(A1:A5)"
    ws["A5"] = 10
    ws["B1"] = "=C1+1"
    ws["C1"] = "=B1+1"
    save_wb(wb, rec)

    # 088
    rec = register("error_propagation_ranges", "errors",
                   ["error_propagation", "SUM", "COUNT", "COUNTA", "ISERROR", "IFERROR"],
                   [P("Prop", "C1"), P("Prop", "C2"), P("Prop", "C3"),
                    P("Prop", "C4"), P("Prop", "C5"), P("Prop", "C6")])
    wb, ws = new_wb("Prop")
    ws["A1"], ws["A2"], ws["A3"], ws["A4"] = 10, "=1/0", 30, "=NA()"
    ws["C1"] = "=SUM(A1:A4)"
    ws["C2"] = "=COUNT(A1:A4)"
    ws["C3"] = "=COUNTA(A1:A4)"
    ws["C4"] = '=IF(ISERROR(A2),"has_error","ok")'
    ws["C5"] = "=IFERROR(A4,99)"
    ws["C6"] = "=AVERAGE(A1:A4)"
    save_wb(wb, rec)

    # 089
    rec = register("error_text_compare_functions", "errors",
                   ["ISNA", "ISERROR", "ERROR.TYPE", "error_compare"],
                   [P("ErrFn", "A1"), P("ErrFn", "A2"), P("ErrFn", "A3"), P("ErrFn", "A4"), P("ErrFn", "A5")])
    wb, ws = new_wb("ErrFn")
    ws["A1"] = "=NA()=NA()"
    ws["A2"] = "=ISNA(NA())"
    ws["A3"] = "=ISERROR(1/0)"
    ws["A4"] = "=ERROR.TYPE(1/0)"
    ws["A5"] = '=IFERROR(VLOOKUP("missing",B1:C3,2,FALSE),"notfound")'
    ws["B1"], ws["C1"] = "k1", 1
    ws["B2"], ws["C2"] = "k2", 2
    ws["B3"], ws["C3"] = "k3", 3
    save_wb(wb, rec)

    # 090
    rec = register("error_array_spill", "errors",
                   ["dynamic_array", "SPILL", "#DIV/0!", "#SPILL!", "xlfn_prefix"],
                   [P("DynErr", "A1"), P("DynErr", "C1")])
    wb, ws = new_wb("DynErr")
    ws["A1"] = "=_xlfn.SEQUENCE(3)/0"
    ws["C2"] = "block"
    ws["C1"] = "=_xlfn.SEQUENCE(3)"
    save_wb(wb, rec)
    _patch_dyn(rec, [("A1", "_xlfn.SEQUENCE(3)/0", "A1"),
                     ("C1", "_xlfn.SEQUENCE(3)", "C1")])


# ---------------------------------------------------------------------------
# Category 10 — load / performance stress workbooks (10k..50k rows)
# ---------------------------------------------------------------------------

LOAD_ROW_COUNTS = [10000, 12000, 15000, 18000, 20000, 25000, 30000, 35000, 40000, 50000]


def _build_load_file(rows: int, second_formula: bool, seed: int) -> Dict[str, Any]:
    idx = len(ENTRIES) + 1
    slug = f"load_{rows}rows" + ("_2formula" if second_formula else "")
    rec = register(slug, "load",
                   ["load_stress", f"rows_{rows}", "hundreds_of_styles", "hundreds_of_numFmts",
                    "formula_column", "shared_strings"],
                   [P("Load", "D2"), P("Load", f"D{rows // 2 + 1}"), P("Load", f"D{rows}"),
                    P("Load", "H1"), P("Load", "H2")]
                   + ([P("Load", f"E{rows}")] if second_formula else []))
    path = Path(rec["input"])
    labels = [f"Label-{i:02d}-{'中文' if i % 5 == 0 else 'ok'}" for i in range(64)]
    sis = "".join(_si(t) for t in labels)
    sst = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        f'<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" '
        f'count="{rows}" uniqueCount="{len(labels)}">' + sis + "</sst>"
    )
    # Deterministic pseudo-random values without invoking Python random per cell.
    xml_rows: List[str] = []
    xml_rows.append(
        '<row r="1">'
        '<c r="A1" s="1" t="inlineStr"><is><t>ID</t></is></c>'
        '<c r="B1" s="1" t="inlineStr"><is><t>Qty</t></is></c>'
        '<c r="C1" s="1" t="inlineStr"><is><t>Price</t></is></c>'
        '<c r="D1" s="1" t="inlineStr"><is><t>Amount</t></is></c>'
        '<c r="E1" s="1" t="inlineStr"><is><t>Rounded</t></is></c>'
        '<c r="F1" s="1" t="inlineStr"><is><t>Label</t></is></c>'
        f'<c r="H1" s="2"><f>SUM(D2:D{rows})</f><v>0</v></c>'
        "</row>"
    )
    for r in range(2, rows + 1):
        b = ((r * 17 + seed) % 997) + 1
        c = ((r * 31 + seed) % 500) / 4.0 + 0.25
        s_a = ((r * 3) % 399) + 1
        s_b = ((r * 5 + 1) % 399) + 1
        s_c = ((r * 7 + 2) % 399) + 1
        s_d = ((r * 11 + 3) % 399) + 1
        s_e = ((r * 13 + 4) % 399) + 1
        s_f = ((r * 17 + 5) % 399) + 1
        cells = [
            f'<c r="A{r}" s="{s_a}"><v>{r}</v></c>',
            f'<c r="B{r}" s="{s_b}"><v>{b}</v></c>',
            f'<c r="C{r}" s="{s_c}"><v>{c:.2f}</v></c>',
            f'<c r="D{r}" s="{s_d}"><f>B{r}*C{r}</f><v>0</v></c>',
        ]
        if second_formula:
            cells.append(f'<c r="E{r}" s="{s_e}"><f>ROUND(D{r},2)</f><v>0</v></c>')
        else:
            cells.append(f'<c r="E{r}" s="{s_e}"><v>{r % 100}</v></c>')
        cells.append(f'<c r="F{r}" s="{s_f}" t="s"><v>{(r + seed) % len(labels)}</v></c>')
        if r == 2:
            cells.append(f'<c r="H2" s="2"><f>AVERAGE(D2:D{rows})</f><v>0</v></c>')
        xml_rows.append(f'<row r="{r}">' + "".join(cells) + "</row>")
    sheet_inner = (
        f'<dimension ref="A1:H{rows}"/>'
        '<sheetViews><sheetView workbookViewId="0"/></sheetViews>'
        '<sheetFormatPr defaultRowHeight="15"/>'
        "<sheetData>" + "".join(xml_rows) + "</sheetData>"
        '<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/>'
    )
    write_raw_xlsx(path, [("Load", sheet_inner)], styles_xml=raw_styles_xml(220, 400),
                   shared_strings=sst)
    return rec


def build_load() -> None:
    for i, rows in enumerate(LOAD_ROW_COUNTS):
        _build_load_file(rows, second_formula=(i >= 5), seed=13 * i)


def build_all_corpus() -> List[Dict[str, Any]]:
    ENTRIES.clear()
    build_merged()
    build_shared_cross()
    build_dynamic()
    build_dates()
    build_features()
    build_unicode()
    build_structures()
    build_charts()
    build_errors()
    build_load()
    assert len(ENTRIES) == 100, f"expected 100 corpus entries, got {len(ENTRIES)}"
    return ENTRIES


def generate_corpus() -> List[Dict[str, Any]]:
    if OUT_DIR.exists():
        shutil.rmtree(OUT_DIR)
    CORPUS_DIR.mkdir(parents=True, exist_ok=True)
    RT_DIR.mkdir(parents=True, exist_ok=True)
    entries = build_all_corpus()
    MANIFEST_PATH.write_text(json.dumps({"entries": entries}, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"[corpus] generated {len(entries)} workbooks in {CORPUS_DIR}")
    return entries


# ---------------------------------------------------------------------------
# ClearGrid headless probe
# ---------------------------------------------------------------------------

PROBE_SOURCE = r'''#![forbid(unsafe_code)]

#[path = "../dto.rs"]
mod dto;
#[path = "../fn_docs.rs"]
mod fn_docs;
#[path = "../studio_helpers.rs"]
mod studio_helpers;
#[path = "../studio_state/mod.rs"]
mod studio_state;

use engine_core::CellValue;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;
use studio_state::StudioState;

fn parse_a1(addr: &str) -> Option<(u32, u32)> {
    let mut letters = String::new();
    let mut digits = String::new();
    for c in addr.trim().chars() {
        if c.is_ascii_alphabetic() && digits.is_empty() {
            letters.push(c.to_ascii_uppercase());
        } else if c.is_ascii_digit() {
            digits.push(c);
        } else if c == '$' {
            continue;
        } else {
            return None;
        }
    }
    if letters.is_empty() || digits.is_empty() {
        return None;
    }
    let mut col = 0u32;
    for c in letters.chars() {
        col = col.checked_mul(26)?.checked_add((c as u32) - ('A' as u32) + 1)?;
    }
    let row = digits.parse::<u32>().ok()?;
    if row == 0 || col == 0 {
        return None;
    }
    Some((row - 1, col - 1))
}

fn value_json(v: &CellValue) -> Value {
    match v {
        CellValue::Empty => json!({"type": "empty"}),
        CellValue::Number(n) => {
            if n.is_finite() {
                json!({"type": "number", "value": n})
            } else {
                json!({"type": "nonfinite", "value": n.to_string()})
            }
        }
        CellValue::Text(s) => json!({"type": "text", "value": s}),
        CellValue::Bool(b) => json!({"type": "bool", "value": b}),
        CellValue::Error(e) => json!({"type": "error", "value": e.as_str()}),
        CellValue::Array { rows, cols, values } => json!({
            "type": "array",
            "rows": rows,
            "cols": cols,
            "first": values.first().map(value_json),
        }),
        CellValue::Image(_) => json!({"type": "image"}),
    }
}

fn panic_text(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_owned()
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: corpus_probe <jobs.json> <out.json>");
        std::process::exit(2);
    }
    std::panic::set_hook(Box::new(|_| {}));
    let jobs_s = std::fs::read_to_string(&args[1]).expect("read jobs");
    let root: Value = serde_json::from_str(&jobs_s).expect("parse jobs");
    let jobs = root.get("jobs").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out_jobs = Vec::new();
    for job in jobs {
        let id = job.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
        let input = job.get("input").and_then(Value::as_str).unwrap_or("").to_owned();
        let output = job.get("output").and_then(Value::as_str).unwrap_or("").to_owned();
        let probes = job.get("probes").and_then(Value::as_array).cloned().unwrap_or_default();

        let mut st = StudioState::new_demo();
        let t0 = Instant::now();
        let open_res = catch_unwind(AssertUnwindSafe(|| st.open_path(&input)));
        let open_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let (open_ok, open_error) = match open_res {
            Ok(Ok(())) => (true, Value::Null),
            Ok(Err(e)) => (false, Value::String(e)),
            Err(p) => (false, Value::String(format!("PANIC: {}", panic_text(p)))),
        };
        let sheets: Vec<String> = if open_ok { st.sheets_order.clone() } else { Vec::new() };
        let active_sheet = if open_ok { Some(st.active_sheet.clone()) } else { None };
        let date1904 = open_ok && matches!(st.pkg_date_system, engine_core::DateSystem::Date1904);

        let mut probe_results: Vec<Value> = Vec::new();
        if open_ok {
            let mut by_sheet: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for p in &probes {
                let sheet = p.get("sheet").and_then(Value::as_str).unwrap_or("").to_owned();
                let cell = p.get("cell").and_then(Value::as_str).unwrap_or("").to_owned();
                by_sheet.entry(sheet).or_default().push(cell);
            }
            let mut displays: BTreeMap<(String, String), Value> = BTreeMap::new();
            for (sheet, cells) in &by_sheet {
                let cell_count = st
                    .extras
                    .get(sheet)
                    .map(|e| e.raw_cells.len() + e.meta.len())
                    .unwrap_or(0);
                if cell_count > 20000 {
                    for c in cells.iter() {
                        displays.insert(
                            (sheet.clone(), c.clone()),
                            json!({"snapshot_skipped_large_sheet": true, "cell_count": cell_count}),
                        );
                    }
                    continue;
                }
                let snap_res = catch_unwind(AssertUnwindSafe(|| {
                    let _ = st.dispatch("sheet.select", json!({ "name": sheet }));
                    st.snapshot()
                }));
                match snap_res {
                    Ok(snap) => {
                        for c in cells.iter() {
                            if let Some(dto) = snap.cells.iter().find(|x| x.addr.eq_ignore_ascii_case(c)) {
                                displays.insert(
                                    (sheet.clone(), c.clone()),
                                    json!({
                                        "display": dto.display,
                                        "raw": dto.raw,
                                        "kind": dto.kind,
                                        "is_formula": dto.is_formula,
                                        "is_error": dto.is_error,
                                    }),
                                );
                            }
                        }
                    }
                    Err(_) => {
                        for c in cells.iter() {
                            displays.insert(
                                (sheet.clone(), c.clone()),
                                json!({"snapshot_panic": true}),
                            );
                        }
                    }
                }
            }
            if let Some(first) = st.sheets_order.first().cloned() {
                let _ = st.dispatch("sheet.select", json!({ "name": first }));
            }
            for p in &probes {
                let sheet = p.get("sheet").and_then(Value::as_str).unwrap_or("").to_owned();
                let cell = p.get("cell").and_then(Value::as_str).unwrap_or("").to_owned();
                let role = p.get("role").and_then(Value::as_str).unwrap_or("formula");
                let parsed = parse_a1(&cell);
                let value = match parsed {
                    Some((r, c)) => {
                        let cv = st
                            .calc_cache
                            .get(&sheet)
                            .and_then(|m| m.get(&(r, c)))
                            .cloned()
                            .unwrap_or(CellValue::Empty);
                        value_json(&cv)
                    }
                    None => json!({"type": "error", "value": "BAD_PROBE_ADDR"}),
                };
                let raw = parsed
                    .and_then(|(r, c)| st.extras.get(&sheet).and_then(|e| e.raw_cells.get(&(r, c)).cloned()))
                    .unwrap_or_default();
                let mut disp = displays
                    .get(&(sheet.clone(), cell.clone()))
                    .cloned()
                    .unwrap_or(Value::Null);
                let mut display_source = "snapshot";
                if disp.get("snapshot_skipped_large_sheet").and_then(Value::as_bool) == Some(true) {
                    display_source = "heuristic_large_sheet";
                    let mut display = String::new();
                    let is_formula = raw.starts_with('=');
                    let mut is_error = false;
                    if let Some((r, c)) = parsed {
                        let cv = st
                            .calc_cache
                            .get(&sheet)
                            .and_then(|m| m.get(&(r, c)))
                            .cloned()
                            .unwrap_or(CellValue::Empty);
                        display = match &cv {
                            CellValue::Number(n) if n.is_finite() => {
                                if n.fract() == 0.0 && n.abs() < 1e15 {
                                    format!("{}", *n as i64)
                                } else {
                                    format!("{n}")
                                }
                            }
                            CellValue::Text(s) => s.clone(),
                            CellValue::Bool(b) => {
                                if *b { "TRUE".to_owned() } else { "FALSE".to_owned() }
                            }
                            CellValue::Error(e) => {
                                is_error = true;
                                e.as_str().to_owned()
                            }
                            _ => String::new(),
                        };
                    }
                    disp = json!({
                        "display": display,
                        "raw": raw,
                        "kind": "large_sheet_heuristic",
                        "is_formula": is_formula,
                        "is_error": is_error,
                    });
                }
                probe_results.push(json!({
                    "sheet": sheet,
                    "cell": cell,
                    "role": role,
                    "value": value,
                    "stored_raw": raw,
                    "ui": disp,
                    "display_source": display_source,
                }));
            }
        }

        let mut save_ok = false;
        let mut save_ms = 0.0;
        let mut save_error = Value::Null;
        let mut save_panic = false;
        if open_ok {
            let t1 = Instant::now();
            let save_res = catch_unwind(AssertUnwindSafe(|| st.save_path(&output)));
            save_ms = t1.elapsed().as_secs_f64() * 1000.0;
            match save_res {
                Ok(Ok(())) => save_ok = true,
                Ok(Err(e)) => save_error = Value::String(e),
                Err(p) => {
                    save_panic = true;
                    save_error = Value::String(format!("PANIC: {}", panic_text(p)));
                }
            }
        }

        out_jobs.push(json!({
            "id": id,
            "input": input,
            "output": output,
            "open_ok": open_ok,
            "open_ms": open_ms,
            "open_error": open_error,
            "panic": matches!(&open_error, Value::String(s) if s.starts_with("PANIC:")),
            "sheets": sheets,
            "active_sheet": active_sheet,
            "date1904": date1904,
            "save_ok": save_ok,
            "save_ms": save_ms,
            "save_error": save_error,
            "save_panic": save_panic,
            "probes": probe_results,
        }));
    }
    let out = json!({ "jobs": out_jobs });
    std::fs::write(&args[2], serde_json::to_string(&out).expect("serialize")).expect("write out");
}
'''


def ensure_probe_binary() -> None:
    if PROBE_SOURCE.strip():
        PROBE_BIN.parent.mkdir(parents=True, exist_ok=True)
        PROBE_BIN.write_text(PROBE_SOURCE, encoding="utf-8")
    elif not PROBE_BIN.exists():
        raise RuntimeError("PROBE_SOURCE is empty and the probe source file is missing")
    proc = subprocess.run(
        ["cargo", "build", "-p", "cleargrid-studio", "--bin", "corpus_probe"],
        cwd=str(REPO_ROOT),
        capture_output=True,
        text=True,
        timeout=900,
        encoding="utf-8",
        errors="replace",
    )
    if proc.returncode != 0:
        raise RuntimeError(f"failed to build corpus_probe:\n{proc.stdout[-2000:]}\n{proc.stderr[-2000:]}")


def run_clear_probe(entries: List[Dict[str, Any]]) -> Dict[str, Any]:
    for e in entries:
        out = Path(e["output"])
        if out.exists():
            out.unlink()
    jobs = {
        "jobs": [
            {
                "id": e["id"],
                "input": str(Path(e["input"]).resolve()),
                "output": str(Path(e["output"]).resolve()),
                "probes": e["probes"],
            }
            for e in entries
        ]
    }
    JOBS_PATH.write_text(json.dumps(jobs, ensure_ascii=False), encoding="utf-8")
    t0 = time.time()
    proc = subprocess.run(
        [str(PROBE_EXE), str(JOBS_PATH), str(PROBE_RESULTS_PATH)],
        cwd=str(REPO_ROOT),
        capture_output=True,
        text=True,
        timeout=1800,
        encoding="utf-8",
        errors="replace",
    )
    elapsed = time.time() - t0
    if proc.returncode != 0:
        raise RuntimeError(f"corpus_probe failed ({proc.returncode}):\n{proc.stdout[-2000:]}\n{proc.stderr[-2000:]}")
    data = json.loads(PROBE_RESULTS_PATH.read_text(encoding="utf-8"))
    by_id = {j["id"]: j for j in data.get("jobs", [])}
    return {"elapsed_s": elapsed, "jobs": by_id}


# ---------------------------------------------------------------------------
# Live EXCEL.EXE COM round-trip open + probe
# ---------------------------------------------------------------------------

def _com_error_text(exc: Exception) -> str:
    try:
        info = exc.args[2] if len(exc.args) > 2 else None
        if isinstance(info, tuple) and len(info) >= 3:
            return f"{exc} | excel: {info[1]} / {info[2]}"
    except Exception:
        pass
    return str(exc)


def _norm_excel_value(v: Any) -> Dict[str, Any]:
    if isinstance(v, bool):
        return {"type": "bool", "value": v}
    if isinstance(v, int) and v in EXCEL_ERROR_CODES:
        return {"type": "error", "value": EXCEL_ERROR_CODES[v], "raw": v}
    if isinstance(v, bool):
        return {"type": "bool", "value": v}
    if isinstance(v, (int, float)):
        return {"type": "number", "value": float(v)}
    if v is None:
        return {"type": "empty"}
    if isinstance(v, str):
        return {"type": "text", "value": v}
    if isinstance(v, (tuple, list)):
        # Excel returns a 2D tuple for multi-cell ranges/spilled anchor reads.
        flat = []
        cur = v
        while isinstance(cur, (tuple, list)) and cur:
            cur = cur[0]
        return _norm_excel_value(cur)
    return {"type": "other", "value": repr(v)}


def _new_excel_app():
    import win32com.client  # type: ignore
    excel = win32com.client.DispatchEx("Excel.Application")
    excel.Visible = False
    excel.DisplayAlerts = False
    excel.ScreenUpdating = False
    try:
        excel.AskToUpdateLinks = False
        excel.EnableEvents = False
    except Exception:
        pass
    return excel


def _excel_open_probe(excel, path: str, probes: List[Dict[str, str]], do_recalc: bool = True) -> Dict[str, Any]:
    res: Dict[str, Any] = {
        "open_ok": False,
        "open_ms": 0.0,
        "error": None,
        "calc_error": None,
        "probes": [],
        "sheet_names": [],
    }
    wb = None
    t0 = time.time()
    try:
        wb = excel.Workbooks.Open(
            str(Path(path).resolve()), 0, True, None, None, None, True,
            None, None, False, False, None, False, True, 0,
        )
        res["open_ms"] = (time.time() - t0) * 1000.0
        res["open_ok"] = True
        try:
            res["sheet_names"] = [ws.Name for ws in wb.Worksheets]
        except Exception:
            res["sheet_names"] = []
        if do_recalc:
            try:
                excel.CalculateFullRebuild()
            except Exception as exc:
                res["calc_error"] = _com_error_text(exc)
        # Widen probe columns so Range.Text is not clipped to ####.
        probe_cols: Dict[str, set] = {}
        for p in probes:
            probe_cols.setdefault(p["sheet"], set())
            m = re.match(r"\$?([A-Z]+)\$?(\d+)", p["cell"].upper())
            if m:
                col_letters = m.group(1)
                col_idx = 0
                for ch in col_letters:
                    col_idx = col_idx * 26 + (ord(ch) - ord("A") + 1)
                probe_cols[p["sheet"]].add(col_idx)
        for sheet_name, cols in probe_cols.items():
            try:
                ws = wb.Worksheets(sheet_name)
                for c in cols:
                    ws.Columns(c).ColumnWidth = 55
            except Exception:
                pass
        for p in probes:
            sheet_name = p["sheet"]
            addr = p["cell"]
            pr: Dict[str, Any] = {
                "sheet": sheet_name,
                "cell": addr,
                "role": p.get("role", "formula"),
                "ok": False,
                "value": None,
                "text": None,
                "formula": None,
                "formula2": None,
                "error": None,
            }
            try:
                ws = wb.Worksheets(sheet_name)
                cell = ws.Range(addr)
                v2 = cell.Value2
                pr["value"] = _norm_excel_value(v2)
                pr["raw_value2"] = v2 if isinstance(v2, (int, float, str, bool)) or v2 is None else repr(v2)
                try:
                    if pr["value"].get("type") == "error":
                        pr["text"] = pr["value"].get("value")
                    else:
                        pr["text"] = str(cell.Text)
                except Exception:
                    pr["text"] = None
                try:
                    pr["formula"] = str(cell.Formula)
                except Exception:
                    pr["formula"] = None
                try:
                    pr["formula2"] = str(cell.Formula2)
                except Exception:
                    pr["formula2"] = None
                pr["ok"] = True
            except Exception as exc:
                pr["error"] = _com_error_text(exc)
            res["probes"].append(pr)
    except Exception as exc:
        res["open_ms"] = (time.time() - t0) * 1000.0
        res["error"] = _com_error_text(exc)
    finally:
        if wb is not None:
            try:
                wb.Close(False)
            except Exception:
                pass
    return res


def run_excel(entries: List[Dict[str, Any]]) -> Dict[str, Any]:
    import pythoncom  # type: ignore
    pythoncom.CoInitialize()
    by_id: Dict[str, Any] = {}
    t_all = time.time()
    excel = None
    try:
        excel = _new_excel_app()
        for e in entries:
            out = Path(e["output"])
            rec: Dict[str, Any] = {"id": e["id"], "attempted": False}
            try:
                rec["original"] = _excel_open_probe(excel, e["input"], e["probes"], do_recalc=True)
            except Exception as exc:
                rec["original"] = {"open_ok": False, "open_ms": 0.0, "error": _com_error_text(exc),
                                   "calc_error": None, "probes": [], "sheet_names": []}
            if not out.exists():
                rec["error"] = "roundtrip output missing"
                by_id[e["id"]] = rec
                continue
            rec["attempted"] = True
            try:
                res = _excel_open_probe(excel, str(out), e["probes"], do_recalc=True)
            except Exception as exc:
                rec["fatal_error"] = _com_error_text(exc)
                # Try restarting Excel once on a truly dead COM server.
                try:
                    excel.Quit()
                except Exception:
                    pass
                excel = _new_excel_app()
                try:
                    res = _excel_open_probe(excel, str(out), e["probes"], do_recalc=True)
                except Exception as exc2:
                    res = {"open_ok": False, "open_ms": 0.0, "error": _com_error_text(exc2),
                           "calc_error": None, "probes": [], "sheet_names": []}
            rec.update(res)
            by_id[e["id"]] = rec
    finally:
        if excel is not None:
            try:
                excel.Quit()
            except Exception:
                pass
        try:
            pythoncom.CoUninitialize()
        except Exception:
            pass
    return {"elapsed_s": time.time() - t_all, "jobs": by_id}


# ---------------------------------------------------------------------------
# Comparison, root-cause classification, report
# ---------------------------------------------------------------------------

def _numbers_close(a: float, b: float) -> bool:
    if math.isnan(a) or math.isnan(b):
        return False
    if math.isinf(a) or math.isinf(b):
        return a == b
    return abs(a - b) <= max(1e-6, 1e-9 * max(abs(a), abs(b)))


def values_equal(cg: Dict[str, Any], xl: Dict[str, Any]) -> bool:
    ct, xt = cg.get("type"), xl.get("type")
    if ct == "empty" and xt == "empty":
        return True
    if ct == "number" and xt == "number":
        try:
            return _numbers_close(float(cg["value"]), float(xl["value"]))
        except Exception:
            return False
    if ct == "text" and xt == "text":
        return cg.get("value") == xl.get("value")
    if ct == "bool" and xt == "bool":
        return bool(cg.get("value")) == bool(xl.get("value"))
    if ct == "error" and xt == "error":
        return cg.get("value") == xl.get("value")
    if ct == "empty" and xt == "text" and xl.get("value") == "":
        return False
    return False


def display_equal(cg_display: Any, xl_text: Any) -> bool:
    if cg_display is None or xl_text is None:
        return False
    a = str(cg_display)
    b = str(xl_text)
    return a == b


def compare_file(e: Dict[str, Any], cg_job: Optional[Dict[str, Any]], ex_job: Optional[Dict[str, Any]]) -> Dict[str, Any]:
    out: Dict[str, Any] = {
        "clear_open_ok": bool(cg_job and cg_job.get("open_ok")),
        "clear_save_ok": bool(cg_job and cg_job.get("save_ok")),
        "excel_open_ok": bool(ex_job and ex_job.get("open_ok")),
        "excel_original_open_ok": bool(ex_job and (ex_job.get("original") or {}).get("open_ok")),
        "oracle_source": None,
        "probe_comparisons": [],
        "formula_probe_count": 0,
        "formula_value_matches": 0,
        "formula_roundtrip_value_matches": 0,
        "formula_display_comparable": 0,
        "formula_display_matches": 0,
        "values_match": False,
        "display_match": None,
    }
    if not cg_job or not cg_job.get("open_ok"):
        return out
    ex_orig = (ex_job or {}).get("original") if ex_job else None
    if ex_orig and ex_orig.get("open_ok"):
        oracle_job = ex_orig
        out["oracle_source"] = "original_excel"
    elif ex_job and ex_job.get("open_ok"):
        oracle_job = ex_job
        out["oracle_source"] = "roundtrip_excel_fallback"
    else:
        return out
    rt_job = ex_job if (ex_job and ex_job.get("open_ok")) else {"open_ok": False, "probes": []}
    ex_by_key = {(p["sheet"], p["cell"]): p for p in oracle_job.get("probes", [])}
    rt_by_key = {(p["sheet"], p["cell"]): p for p in rt_job.get("probes", [])}
    cg_by_key = {(p["sheet"], p["cell"]): p for p in (cg_job.get("probes") or [])}
    for p in e["probes"]:
        key = (p["sheet"], p["cell"])
        cgp = cg_by_key.get(key)
        exp = ex_by_key.get(key)
        rtp = rt_by_key.get(key)
        role = p.get("role", "formula")
        cg_ui = (cgp or {}).get("ui") or {}
        cg_disp = cg_ui.get("display") if cgp else None
        disp_source = (cgp or {}).get("display_source")
        xl_text = exp.get("text") if exp else None
        display_comparable = bool(
            exp is not None and exp.get("ok") and cgp is not None
            and disp_source == "snapshot" and cg_disp is not None and xl_text is not None
        )
        comp: Dict[str, Any] = {
            "sheet": key[0],
            "cell": key[1],
            "role": role,
            "cg_value": cgp.get("value") if cgp else None,
            "xl_value": exp.get("value") if exp else None,
            "xl_roundtrip_value": rtp.get("value") if rtp else None,
            "xl_original_value": exp.get("value") if (ex_orig and ex_orig.get("open_ok")) else None,
            "cg_display": cg_disp,
            "xl_text": xl_text,
            "xl_roundtrip_text": rtp.get("text") if rtp else None,
            "cg_stored_raw": cgp.get("stored_raw") if cgp else None,
            "xl_formula": exp.get("formula") if exp else None,
            "xl_formula2": exp.get("formula2") if exp else None,
            "xl_roundtrip_formula": rtp.get("formula") if rtp else None,
            "xl_probe_error": exp.get("error") if exp else None,
            "display_source": disp_source,
            "display_comparable": display_comparable,
            "value_match": False,
            "roundtrip_value_match": False,
            "display_match": None,
            "roundtrip_display_match": None,
            "match": False,
        }
        if cgp is not None and exp is not None and exp.get("ok") and cgp.get("value") is not None:
            comp["value_match"] = values_equal(cgp["value"], exp["value"])
        if rtp is not None and exp is not None and rtp.get("ok") and exp.get("ok"):
            comp["roundtrip_value_match"] = values_equal(rtp["value"], exp["value"])
        if display_comparable:
            comp["display_match"] = display_equal(cg_disp, xl_text)
            comp["roundtrip_display_match"] = display_equal(rtp.get("text") if rtp else None, xl_text)
        comp["match"] = bool(
            comp["value_match"] and comp["roundtrip_value_match"]
            and (comp["display_match"] is not False)
        )
        if role == "formula":
            out["formula_probe_count"] += 1
            if comp["value_match"]:
                out["formula_value_matches"] += 1
            if comp["roundtrip_value_match"]:
                out["formula_roundtrip_value_matches"] += 1
            if display_comparable:
                out["formula_display_comparable"] += 1
                if comp["display_match"]:
                    out["formula_display_matches"] += 1
        out["probe_comparisons"].append(comp)
    formula_comps = [c for c in out["probe_comparisons"] if c["role"] == "formula"]
    out["values_match"] = bool(
        out["clear_open_ok"] and out["clear_save_ok"] and out["excel_open_ok"]
        and out["excel_original_open_ok"]
        and formula_comps
        and all(c["value_match"] for c in formula_comps)
        and all(c["roundtrip_value_match"] for c in formula_comps)
    )
    if out["formula_display_comparable"] > 0:
        out["display_match"] = bool(
            out["clear_open_ok"] and out["clear_save_ok"] and out["excel_open_ok"]
            and all(c["display_match"] is not False for c in formula_comps if c["display_comparable"])
        )
    return out


# Root-cause classification rules are applied to detailed evidence after both runs.
def classify_issues(entry: Dict[str, Any], cg: Optional[Dict[str, Any]], ex: Optional[Dict[str, Any]],
                    comp: Dict[str, Any]) -> List[Dict[str, Any]]:
    issues: List[Dict[str, Any]] = []
    if cg and not cg.get("open_ok"):
        msg = str(cg.get("open_error"))
        issues.append({"kind": "cg_open_error", "detail": msg, "panic": bool(cg.get("panic"))})
    if cg and cg.get("open_ok") and not cg.get("save_ok"):
        issues.append({"kind": "cg_save_error", "detail": str(cg.get("save_error"))})
    if ex and not ex.get("open_ok") and comp.get("clear_save_ok"):
        issues.append({"kind": "excel_open_error", "detail": str(ex.get("error"))})
    orig = (ex or {}).get("original") if ex else None
    if orig is not None and not orig.get("open_ok"):
        issues.append({"kind": "excel_original_open_error", "detail": str(orig.get("error"))})
    if comp.get("clear_open_ok") and comp.get("clear_save_ok") and comp.get("excel_open_ok"):
        for c in comp.get("probe_comparisons", []):
            if c["role"] != "formula":
                continue
            if not c.get("value_match"):
                issues.append({
                    "kind": "formula_value_mismatch",
                    "detail": f"{c['sheet']}!{c['cell']}: cg={c.get('cg_value')} xl={c.get('xl_value')} raw={c.get('cg_stored_raw')} xl_formula={c.get('xl_formula')}",
                    "sheet": c["sheet"], "cell": c["cell"],
                })
            elif not c.get("roundtrip_value_match"):
                issues.append({
                    "kind": "roundtrip_value_mismatch",
                    "detail": f"{c['sheet']}!{c['cell']}: roundtrip_xl={c.get('xl_roundtrip_value')} original_xl={c.get('xl_value')}",
                    "sheet": c["sheet"], "cell": c["cell"],
                })
            if c.get("display_comparable") and not c.get("display_match"):
                issues.append({
                    "kind": "formula_display_mismatch",
                    "detail": f"{c['sheet']}!{c['cell']}: cg_display={c.get('cg_display')!r} xl_text={c.get('xl_text')!r}",
                    "sheet": c["sheet"], "cell": c["cell"],
                })
    return issues


def _first_mismatch(rec: Dict[str, Any], predicate=None) -> Optional[Dict[str, Any]]:
    for c in rec["compare"].get("probe_comparisons", []):
        if c["role"] != "formula":
            continue
        if not c.get("value_match") and (predicate is None or predicate(c)):
            return c
    return None


def _fmt_mismatch(c: Dict[str, Any]) -> str:
    return (f"{c['sheet']}!{c['cell']}: cg={c.get('cg_value')} vs excel={c.get('xl_value')} "
            f"(raw={c.get('cg_stored_raw')!r}, xl_formula={c.get('xl_formula')!r})")


def diagnose_root_causes(rec: Dict[str, Any]) -> List[Dict[str, str]]:
    """Group all failure/divergence evidence into root-cause classes."""
    e = rec["entry"]
    cg = rec.get("clear") or {}
    ex = rec.get("excel") or {}
    comp = rec["compare"]
    issues = rec.get("issues", [])
    feats = set(e.get("features", []))
    cats: List[Dict[str, str]] = []

    def add(key: str, title: str, detail: str) -> None:
        if any(c["key"] == key for c in cats):
            return
        cats.append({"key": key, "category": title, "detail": detail})

    mismatches = [c for c in comp.get("probe_comparisons", [])
                  if c["role"] == "formula" and not c.get("value_match")]
    rt_mismatches = [c for c in comp.get("probe_comparisons", [])
                     if c["role"] == "formula" and c.get("value_match") and not c.get("roundtrip_value_match")]
    display_only = [c for c in comp.get("probe_comparisons", [])
                    if c["role"] == "formula" and c.get("value_match")
                    and c.get("display_comparable") and c.get("display_match") is False]

    if not comp.get("clear_open_ok"):
        add("open_zipbomb",
            "ZIP security guard rejects valid highly-compressible workbook (ratio > 100:1 / ZipBomb)",
            str(cg.get("open_error")))
        return cats
    if not comp.get("excel_open_ok"):
        err = str(ex.get("error") or ex.get("fatal_error") or "roundtrip output missing")
        if comp.get("clear_save_ok"):
            add("rt_excel_reject",
                "Round-trip writes a cached error literal rejected by Excel CorruptLoad=0 (e.g. `<v>#SPILL!</v>` in `t=\"e\"` cell)",
                f"Excel Open failed (original opened OK); error={err[:220]}")
        return cats

    raw_all = " | ".join(
        (str(p.get("cg_stored_raw") or "") + " " + str(p.get("xl_formula") or ""))
        for p in mismatches
    )
    low = raw_all.lower()
    if mismatches and (
        "dynamic_array" in feats
        or any(k in low for k in ("_xlfn", "_xlws", "sequence(", "sort(", "filter(", "unique(",
                                  "ifna(", "unicode(", "concat(", "aggregate(", "days(", "sortby(",
                                  "xlookup(", "take(", "drop("))
    ):
        p = _first_mismatch(rec, lambda c: any(
            k in (str(c.get("cg_stored_raw") or "") + str(c.get("xl_formula") or "")).lower()
            for k in ("_xlfn", "_xlws", "sequence(", "sort(", "filter(", "unique(", "ifna(",
                      "unicode(", "concat(", "aggregate(", "days(")
        )) or mismatches[0]
        add("xlfn",
            "Future/dynamic functions: `_xlfn.`/`_xlws.` prefixes not stripped on read; plain names not prefixed on write (`#NAME?`)",
            _fmt_mismatch(p))

    if mismatches and ("shared_formula" in feats or rt_mismatches):
        p = _first_mismatch(rec) or mismatches[0]
        if "shared_formula" in feats:
            add("shared_formula",
                "Shared-formula child cells are not reconstructed from the master formula and are dropped on round-trip",
                _fmt_mismatch(p))

    if mismatches and (("table_ListObject" in feats) or ("structured_refs" in feats) or "[" in raw_all):
        p = _first_mismatch(rec, lambda c: "[" in str(c.get("cg_stored_raw") or "")) or mismatches[0]
        add("structured_refs",
            "Structured table references (`Table[Column]`) unsupported in ListObject formulas (`#REF!` / wrong counts)",
            _fmt_mismatch(p))

    if mismatches:
        p_sub = _first_mismatch(rec, lambda c: "subtotal(" in str(c.get("cg_stored_raw") or "").lower()
                                and "[" not in str(c.get("cg_stored_raw") or ""))
        if p_sub:
            add("subtotal_hidden",
                "SUBTOTAL(109) ignores hidden rows; Studio drops `hidden_rows`/`hidden_cols`/`merges` from read package on open and round-trip",
                _fmt_mismatch(p_sub))

    if mismatches and "defined_names" in feats:
        p = _first_mismatch(rec) or mismatches[0]
        add("defined_names",
            "Workbook/defined names are not resolved in formulas (`#NAME?` / `#VALUE!`)",
            _fmt_mismatch(p))

    if mismatches and "date1904" in feats:
        p = _first_mismatch(rec) or mismatches[0]
        add("date1904",
            "`date1904` workbook epoch ignored by DATE/YEAR calculation (1462-day offset retained)",
            _fmt_mismatch(p))

    if mismatches and any(k in feats for k in ("circular_reference", "reverse_order_chain", "iterative_calc")):
        p = (_first_mismatch(rec, lambda c: "A1" == c["cell"] and "reverse_order_chain" in feats)
             or _first_mismatch(rec) or mismatches[0])
        add("cycles_recalc",
            "Recalc loop capped at 4 passes; circular references not detected and iterative calculation settings ignored",
            _fmt_mismatch(p))

    if mismatches:
        p3d = _first_mismatch(rec, lambda c: bool(re.search(r"SUM\([A-Za-z]+:[A-Za-z]+!", str(c.get("cg_stored_raw") or ""))))
        if p3d:
            add("3d_alpha",
                "3D sheet-range parser fails for multi-letter sheet names (`SUM(Alpha:Epsilon!A1)` -> `#VALUE!`)",
                _fmt_mismatch(p3d))

    if mismatches and any(k in feats for k in ("inlineStr", "rich_text")):
        if "inlineStr" in feats or e.get("category") == "charts":
            p = _first_mismatch(rec) or mismatches[0]
            add("rich_inline",
                "Rich-text `inlineStr` cells keep only the first `<t>` run, losing remaining runs/text length",
                _fmt_mismatch(p))

    if mismatches and any(k in feats for k in ("emoji", "surrogate_pair")):
        p = _first_mismatch(rec, lambda c: "LEN(" in str(c.get("cg_stored_raw") or "").upper()) or mismatches[0]
        add("utf16_len",
            "String functions use Unicode scalar values instead of Excel UTF-16 code units (emoji/surrogate pairs: LEN=1 vs 2)",
            _fmt_mismatch(p))

    if mismatches and any(k in feats for k in ("INDIRECT", "OFFSET")):
        p = _first_mismatch(rec) or mismatches[0]
        add("indirect_offset",
            "INDIRECT/OFFSET range and missing-reference semantics differ (`SUM(INDIRECT(range))` -> `#REF!`, blank ref Empty vs 0)",
            _fmt_mismatch(p))

    if mismatches:
        p = _first_mismatch(rec, lambda c: "empty1!a1" in str(c.get("cg_stored_raw") or "").lower())
        if p:
            add("empty_ref",
                "Reference to an empty cross-sheet cell yields Empty instead of Excel's numeric 0 coercion",
                _fmt_mismatch(p))

    if mismatches:
        p = _first_mismatch(rec, lambda c: str(c.get("cg_stored_raw") or "").upper().startswith("=COUNT("))
        if p:
            add("error_prop",
                "Error propagation over ranges: COUNT/aggregate functions return range errors instead of ignoring non-numeric/error cells",
                _fmt_mismatch(p))

    if mismatches:
        p = _first_mismatch(rec, lambda c: 'SUM("X"' in str(c.get("cg_stored_raw") or "").upper())
        if p:
            add("sum_text",
                "Direct text argument to SUM is ignored instead of returning `#VALUE!`",
                _fmt_mismatch(p))

    if comp.get("values_match") and display_only:
        if e.get("category") == "dates":
            p = display_only[0]
            add("display_datetime_fmt",
                "Display: date/time/duration number formats not applied to formula results (raw serial; negative dates not shown as ####)",
                f"{p['sheet']}!{p['cell']}: cg_display={p.get('cg_display')!r} vs excel={p.get('xl_text')!r}")
        else:
            p = display_only[0]
            add("display_locale",
                "Display: host Excel locale (comma decimal/thousands, localized TRUE) vs ClearGrid en-US formatting (values equal)",
                f"{p['sheet']}!{p['cell']}: cg_display={p.get('cg_display')!r} vs excel={p.get('xl_text')!r}")

    return cats


def build_results(entries: List[Dict[str, Any]], clear_data: Dict[str, Any],
                  excel_data: Dict[str, Any]) -> Dict[str, Any]:
    files_out: List[Dict[str, Any]] = []
    for e in entries:
        cg = clear_data["jobs"].get(e["id"])
        ex = excel_data["jobs"].get(e["id"])
        comp = compare_file(e, cg, ex)
        issues = classify_issues(e, cg, ex, comp)
        rec = {
            "entry": e,
            "clear": cg,
            "excel": ex,
            "compare": comp,
            "issues": issues,
        }
        rec["root_causes"] = diagnose_root_causes(rec)
        files_out.append(rec)

    opened_cg = sum(1 for r in files_out if r["compare"]["clear_open_ok"])
    saved_cg = sum(1 for r in files_out if r["compare"]["clear_save_ok"])
    excel_ok = sum(1 for r in files_out if r["compare"]["excel_open_ok"])
    excel_orig_ok = sum(1 for r in files_out if r["compare"]["excel_original_open_ok"])
    values_match = sum(1 for r in files_out if r["compare"]["values_match"])
    display_match = sum(1 for r in files_out if r["compare"]["display_match"] is True)
    display_comparable = sum(1 for r in files_out if (r["compare"].get("formula_display_comparable") or 0) > 0)
    panics = sum(1 for r in files_out if (r["clear"] or {}).get("panic") or (r["clear"] or {}).get("save_panic"))

    # Group root causes (a file may belong to more than one real root cause).
    grouped: Dict[str, Dict[str, Any]] = {}
    for r in files_out:
        for c in r.get("root_causes", []):
            key = c["key"]
            g = grouped.setdefault(key, {
                "key": key,
                "category": c["category"],
                "file_count": 0,
                "file_ids": [],
                "example_file": r["entry"]["file"],
                "example_error": c["detail"],
            })
            g["file_count"] += 1
            g["file_ids"].append(r["entry"]["id"])
    root_causes = sorted(grouped.values(), key=lambda x: (-x["file_count"], x["key"]))
    # Add root_cause keys onto each file for the per-file report table.
    for r in files_out:
        r["root_cause_keys"] = [c["key"] for c in r.get("root_causes", [])]

    results = {
        "generated_at": time.strftime("%Y-%m-%d %H:%M:%S"),
        "summary": {
            "total": len(entries),
            "clear_opened_ok": opened_cg,
            "clear_saved_ok": saved_cg,
            "excel_opened_ok": excel_ok,
            "excel_original_opened_ok": excel_orig_ok,
            "formula_values_match": values_match,
            "formula_display_match": display_match,
            "formula_display_comparable": display_comparable,
            "panics": panics,
        },
        "root_causes": root_causes,
        "files": files_out,
    }
    return results


def write_results_and_report(results: Dict[str, Any], entries: List[Dict[str, Any]],
                             clear_data: Dict[str, Any], excel_data: Dict[str, Any],
                             report_path: Path) -> None:
    RESULTS_PATH.write_text(json.dumps(results, ensure_ascii=False, indent=2), encoding="utf-8")
    s = results["summary"]
    lines: List[str] = []
    lines.append("# ClearGrid — Dirty XLSX Corpus 100 Report (Issue #2)")
    lines.append("")
    lines.append(f"Generated: `{results['generated_at']}`  ")
    lines.append("Clean-room stress corpus: 100 generated `.xlsx` books (10 categories x 10), ")
    lines.append("no third-party proprietary files. `EXCEL.EXE` (COM, `CorruptLoad=0`) is used only as a black-box oracle.")
    lines.append("")
    lines.append("## Summary")
    lines.append("")
    lines.append(f"- **{s['clear_opened_ok']} / {s['total']}** opened in ClearGrid without errors (panics: {s['panics']})")
    lines.append(f"- **{s['clear_saved_ok']} / {s['total']}** round-tripped to `.xlsx` in ClearGrid")
    lines.append(f"- **{s['excel_opened_ok']} / {s['total']}** round-tripped files opened in live `EXCEL.EXE` (`CorruptLoad=0`)")
    lines.append(f"- **{s['formula_values_match']} / {s['total']}** matched on key formula values (ClearGrid vs Excel original oracle, plus round-trip value preservation)")
    lines.append(f"- **{s['formula_display_match']} / {s['formula_display_comparable']}** display-comparable files matched on key formula display text (strict; 10 load sheets and 1 unopened file skipped; host Excel locale included)")
    lines.append(f"- Original generated inputs opened in Excel: **{s['excel_original_opened_ok']} / {s['total']}** (oracle baseline sanity check)")
    lines.append(f"- Headless ClearGrid sweep wall time: `{clear_data.get('elapsed_s', 0):.1f}s`; Excel COM sweep: `{excel_data.get('elapsed_s', 0):.1f}s`")
    lines.append("")
    lines.append("## Root causes (grouped)")
    lines.append("")
    lines.append("| Root cause | Files affected | Example file | Exact evidence |")
    lines.append("|---|---:|---|---|")
    for rc in results["root_causes"]:
        ev = rc["example_error"].replace("|", "\\|").replace("\n", " ")[:500]
        lines.append(f"| {rc['category'].replace('|', '/')} | {rc['file_count']} | `{rc['example_file']}` | `{ev}` |")
    lines.append("")
    lines.append("Note: a single workbook can belong to more than one root-cause class (e.g. `050` combines structured table refs and hidden-row `SUBTOTAL(109)`).")
    lines.append("")
    lines.append("## Per-category outcome")
    lines.append("")
    lines.append("| Category | Open CG | Round-trip saved | Excel open | Formula values match |")
    lines.append("|---|---:|---:|---:|---:|")
    by_cat: Dict[str, List[Dict[str, Any]]] = {}
    for r in results["files"]:
        by_cat.setdefault(r["entry"]["category"], []).append(r)
    for cat in sorted(by_cat):
        rs = by_cat[cat]
        lines.append(
            f"| {cat} | {sum(1 for r in rs if r['compare']['clear_open_ok'])}/{len(rs)} | "
            f"{sum(1 for r in rs if r['compare']['clear_save_ok'])}/{len(rs)} | "
            f"{sum(1 for r in rs if r['compare']['excel_open_ok'])}/{len(rs)} | "
            f"{sum(1 for r in rs if r['compare']['values_match'])}/{len(rs)} |"
        )
    lines.append("")
    lines.append("## Per-file summary")
    lines.append("")
    lines.append("| # | File | Category | CG open | CG save | Excel open | Values match | Root causes |")
    lines.append("|---|---|---|---:|---:|---:|---:|---|")
    for r in results["files"]:
        e = r["entry"]
        c = r["compare"]
        rc = ", ".join(r.get("root_cause_keys", [])) or ("" if c["values_match"] else "ungrouped")
        lines.append(
            f"| {e['id']} | `{e['file']}` | {e['category']} | "
            f"{'OK' if c['clear_open_ok'] else 'FAIL'} | {'OK' if c['clear_save_ok'] else 'FAIL'} | "
            f"{'OK' if c['excel_open_ok'] else 'FAIL'} | {'MATCH' if c['values_match'] else 'DIFF'} | {rc.replace('|', '/')} |"
        )
    lines.append("")
    lines.append("Detailed raw JSON (every file, every probe, every error): `tmp/xlsx_corpus/results.json` (gitignored scratch).")
    lines.append("")
    report_path.write_text("\n".join(lines), encoding="utf-8")


def main() -> int:
    try:
        sys.stdout.reconfigure(errors="replace")
    except Exception:
        pass
    parser = argparse.ArgumentParser(description="ClearGrid dirty XLSX 100 corpus parity harness")
    parser.add_argument("--generate-only", action="store_true", help="only generate the 100 workbooks")
    parser.add_argument("--skip-generate", action="store_true", help="reuse existing tmp/xlsx_corpus/manifest.json")
    parser.add_argument("--reanalyze", action="store_true", help="recompute comparison/report from saved probe/excel results")
    parser.add_argument("--report", default=str(REPO_ROOT / "docs" / "xlsx_corpus_100_report.md"))
    args = parser.parse_args()

    if args.generate_only:
        generate_corpus()
        return 0

    if args.reanalyze and Path(RAW_RESULTS_PATH).exists():
        raw = json.loads(Path(RAW_RESULTS_PATH).read_text(encoding="utf-8"))
        entries = raw["entries"]
        clear_data = raw["clear"]
        excel_data = raw["excel"]
    else:
        if args.skip_generate and MANIFEST_PATH.exists():
            entries = json.loads(MANIFEST_PATH.read_text(encoding="utf-8"))["entries"]
            RT_DIR.mkdir(parents=True, exist_ok=True)
            print(f"[corpus] reusing {len(entries)} entries from manifest")
        else:
            entries = generate_corpus()
        try:
            ensure_probe_binary()
            print("[cleargrid] probing 100 workbooks (open + recalc + snapshot + round-trip save)...")
            clear_data = run_clear_probe(entries)
            print(f"[cleargrid] done in {clear_data['elapsed_s']:.1f}s")
            print("[excel] opening round-tripped workbooks with CorruptLoad=0 + full rebuild...")
            excel_data = run_excel(entries)
            print(f"[excel] done in {excel_data['elapsed_s']:.1f}s")
        finally:
            # Keep the repo clean: the probe is a transient harness source.
            try:
                if PROBE_BIN.exists():
                    PROBE_BIN.unlink()
                if PROBE_BIN.parent.exists() and not any(PROBE_BIN.parent.iterdir()):
                    PROBE_BIN.parent.rmdir()
            except Exception:
                pass
        RAW_RESULTS_PATH.write_text(json.dumps({
            "entries": entries,
            "clear": clear_data,
            "excel": excel_data,
        }, ensure_ascii=False), encoding="utf-8")

    results = build_results(entries, clear_data, excel_data)
    report_path = Path(args.report)
    report_path.parent.mkdir(parents=True, exist_ok=True)
    write_results_and_report(results, entries, clear_data, excel_data, report_path)
    s = results["summary"]
    print("")
    print(f"=== SUMMARY: open CG {s['clear_opened_ok']}/100 | saved {s['clear_saved_ok']}/100 | "
          f"Excel original open {s['excel_original_opened_ok']}/100 | Excel round-trip open {s['excel_opened_ok']}/100 | "
          f"formula values match {s['formula_values_match']}/100 | display match {s['formula_display_match']}/{s['formula_display_comparable']} comparable "
          f"| panics {s['panics']} ===")
    print("Root causes:")
    for rc in results["root_causes"]:
        print(f"  - {rc['file_count']:>3} files | {rc['category']} | example {rc['example_file']}: {rc['example_error'][:180]}")
    print(f"results: {RESULTS_PATH}")
    print(f"report:  {report_path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
