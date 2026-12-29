// ClearGrid Studio — Ribbon tab content renderer
import { BORDER_GLYPH_MAP } from "./constants.js";
import { state, esc, ic, brText, t, activeCell, isCellInMerge } from "./state.js";
import { numFmtLabel } from "./format_cells.js";

export function renderRibbon() {
  const s = state.snap;
  const ac = activeCell() || {};
  const prCount = s.prBranch ? s.prBranch.total : 0;

  if (state.tab === "Insert") {
    return `
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-cmd="insert.pivot">${ic("pivot")}<span>${esc(t("pivot_table"))}</span></button>
        <button class="rib-big" data-cmd="insert.table">${ic("table")}<span>${esc(t("table"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_tables"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-cmd="insert.chart_bar">${ic("chartBar")}<span>${esc(t("bar_chart"))}</span></button>
        <button class="rib-big" data-cmd="insert.chart_line">${ic("chartLine")}<span>${esc(t("line_chart"))}</span></button>
        <button class="rib-big" data-cmd="insert.chart_pie">${ic("chartPie")}<span>${esc(t("pie_chart"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_charts"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-cmd="insert.sparkline">${ic("sparkline")}<span>${esc(t("sparkline"))}</span></button>
        <button class="rib-big" data-cmd="insert.checkbox">${ic("checkbox")}<span>${esc(t("checkbox"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_micro"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-open-modal="link">${ic("link")}<span>${esc(t("link"))}</span></button>
        <button class="rib-big" data-open-modal="comment">${ic("comment")}<span>${esc(t("comment"))}</span></button>
        <button class="rib-big" data-open-modal="symbol">${ic("symbol")}<span>${esc(t("symbol"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_links_text"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-cmd="insert.sheet">${ic("plus")}<span>${esc(t("new_sheet"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_sheets"))}</div></div>`;
  }

  if (state.tab === "Draw") {
    const tools = [["select", "cursor", t("tool_select")], ["pen", "pen", t("tool_pen")], ["highlighter", "brush", t("tool_highlighter")]];
    const colors = ["#0F7643", "#2563EB", "#D97706", "#DC2626", "#7C3AED", "#191C1E"];
    return `
      <div class="rib-group"><div class="rib-group-body">
        ${tools.map(([id, icon, lbl]) => `<button class="rib-big ${s.drawTool === id ? "active" : ""}" data-cmd="draw.tool" data-arg-tool="${id}">${ic(icon)}<span>${esc(lbl)}</span></button>`).join("")}
      </div><div class="rib-group-foot">${esc(t("grp_tools"))}</div></div>
      <div class="rib-group"><div class="rib-group-body" style="align-items:center;gap:6px;padding-top:12px">
        ${colors.map((c) => `<button class="swatch" style="background:${c};${s.drawColor === c ? "outline:2px solid var(--accent);outline-offset:1px" : ""}" title="${c}" data-cmd="draw.color" data-arg-color="${c}"></button>`).join("")}
      </div><div class="rib-group-foot">${esc(t("grp_ink_color"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-cmd="draw.clear">${ic("trash")}<span>${esc(t("clear_ink"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_edit"))}</div></div>`;
  }

  if (state.tab === "Page Layout") {
    return `
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-cmd="page.orientation">${ic("pageLayout")}<span>${esc(s.settings.pageOrientation === "landscape" ? t("landscape") : t("portrait"))}</span></button>
        <div class="rib-col" style="justify-content:center;gap:4px">
          <select class="rib-select" id="rib-page-size">${["A4", "Letter", "Legal"].map((p) => `<option ${s.settings.pageSize === p ? "selected" : ""}>${p}</option>`).join("")}</select>
          <select class="rib-select" id="rib-page-margins">${["normal", "narrow", "wide"].map((m) => `<option value="${m}" ${s.settings.pageMargins === m ? "selected" : ""}>${esc(t("margins_lbl"))}: ${esc(t(`margin_${m}`))}</option>`).join("")}</select>
        </div>
        <button class="rib-big" data-cmd="page.print_area">${ic("table")}<span>${esc(t("print_area"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_page_setup"))}</div></div>
      <div class="rib-group"><div class="rib-group-body" style="align-items:center;gap:6px">
        <button class="rib-sm" data-cmd="page.scale" data-arg-value="${Math.max(50, s.settings.pageScale - 10)}">−10%</button>
        <b style="min-width:42px;text-align:center">${s.settings.pageScale}%</b>
        <button class="rib-sm" data-cmd="page.scale" data-arg-value="${Math.min(200, s.settings.pageScale + 10)}">+10%</button>
      </div><div class="rib-group-foot">${esc(t("grp_scale_fit"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-open-bs="print">${ic("print")}<span>${esc(t("print_preview"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_output"))}</div></div>`;
  }

  if (state.tab === "Formulas") {
    return `
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-open-modal="fn">${ic("fx")}<span>${brText(t("insert_fn"))}</span></button>
        <button class="rib-big" data-cmd="home.autosum" data-arg-func="SUM">${ic("sum")}<span>${esc(t("autosum"))}</span></button>
        <div class="rib-col">
          <button class="rib-sm" data-open-fn-cat="Financial">${esc(t("fn_financial"))}</button>
          <button class="rib-sm" data-open-fn-cat="Logical">${esc(t("fn_logical"))}</button>
          <button class="rib-sm" data-open-fn-cat="Lookup">${esc(t("fn_lookup"))}</button>
        </div>
        <div class="rib-col">
          <button class="rib-sm" data-open-fn-cat="Math">${esc(t("fn_math"))}</button>
          <button class="rib-sm" data-open-fn-cat="Stats">${esc(t("fn_stats"))}</button>
          <button class="rib-sm" data-open-fn-cat="Text">${esc(t("fn_text"))}</button>
        </div>
      </div><div class="rib-group-foot">${esc(t("grp_fn_lib", { n: s.fnCount }))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-open-modal="names">${ic("format")}<span>${brText(t("name_manager"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_defined_names"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <div class="rib-col">
          <button class="rib-sm" data-cmd="formulas.trace_precedents">${ic("chevR")} ${esc(t("trace_prec"))}</button>
          <button class="rib-sm" data-cmd="formulas.trace_dependents">${ic("chevL")} ${esc(t("trace_dep"))}</button>
          <button class="rib-sm" data-cmd="formulas.remove_arrows">${ic("x")} ${esc(t("remove_arrows"))}</button>
        </div>
        <button class="rib-big ${state.drawer === "xray" && state.xrayTab === "trace" ? "active" : ""}" data-open-xray="trace">${ic("xray")}<span>${brText(t("xray_dbg"))}</span></button>
        <button class="rib-big ${state.drawer === "xray" && state.xrayTab === "heatmap" ? "active" : ""}" data-cmd="formulas.heatmap">${ic("heatmap")}<span>${brText(t("recalc_heatmap"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_fn_audit"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-cmd="formulas.recalc">${ic("play")}<span>${brText(t("calc_now"))}</span></button>
        <button class="rib-big ${s.settings.showFormulas ? "active" : ""}" data-cmd="formulas.show_formulas">${ic("fx")}<span>${brText(t("show_formulas"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_calculation"))}</div></div>`;
  }

  if (state.tab === "Data") {
    return `
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-cmd="data.import_csv">${ic("download")}<span>${esc(t("from_csv"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_get_data"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-cmd="data.sort_asc">${ic("sortAsc")}<span>${esc(t("sort_az"))}</span></button>
        <button class="rib-big" data-cmd="data.sort_desc">${ic("sortDesc")}<span>${esc(t("sort_za"))}</span></button>
        <button class="rib-big ${s.filterRange ? "active" : ""}" data-cmd="data.filter_toggle">${ic("filter")}<span>${esc(t("filter"))}</span></button>
        <button class="rib-sm" style="align-self:center" data-cmd="data.filter_clear">${esc(t("clear"))}</button>
      </div><div class="rib-group-foot">${esc(t("grp_sort_filter"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-cmd="data.text_to_columns" data-open-modal="textcols">${ic("table")}<span>${brText(t("text_to_cols"))}</span></button>
        <button class="rib-big" data-cmd="data.dedupe">${ic("deleteRow")}<span>${brText(t("remove_dups"))}</span></button>
        <button class="rib-big" data-open-modal="dv_config">${ic("validation")}<span>${brText(t("dv_btn"))}</span></button>
        <button class="rib-big" data-open-modal="goalseek">${ic("goalSeek")}<span>${brText(t("goal_seek"))}</span></button>
        <button class="rib-big" data-cmd="data.subtotal">${ic("sum")}<span>${brText(t("subtotal"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_data_tools"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big ${s.pivot.open ? "active" : ""}" data-cmd="data.pivot_toggle">${ic("pivot")}<span>${esc(t("pivot_fields"))}</span></button>
        <button class="rib-big ${state.drawer === "sql" ? "active" : ""}" data-open-sql="1">${ic("table")}<span>${esc(t("sql_btn"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_analyze"))}</div></div>`;
  }

  if (state.tab === "Review") {
    return `
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big ${state.drawer === "pr" ? "active" : ""}" data-open-pr="1">${ic("prDiff")}<span>${brText(t("agent_pr_lbl", { n: prCount }))}</span></button>
        <div class="rib-pr-stack">
          <button class="btn-accent-sm" data-cmd="review.pr_accept_all">${ic("check")} ${esc(t("accept_change"))}</button>
          <button class="btn-danger-outline" data-cmd="review.pr_reject_all">${ic("x")} ${esc(t("reject_change"))}</button>
        </div>
      </div><div class="rib-group-foot">${esc(t("grp_agent_pr"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-cmd="review.risk_audit" data-open-xray="1">${ic("risk")}<span>${brText(t("risk_audit"))}</span></button>
        <button class="rib-big" data-open-bs="info">${ic("info")}<span>${brText(t("wb_stats"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_audit"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-open-modal="comment">${ic("comment")}<span>${brText(t("new_comment"))}</span></button>
        <button class="rib-big ${s.settings.showComments ? "active" : ""}" data-cmd="review.comments_toggle">${ic("comment")}<span>${brText(t("show_comments"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_comments"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big ${s.protected ? "active" : ""}" data-cmd="review.protect_toggle">${ic("protect")}<span>${brText(s.protected ? t("unprotect_sheet") : t("protect_sheet"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_protect"))}</div></div>`;
  }

  if (state.tab === "View") {
    return `
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big ${s.settings.viewMode === "normal" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="normal">${ic("normalView")}<span>${esc(t("view_normal"))}</span></button>
        <button class="rib-big ${s.settings.viewMode === "break" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="break">${ic("pageBreak")}<span>${esc(t("view_break"))}</span></button>
        <button class="rib-big ${s.settings.viewMode === "layout" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="layout">${ic("pageLayout")}<span>${esc(t("view_layout"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_wb_views"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <div class="rib-col" style="padding:2px 4px;gap:2px">
          <label class="rib-sm"><input type="checkbox" ${s.settings.showGridlines ? "checked" : ""} data-toggle-cmd="view.gridlines"> ${esc(t("gridlines"))}</label>
          <label class="rib-sm"><input type="checkbox" ${s.settings.showHeadings ? "checked" : ""} data-toggle-cmd="view.headings"> ${esc(t("headings"))}</label>
        </div>
        <div class="rib-col" style="padding:2px 4px;gap:2px">
          <label class="rib-sm"><input type="checkbox" ${s.settings.showFormulaBar ? "checked" : ""} data-toggle-cmd="view.formula_bar"> ${esc(t("formula_bar"))}</label>
          <label class="rib-sm"><input type="checkbox" ${s.settings.showRuler ? "checked" : ""} data-toggle-cmd="view.ruler"> ${esc(t("ruler"))}</label>
        </div>
      </div><div class="rib-group-foot">${esc(t("grp_show"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big ${(s.freezeRows > 0 || s.freezeCols > 0) ? "active" : ""}" data-open-freeze="1">${ic("freeze")}<span>${brText(t("freeze_panes"))} ▾</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_window"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-cmd="view.zoom" data-arg-value="100">${ic("search")}<span>100%</span></button>
        <button class="rib-big" data-cmd="view.theme">${ic(s.settings.theme === "dark" ? "sun" : "moon")}<span>${esc(t("theme"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_zoom_theme"))}</div></div>`;
  }

  if (state.tab === "Automate") {
    return `
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big ${s.settings.macroRecording ? "active" : ""}" data-cmd="automate.record_toggle">${ic("rec")}<span>${brText(s.settings.macroRecording ? t("stop_steps") : t("rec_steps"))}</span></button>
        <button class="rib-big" data-cmd="automate.replay">${ic("play")}<span>${brText(t("replay", { n: s.settings.recordedSteps.length }))}</span></button>
        <button class="rib-big" data-cmd="automate.clear">${ic("trash")}<span>${esc(t("clear"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_macro_rec"))}</div></div>
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-open-pr="1">${ic("prDiff")}<span>${brText(t("agent_branches"))}</span></button>
        <button class="rib-big" data-cmd="review.pr_create_demo">${ic("plus")}<span>${brText(t("load_demo_pr"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_agent_sandbox"))}</div></div>`;
  }

  if (state.tab === "Help") {
    return `
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-open-modal="help">${ic("info")}<span>${brText(t("shortcuts_about"))}</span></button>
        <button class="rib-big" data-open-modal="palette">${ic("search")}<span>${brText(t("cmd_search"))}</span></button>
        <button class="rib-big" data-open-modal="fn">${ic("fx")}<span>${brText(t("fn_docs"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_help"))}</div></div>`;
  }

  // Default: Home (classic 7-group order matching Stitch screen)
  return `
    <div class="rib-group"><div class="rib-group-body">
      <div class="paste-split-big">
        <button class="ps-main" data-cmd="home.paste">${ic("paste")}<span>${esc(t("paste"))}</span></button>
        <button class="ps-caret" data-open-paste="1" aria-label="${esc(t("paste_special"))}">▾</button>
      </div>
      <div class="rib-col">
        <button class="rib-sm" data-cmd="home.cut">${ic("cut")} ${esc(t("cut"))}</button>
        <button class="rib-sm" data-cmd="home.copy">${ic("copy")} ${esc(t("copy"))}</button>
        <button class="rib-sm ${s.formatPainterActive ? "active" : ""}" data-cmd="home.format_painter">${ic("brush")} ${esc(t("format_painter"))}</button>
      </div>
    </div><div class="rib-group-foot">${esc(t("grp_clipboard"))}<button class="rib-launcher" title="${esc(t("paste_special"))}" data-open-modal="paste_special">↘</button></div></div>

    <div class="rib-group"><div class="rib-group-body">
      <div class="rib-col">
        <div class="rib-row">
          <select class="rib-select" id="rib-font-fam" style="width:94px">${["Inter", "Segoe UI", "Calibri", "Arial", "Consolas"].map((f) => `<option ${(ac.fontFamily || s.settings.defaultFont || "Inter") === f ? "selected" : ""}>${f}</option>`).join("")}</select>
          <select class="rib-select" id="rib-font-sz" style="width:44px">${[9, 10, 11, 12, 13, 14, 16, 18, 20, 24].map((z) => `<option value="${z}" ${(ac.fontSize || s.settings.defaultFontSize || 11) === z ? "selected" : ""}>${z}</option>`).join("")}</select>
          <button class="rib-ico" title="${esc(t("font_inc_tip"))}" data-cmd="home.font_inc"><b>A⁺</b></button>
          <button class="rib-ico" title="${esc(t("font_dec_tip"))}" data-cmd="home.font_dec"><b>A⁻</b></button>
        </div>
        <div class="rib-row">
          <button class="rib-ico ${ac.bold ? "active" : ""}" title="${esc(t("bold_tip"))}" data-cmd="home.bold"><b>B</b></button>
          <button class="rib-ico ${ac.italic ? "active" : ""}" title="${esc(t("italic_tip"))}" data-cmd="home.italic"><i>I</i></button>
          <button class="rib-ico ${ac.underline ? "active" : ""}" title="${esc(t("underline_tip"))}" data-cmd="home.underline"><u>U</u></button>
          <button class="rib-ico ${ac.strikethrough ? "active" : ""}" title="${esc(t("strike_tip"))}" data-cmd="home.strike"><s>S</s></button>
          <div class="rib-sep-v"></div>
          <div class="rib-split ${state.borderDrawMode ? "active" : ""}" title="${esc(t("borders_tip"))}">
            <button class="rib-split-main" data-cmd="home.border" data-arg-style="${esc(state.lastBorderStyle)}" data-arg-line-style="${esc(state.borderLineStyle)}" data-arg-color="${esc(state.borderLineColor)}"><span class="border-glyph ${BORDER_GLYPH_MAP[state.lastBorderStyle] || "g-all"}" style="width:12px;height:12px"></span></button>
            <button class="rib-split-caret" data-open-border="1" aria-label="${esc(t("borders_tip"))}">▾</button>
          </div>
          <div class="rib-split" title="${esc(t("fill_tip"))}">
            <button class="rib-split-main" data-cmd="home.bg_color" data-arg-color="${esc(state.lastBgColor)}">${ic("fill")}<span class="color-bar" style="background:${esc(state.lastBgColor)}"></span></button>
            <button class="rib-split-caret" data-open-color="bg" aria-label="${esc(t("fill_tip"))}">▾</button>
          </div>
          <div class="rib-split" title="${esc(t("fg_tip"))}">
            <button class="rib-split-main" data-cmd="home.fg_color" data-arg-color="${esc(state.lastFgColor)}"><b style="font-size:12px">A</b><span class="color-bar" style="background:${esc(state.lastFgColor)}"></span></button>
            <button class="rib-split-caret" data-open-color="fg" aria-label="${esc(t("fg_tip"))}">▾</button>
          </div>
        </div>
      </div>
    </div><div class="rib-group-foot">${esc(t("grp_font"))}<button class="rib-launcher" title="${esc(t("mod_fmt_title"))} — ${esc(t("mod_fmt_font"))}" data-open-fmt="Font">↘</button></div></div>

    <div class="rib-group"><div class="rib-group-body">
      <div class="rib-col">
        <div class="rib-row">
          <button class="rib-ico ${ac.vAlign === "top" ? "active" : ""}" title="${esc(t("align_top"))}" data-cmd="home.align_v" data-arg-value="top">${ic("alignTop")}</button>
          <button class="rib-ico ${ac.vAlign === "middle" ? "active" : ""}" title="${esc(t("align_mid"))}" data-cmd="home.align_v" data-arg-value="middle">${ic("alignMid")}</button>
          <button class="rib-ico ${ac.vAlign === "bottom" ? "active" : ""}" title="${esc(t("align_bot"))}" data-cmd="home.align_v" data-arg-value="bottom">${ic("alignBot")}</button>
          <div class="rib-sep-v"></div>
          <button class="rib-sm ${ac.wrap ? "active" : ""}" data-cmd="home.wrap">${ic("wrap")} ${esc(t("wrap_text"))}</button>
        </div>
        <div class="rib-row">
          <button class="rib-ico ${ac.hAlign === "left" ? "active" : ""}" title="${esc(t("align_left"))}" data-cmd="home.align_h" data-arg-value="left">${ic("alignL")}</button>
          <button class="rib-ico ${ac.hAlign === "center" ? "active" : ""}" title="${esc(t("align_center"))}" data-cmd="home.align_h" data-arg-value="center">${ic("alignC")}</button>
          <button class="rib-ico ${ac.hAlign === "right" ? "active" : ""}" title="${esc(t("align_right"))}" data-cmd="home.align_h" data-arg-value="right">${ic("alignR")}</button>
          <div class="rib-sep-v"></div>
          <div class="rib-split ${isCellInMerge(s, s.activeRow, s.activeCol) ? "active" : ""}">
            <button class="rib-split-main ${isCellInMerge(s, s.activeRow, s.activeCol) ? "active" : ""}" style="padding:0 5px" data-cmd="home.merge" data-arg-mode="${esc(state.lastMergeMode)}">${ic("merge")}<span>${esc(t("merge_center"))}</span></button>
            <button class="rib-split-caret" data-open-merge="1" aria-label="${esc(t("merge_center"))}">▾</button>
          </div>
        </div>
      </div>
    </div><div class="rib-group-foot">${esc(t("grp_alignment"))}<button class="rib-launcher" title="${esc(t("mod_fmt_title"))} — ${esc(t("mod_fmt_align"))}" data-open-fmt="Alignment">↘</button></div></div>

    <div class="rib-group"><div class="rib-group-body">
      <div class="rib-col">
        <div class="rib-row">
          <button class="numfmt-trigger" id="rib-num-fmt-btn" data-open-numfmt="1">
            <span>${esc(numFmtLabel(ac.numFmt || "general"))}</span><span style="font-size:8px;color:var(--text-muted)">▾</span>
          </button>
        </div>
        <div class="rib-row">
          <button class="rib-ico" title="${esc(t("currency_tip"))}" data-cmd="home.currency"><b>$</b></button>
          <button class="rib-ico" title="${esc(t("percent_tip"))}" data-cmd="home.percent"><b>%</b></button>
          <button class="rib-ico" title="${esc(t("comma_tip"))}" data-cmd="home.comma"><b>,</b></button>
          <button class="rib-sm" title="${esc(t("dec_inc_tip"))}" data-cmd="home.dec_inc">.00</button>
          <button class="rib-sm" title="${esc(t("dec_dec_tip"))}" data-cmd="home.dec_dec">.0</button>
        </div>
      </div>
    </div><div class="rib-group-foot">${esc(t("grp_number"))}<button class="rib-launcher" title="${esc(t("mod_fmt_title"))} — ${esc(t("mod_fmt_number"))}" data-open-fmt="Number">↘</button></div></div>

    <div class="rib-group"><div class="rib-group-body">
      <button class="rib-big" data-open-modal="condfmt">${ic("condFmt")}<span>${brText(t("cond_fmt"))}</span></button>
      <button class="rib-big" data-cmd="home.format_table">${ic("table")}<span>${brText(t("format_table"))}</span></button>
      <button class="rib-big" data-cmd="home.cell_style" data-arg-style="good">${ic("styles")}<span>${brText(t("cell_styles"))}</span></button>
    </div><div class="rib-group-foot">${esc(t("grp_styles"))}</div></div>

    <div class="rib-group"><div class="rib-group-body">
      <button class="rib-big" data-cmd="home.insert_row">${ic("insertRow")}<span>${esc(t("insert"))}</span></button>
      <button class="rib-big" data-cmd="home.delete_row">${ic("deleteRow")}<span>${esc(t("delete"))}</span></button>
      <button class="rib-big" data-open-fmt="Number">${ic("format")}<span>${esc(t("format"))}</span></button>
    </div><div class="rib-group-foot">${esc(t("grp_cells"))}</div></div>

    <div class="rib-group"><div class="rib-group-body">
      <div class="rib-col">
        <button class="rib-sm" data-cmd="home.autosum" data-arg-func="SUM">${ic("sum")} ${esc(t("autosum"))}</button>
        <button class="rib-sm" data-cmd="home.fill_down">↓ ${esc(t("fill_down"))}</button>
        <button class="rib-sm" data-cmd="home.clear_contents">${ic("x")} ${esc(t("clear"))}</button>
      </div>
      <button class="rib-big ${s.filterRange ? "active" : ""}" data-cmd="data.filter_toggle">${ic("filter")}<span>${brText(t("sort_filter"))}</span></button>
      <button class="rib-big" data-open-modal="find">${ic("search")}<span>${brText(t("find_select"))}</span></button>
    </div><div class="rib-group-foot">${esc(t("grp_editing"))}</div></div>`;
}
