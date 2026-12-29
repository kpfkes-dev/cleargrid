#!/usr/bin/env python3
"""Generate a clean-room FY2026 Product & Revenue Model .xlsx for ClearGrid Studio hero screenshots."""

from __future__ import annotations

import pathlib
import sys
import zipfile

import openpyxl
from openpyxl.chart import BarChart, PieChart, Reference
from openpyxl.styles import Alignment, Border, Font, PatternFill, Side
from openpyxl.utils import get_column_letter


def thin_side(color: str) -> Side:
    return Side(style="thin", color=color)


def med_side(color: str) -> Side:
    return Side(style="medium", color=color)


def make_workbook(out_path: pathlib.Path) -> None:
    wb = openpyxl.Workbook()

    # Palette tuned for crisp contrast in both Light and Dark themes.
    # #F8FAFC is auto-mapped by ClearGrid Studio dark CSS to #20242A.
    banner_fill = PatternFill("solid", fgColor="0F172A")
    sub_banner_fill = PatternFill("solid", fgColor="1E293B")
    hdr_fill = PatternFill("solid", fgColor="0F7643")
    total_fill = PatternFill("solid", fgColor="1E293B")
    zebra_fill = PatternFill("solid", fgColor="F8FAFC")
    kpi_fill = PatternFill("solid", fgColor="F8FAFC")
    ok_fill = PatternFill("solid", fgColor="DCFCE7")
    warn_fill = PatternFill("solid", fgColor="FEF3C7")
    bad_fill = PatternFill("solid", fgColor="FEE2E2")

    f_banner = Font(name="Segoe UI", size=13, bold=True, color="FFFFFF")
    f_banner_sub = Font(name="Segoe UI", size=9, bold=True, color="CBD5E1")
    f_hdr = Font(name="Segoe UI", size=10, bold=True, color="FFFFFF")
    f_total = Font(name="Segoe UI", size=10, bold=True, color="FFFFFF")
    f_body = Font(name="Segoe UI", size=10)
    f_body_bold = Font(name="Segoe UI", size=10, bold=True)
    f_kpi_lbl = Font(name="Segoe UI", size=9, bold=True, color="0F7643")
    f_kpi_val = Font(name="Segoe UI", size=12, bold=True)
    f_ok = Font(name="Segoe UI", size=9, bold=True, color="065F46")
    f_warn = Font(name="Segoe UI", size=9, bold=True, color="92400E")
    f_bad = Font(name="Segoe UI", size=9, bold=True, color="991B1B")
    f_note = Font(name="Segoe UI", size=9, italic=True, color="475569")

    align_l = Alignment(horizontal="left", vertical="center")
    align_r = Alignment(horizontal="right", vertical="center")
    align_c = Alignment(horizontal="center", vertical="center")

    b_kpi_tl = Border(top=med_side("0F7643"), left=thin_side("CBD5E1"))
    b_kpi_tr = Border(top=med_side("0F7643"), right=thin_side("CBD5E1"))
    b_kpi_bl = Border(bottom=thin_side("CBD5E1"), left=thin_side("CBD5E1"))
    b_kpi_br = Border(bottom=thin_side("CBD5E1"), right=thin_side("CBD5E1"))
    b_row = Border(bottom=thin_side("E2E8F0"))
    b_total = Border(top=med_side("0F7643"), bottom=med_side("0F7643"))
    b_hdr = Border(top=thin_side("064E3B"), bottom=med_side("064E3B"))

    # ------------------------------------------------------------------
    # Tab 1: Executive Summary
    # ------------------------------------------------------------------
    ws = wb.active
    ws.title = "Executive Summary"

    # Banner (row 1)
    for c in range(1, 11):
        cell = ws.cell(row=1, column=c)
        cell.fill = banner_fill if c <= 7 else sub_banner_fill
        cell.font = f_banner if c == 1 else f_banner_sub
        cell.alignment = align_l if c == 1 else align_r
    ws["A1"] = "FY2026 Revenue Model"
    ws["H1"] = "USD ($K)"
    ws["I1"] = "Plan vs Actual"
    ws["J1"] = "FY2026"
    ws.row_dimensions[1].height = 28
    ws.row_dimensions[2].height = 10

    # 5 symmetric KPI Cards spanning A:J evenly (2 columns per card, zero gaps).
    # Labels and values are concise so they never truncate inside the anchor cell.
    kpis = [
        (1, 2, "FY2026 REVENUE", "=F19", "#,##0"),
        (3, 4, "ATTAINMENT",     "=F19/G19", "0.00%"),
        (5, 6, "GROSS MARGIN",   "='Quarterly P&L'!F7", "0.00%"),
        (7, 8, "FY2026 EBITDA",  "='Quarterly P&L'!F11", "#,##0"),
        (9, 10, "EXIT ARR",      "=F19*1.12", "#,##0"),
    ]
    for c0, c1, lbl, formula, nfmt in kpis:
        ws.cell(row=3, column=c0).fill = kpi_fill
        ws.cell(row=3, column=c1).fill = kpi_fill
        ws.cell(row=4, column=c0).fill = kpi_fill
        ws.cell(row=4, column=c1).fill = kpi_fill
        ws.cell(row=3, column=c0).border = b_kpi_tl
        ws.cell(row=3, column=c1).border = b_kpi_tr
        ws.cell(row=4, column=c0).border = b_kpi_bl
        ws.cell(row=4, column=c1).border = b_kpi_br

        lc = ws.cell(row=3, column=c0, value=lbl)
        lc.font = f_kpi_lbl
        lc.alignment = align_l
        vc = ws.cell(row=4, column=c0, value=formula)
        vc.font = f_kpi_val
        vc.number_format = nfmt
        vc.alignment = align_l

    ws.row_dimensions[3].height = 18
    ws.row_dimensions[4].height = 24
    ws.row_dimensions[5].height = 10

    # Main Revenue Table Header (row 6)
    headers = [
        "Product Line",
        "Q1 Actual",
        "Q2 Actual",
        "Q3 Actual",
        "Q4 Forecast",
        "FY Total",
        "FY Target",
        "Variance",
        "Var %",
        "Status",
    ]
    for c, h in enumerate(headers, start=1):
        cell = ws.cell(row=6, column=c, value=h)
        cell.fill = hdr_fill
        cell.font = f_hdr
        cell.border = b_hdr
        cell.alignment = align_l if c == 1 else (align_c if c == 10 else align_r)
    ws.row_dimensions[6].height = 23

    # 12 product/region lines (rows 7-18); short labels fit cleanly on chart X-axis (<=12 chars)
    rows = [
        ("Core NA",      4120, 4390, 4680, 4950, 17400),
        ("Core EMEA",    2840, 2970, 3110, 3290, 12100),
        ("Core APAC",    1410, 1520, 1690, 1810, 6200),
        ("Analytics NA", 2290, 2410, 2580, 2760, 9650),
        ("Analytics EU", 1580, 1630, 1690, 1740, 6800),
        ("Analytics AP", 820,  860,  910,  945,  3720),
        ("Automate NA",  1640, 1780, 1950, 2110, 7100),
        ("Automate EU",  1020, 1085, 1140, 1190, 4480),
        ("Ent. Sec.",    1890, 2010, 2180, 2340, 7950),
        ("API & Dev",    910,  985,  1090, 1175, 4050),
        ("Prof. Svcs",   760,  810,  790,  835,  3450),
        ("Partner OEM",  640,  695,  745,  790,  2810),
    ]

    for idx, (label, q1, q2, q3, q4, target) in enumerate(rows):
        r = 7 + idx
        fy_total = q1 + q2 + q3 + q4
        var_pct = (fy_total - target) / target
        is_even = idx % 2 == 1

        ws.cell(row=r, column=1, value=label).font = f_body_bold if idx in (0, 3, 6, 8) else f_body
        ws.cell(row=r, column=1).alignment = align_l
        for c, val in ((2, q1), (3, q2), (4, q3), (5, q4), (7, target)):
            cell = ws.cell(row=r, column=c, value=val)
            cell.font = f_body
            cell.number_format = "#,##0"
            cell.alignment = align_r

        f_cell = ws.cell(row=r, column=6, value=f"=SUM(B{r}:E{r})")
        f_cell.font = f_body_bold
        f_cell.number_format = "#,##0"
        f_cell.alignment = align_r

        h_cell = ws.cell(row=r, column=8, value=f"=F{r}-G{r}")
        h_cell.number_format = "#,##0"
        h_cell.alignment = align_r

        i_cell = ws.cell(row=r, column=9, value=f"=IF(G{r}>0,H{r}/G{r},0)")
        i_cell.number_format = "+0.0%;-0.0%;0.0%"
        i_cell.alignment = align_r

        j_cell = ws.cell(
            row=r,
            column=10,
            value=f'=IF(I{r}>=0.02,"On Track",IF(I{r}>=-0.02,"Watch","Below Plan"))',
        )
        j_cell.alignment = align_c

        for c in range(1, 11):
            cc = ws.cell(row=r, column=c)
            cc.border = b_row
            if is_even and c < 10:
                cc.fill = zebra_fill

        if var_pct >= 0.02:
            h_cell.font = Font(name="Segoe UI", size=10, color="0F7643")
            i_cell.font = f_ok
            j_cell.font = f_ok
            j_cell.fill = ok_fill
        elif var_pct >= -0.02:
            h_cell.font = Font(name="Segoe UI", size=10, color="B45309")
            i_cell.font = f_warn
            j_cell.font = f_warn
            j_cell.fill = warn_fill
        else:
            h_cell.font = Font(name="Segoe UI", size=10, color="B91C1C")
            i_cell.font = f_bad
            j_cell.font = f_bad
            j_cell.fill = bad_fill

        ws.row_dimensions[r].height = 20

    # Total Row (row 19)
    ws.cell(row=19, column=1, value="Total FY2026 Portfolio").alignment = align_l
    for c in range(2, 9):
        col = get_column_letter(c)
        cell = ws.cell(row=19, column=c, value=f"=SUM({col}7:{col}18)")
        cell.number_format = "#,##0"
        cell.alignment = align_r
    t_var = ws.cell(row=19, column=9, value="=IF(G19>0,H19/G19,0)")
    t_var.number_format = "+0.0%;-0.0%;0.0%"
    t_var.alignment = align_r
    t_st = ws.cell(row=19, column=10, value='=IF(I19>=0.02,"On Track",IF(I19>=-0.02,"Watch","Below Plan"))')
    t_st.alignment = align_c
    for c in range(1, 11):
        tc = ws.cell(row=19, column=c)
        tc.fill = total_fill
        tc.font = f_total
        tc.border = b_total
    ws.row_dimensions[19].height = 23

    # Concise audit footnote inside col A so it never truncates even without merges
    ws.row_dimensions[20].height = 10
    ws["A21"] = "Risk X-Ray: I4 uses 1.12x literal"
    ws["A21"].font = f_note
    ws["B21"] = "Audit: TODAY()"
    ws["B21"].font = f_note
    ws["C21"] = "on Tab 4"
    ws["C21"].font = f_note
    ws.row_dimensions[21].height = 18

    # Column widths tuned so A:J fills ~1120px cleanly inside ~1380px window (zero wasteland)
    col_widths = {
        "A": 26,
        "B": 13,
        "C": 14,
        "D": 13,
        "E": 15,
        "F": 14,
        "G": 15,
        "H": 13,
        "I": 13,
        "J": 14,
    }
    for col, w in col_widths.items():
        ws.column_dimensions[col].width = w

    ws.views.sheetView[0].showGridLines = True

    # Two charts strictly below row 21 (zero overlap with table or note):
    # - Chart 1 (Column): Executive Summary!$A$6:$E$11  -> Q1 Actual..Q4 Forecast across Core NA..Analytics EU
    # - Chart 2 (Pie):    Executive Summary!$A$6:$B$12  -> Q1 Revenue Mix across Core NA..Analytics AP
    bar = BarChart()
    bar.title = "Quarterly Revenue by Line ($K)"
    bar.add_data(Reference(ws, min_col=2, min_row=6, max_col=5, max_row=11), titles_from_data=True)
    bar.set_categories(Reference(ws, min_col=1, min_row=7, max_row=11))
    bar.width = 15.0
    bar.height = 6.2
    ws.add_chart(bar, "A22")

    pie = PieChart()
    pie.title = "Q1 Revenue Mix by Line ($K)"
    pie.add_data(Reference(ws, min_col=2, min_row=6, max_col=2, max_row=12), titles_from_data=True)
    pie.set_categories(Reference(ws, min_col=1, min_row=7, max_row=12))
    pie.width = 14.0
    pie.height = 6.2
    ws.add_chart(pie, "F22")

    # ------------------------------------------------------------------
    # Tab 2: Quarterly P&L
    # ------------------------------------------------------------------
    pl = wb.create_sheet("Quarterly P&L")
    pl_headers = ["Line Item ($K)", "Q1", "Q2", "Q3", "Q4", "FY2026"]
    for c, h in enumerate(pl_headers, start=1):
        cell = pl.cell(row=1, column=c, value=h)
        cell.fill = hdr_fill
        cell.font = f_hdr
        cell.alignment = align_l if c == 1 else align_r

    pl_rows = [
        ("Total Revenue", "='Executive Summary'!B19", "='Executive Summary'!C19", "='Executive Summary'!D19", "='Executive Summary'!E19", "=SUM(B2:E2)", "$#,##0"),
        ("Hosting & Infra", 2840, 2990, 3150, 3310, "=SUM(B3:E3)", "$#,##0"),
        ("Customer Support", 1120, 1180, 1240, 1290, "=SUM(B4:E4)", "$#,##0"),
        ("Total COGS", "=B3+B4", "=C3+C4", "=D3+D4", "=E3+E4", "=SUM(B5:E5)", "$#,##0"),
        ("Gross Profit", "=B2-B5", "=C2-C5", "=D2-D5", "=E2-E5", "=SUM(B6:E6)", "$#,##0"),
        ("Gross Margin %", "=B6/B2", "=C6/C2", "=D6/D2", "=E6/E2", "=F6/F2", "0.0%"),
        ("R&D", 4950, 5210, 5480, 5710, "=SUM(B8:E8)", "$#,##0"),
        ("Sales & Marketing", 6120, 6430, 6710, 6980, "=SUM(B9:E9)", "$#,##0"),
        ("G&A", 2180, 2240, 2290, 2340, "=SUM(B10:E10)", "$#,##0"),
        ("EBITDA", "=B6-SUM(B8:B10)", "=C6-SUM(C8:C10)", "=D6-SUM(D8:D10)", "=E6-SUM(E8:E10)", "=SUM(B11:E11)", "$#,##0"),
    ]
    for i, item in enumerate(pl_rows, start=2):
        lbl, q1, q2, q3, q4, fy, fmt = item
        pl.cell(row=i, column=1, value=lbl).font = f_body_bold if lbl in ("Total Revenue", "Gross Profit", "EBITDA") else f_body
        for c, v in enumerate((q1, q2, q3, q4, fy), start=2):
            cc = pl.cell(row=i, column=c, value=v)
            cc.number_format = fmt
            cc.alignment = align_r
    pl.column_dimensions["A"].width = 24
    for col in ("B", "C", "D", "E", "F"):
        pl.column_dimensions[col].width = 14

    # ------------------------------------------------------------------
    # Tab 3: Unit Economics
    # ------------------------------------------------------------------
    ue = wb.create_sheet("Unit Economics")
    ue_headers = ["Segment", "Active Logos", "ARPA ($/yr)", "Gross Margin", "CAC ($)", "Payback (mo)"]
    for c, h in enumerate(ue_headers, start=1):
        cell = ue.cell(row=1, column=c, value=h)
        cell.fill = hdr_fill
        cell.font = f_hdr
        cell.alignment = align_l if c == 1 else align_r
    ue_data = [
        ("Enterprise", 312, 118000, 0.84, 42000, "=ROUND((E5/(C5*D5))*12,1)"),
        ("Upper Mid-Market", 640, 42500, 0.81, 18500, "=ROUND((E6/(C6*D6))*12,1)"),
        ("Mid-Market", 1180, 16800, 0.78, 7200, "=ROUND((E7/(C7*D7))*12,1)"),
        ("Commercial", 2140, 6200, 0.74, 2400, "=ROUND((E8/(C8*D8))*12,1)"),
        ("Startup", 1890, 2400, 0.71, 680, "=ROUND((E9/(C9*D9))*12,1)"),
        ("Developer", 4620, 480, 0.68, 95, "=ROUND((E10/(C10*D10))*12,1)"),
    ]
    for idx, (seg, logos, arpa, gm, cac, pb) in enumerate(ue_data):
        r = 5 + idx
        ue.cell(row=r, column=1, value=seg).font = f_body_bold
        ue.cell(row=r, column=2, value=logos).number_format = "#,##0"
        ue.cell(row=r, column=3, value=arpa).number_format = "$#,##0"
        ue.cell(row=r, column=4, value=gm).number_format = "0%"
        ue.cell(row=r, column=5, value=cac).number_format = "$#,##0"
        ue.cell(row=r, column=6, value=pb).number_format = "0.0"
    ue.column_dimensions["A"].width = 22
    for col in ("B", "C", "D", "E", "F"):
        ue.column_dimensions[col].width = 15

    # ------------------------------------------------------------------
    # Tab 4: Formula Audit (deliberate Risk X-Ray hooks)
    # ------------------------------------------------------------------
    fa = wb.create_sheet("Formula Audit")
    fa_headers = ["Check", "Cell", "Formula / Value", "Why Flagged"]
    for c, h in enumerate(fa_headers, start=1):
        cell = fa.cell(row=1, column=c, value=h)
        cell.fill = sub_banner_fill
        cell.font = f_hdr
    fa.append(["Snapshot Date (volatile)", "B3", "=TODAY()", "Volatile function recalculates on every open"])
    fa.append(["Hardcoded Tax Uplift", "B4", "=1250*0.18", "Magic constants embedded inside formula"])
    fa.append(["EXIT ARR Multiplier", "Executive Summary!I4", "='Executive Summary'!F19*1.12", "Hardcoded 1.12x multiplier in KPI"])
    fa.column_dimensions["A"].width = 28
    fa.column_dimensions["B"].width = 22
    fa.column_dimensions["C"].width = 30
    fa.column_dimensions["D"].width = 46

    out_path.parent.mkdir(parents=True, exist_ok=True)
    tmp_path = out_path.with_suffix(".tmp.xlsx")
    wb.save(tmp_path)

    # Patch drawing/chart XML with exact 2D ranges (1-based Excel refs).
    # ClearGrid Studio fixes the 1-based -> 0-based shift cleanly now.
    chart_ranges = {
        "xl/charts/chart1.xml": ("Quarterly Revenue by Line ($K)", "bar", "Executive Summary!$A$6:$E$11"),
        "xl/charts/chart2.xml": ("Q1 Revenue Mix by Line ($K)", "pie", "Executive Summary!$A$6:$B$12"),
    }
    # Place two charts strictly below row 21 (y=446px -> 4248150 EMU), flush with A:J:
    # Left chart:  x=12px (114300 EMU), w=585px (5572125 EMU), h=250px (2381250 EMU)
    # Gap: 20px
    # Right chart: x=617px (5876925 EMU), w=528px (5029200 EMU), h=250px (2381250 EMU)
    drawing_xml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing"
          xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
          xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
          xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart">
  <xdr:absoluteAnchor>
    <xdr:pos x="114300" y="4248150"/>
    <xdr:ext cx="5572125" cy="2381250"/>
    <xdr:graphicFrame>
      <xdr:nvGraphicFramePr><xdr:cNvPr id="2" name="Chart 1"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>
      <xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm>
      <a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart">
        <c:chart r:id="rId1"/>
      </a:graphicData></a:graphic>
    </xdr:graphicFrame>
    <xdr:clientData/>
  </xdr:absoluteAnchor>
  <xdr:absoluteAnchor>
    <xdr:pos x="5876925" y="4248150"/>
    <xdr:ext cx="5029200" cy="2381250"/>
    <xdr:graphicFrame>
      <xdr:nvGraphicFramePr><xdr:cNvPr id="3" name="Chart 2"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>
      <xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm>
      <a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart">
        <c:chart r:id="rId2"/>
      </a:graphicData></a:graphic>
    </xdr:graphicFrame>
    <xdr:clientData/>
  </xdr:absoluteAnchor>
</xdr:wsDr>"""

    def chart_xml(title: str, kind: str, rng: str) -> str:
        if kind == "pie":
            tag = "c:pieChart"
            extra = ""
        else:
            tag = "c:barChart"
            extra = '<c:barDir val="col"/><c:grouping val="clustered"/>'
        return f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"
              xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <c:chart>
    <c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>{title}</a:t></a:r></a:p></c:rich></c:tx></c:title>
    <c:plotArea>
      <{tag}>
        {extra}
        <c:ser>
          <c:idx val="0"/><c:order val="0"/>
          <c:tx><c:v>{title}</c:v></c:tx>
          <c:val><c:numRef><c:f>{rng}</c:f></c:numRef></c:val>
        </c:ser>
      </{tag}>
    </c:plotArea>
  </c:chart>
</c:chartSpace>"""

    with zipfile.ZipFile(tmp_path, "r") as zin, zipfile.ZipFile(out_path, "w", zipfile.ZIP_DEFLATED) as zout:
        for item in zin.infolist():
            if item.filename in chart_ranges:
                title, kind, rng = chart_ranges[item.filename]
                zout.writestr(item, chart_xml(title, kind, rng).encode("utf-8"))
            elif item.filename == "xl/drawings/drawing1.xml":
                zout.writestr(item, drawing_xml.encode("utf-8"))
            else:
                zout.writestr(item, zin.read(item.filename))

    tmp_path.unlink(missing_ok=True)
    print(f"Wrote {out_path} ({out_path.stat().st_size} bytes)")


if __name__ == "__main__":
    dest = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else pathlib.Path("tmp/fy2026_showcase.xlsx")
    make_workbook(dest)
