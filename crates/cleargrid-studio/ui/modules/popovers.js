// ClearGrid Studio — Context menu and ribbon popovers (paste, color, border, numfmt, freeze, merge)
import { THEME_COLORS_GRID, STANDARD_COLORS, LINE_STYLES, BORDER_GLYPH_MAP } from "./constants.js";
import { state, esc, ic, t, activeCell, activeNumericValue, isCellInMerge, safeCssColor, clampPopupPos } from "./state.js";
import { formatLiveSample } from "./format_cells.js";

function computeCtxMenuPos(x, y) {
  const s = state.snap;
  const showMini = s && s.settings && s.settings.showMiniToolbar !== false;
  return clampPopupPos(x, y, showMini ? 336 : 228, showMini ? 390 : 320);
}

export function renderCtxPasteSubmenu() {
  if (!state.ctxMenu || !state.ctxPasteSub) return "";
  const { x, y, kind } = state.ctxMenu;
  if (kind === "row" || kind === "col") return "";
  const pos = computeCtxMenuPos(x, y);
  const vw = window.innerWidth || 1280;
  const vh = window.innerHeight || 800;
  const left = pos.left + 242 <= vw ? pos.left + 242 : Math.max(8, pos.left - 246);
  const top = Math.min(pos.top + 120, Math.max(8, vh - 290));
  return `<div class="paste-gallery-pop" style="left:${left}px;top:${top}px">${renderPasteGalleryInnerHtml()}</div>`;
}

export function renderContextMenu() {
  if (!state.ctxMenu) return "";
  const { x, y, kind, index } = state.ctxMenu;
  if (kind === "row") {
    const hasHidden = !!(state.snap && state.snap.hiddenRows && state.snap.hiddenRows.length > 0);
    const pos = clampPopupPos(x, y, 228, hasHidden ? 156 : 128);
    return `<div class="ctx-wrap" style="left:${pos.left}px;top:${pos.top}px">
      <div class="ctx-menu">
        <button class="ctx-item" data-cmd="home.insert_row" data-arg-row="${index}" data-close-ctx="1"><span>${esc(t("ctx_insert_row"))}</span></button>
        <button class="ctx-item" data-cmd="home.delete_row" data-arg-row="${index}" data-close-ctx="1"><span>${esc(t("ctx_delete_row"))}</span></button>
        <button class="ctx-item" data-cmd="home.hide_row" data-arg-row="${index}" data-close-ctx="1"><span>${esc(t("ctx_hide_row"))}</span></button>
        ${hasHidden ? `<button class="ctx-item" data-cmd="home.unhide_row" data-arg-all="1" data-close-ctx="1"><span>${esc(t("ctx_unhide_row"))}</span></button>` : ""}
        <button class="ctx-item" data-ctx-row-height="${index}"><span>${esc(t("ctx_row_height"))}</span></button>
      </div>
    </div>`;
  }
  if (kind === "col") {
    const hasHidden = !!(state.snap && state.snap.hiddenCols && state.snap.hiddenCols.length > 0);
    const pos = clampPopupPos(x, y, 228, hasHidden ? 156 : 128);
    return `<div class="ctx-wrap" style="left:${pos.left}px;top:${pos.top}px">
      <div class="ctx-menu">
        <button class="ctx-item" data-cmd="home.insert_col" data-arg-col="${index}" data-close-ctx="1"><span>${esc(t("ctx_insert_col"))}</span></button>
        <button class="ctx-item" data-cmd="home.delete_col" data-arg-col="${index}" data-close-ctx="1"><span>${esc(t("ctx_delete_col"))}</span></button>
        <button class="ctx-item" data-cmd="home.hide_col" data-arg-col="${index}" data-close-ctx="1"><span>${esc(t("ctx_hide_col"))}</span></button>
        ${hasHidden ? `<button class="ctx-item" data-cmd="home.unhide_col" data-arg-all="1" data-close-ctx="1"><span>${esc(t("ctx_unhide_col"))}</span></button>` : ""}
        <button class="ctx-item" data-ctx-col-width="${index}"><span>${esc(t("ctx_col_width"))}</span></button>
      </div>
    </div>`;
  }
  const ac = activeCell() || {};
  const s = state.snap;
  const showMini = s.settings.showMiniToolbar !== false;
  const pos = computeCtxMenuPos(x, y);
  const inMerge = isCellInMerge(s, s.activeRow, s.activeCol);
  return `<div class="ctx-wrap" style="left:${pos.left}px;top:${pos.top}px">
    ${showMini ? `<div class="mini-tb">
      <div class="rib-row">
        <select class="rib-select" id="ctx-font" style="width:88px">${["Inter", "Segoe UI", "Calibri", "Arial", "Consolas"].map((f) => `<option ${(ac.fontFamily || "Inter") === f ? "selected" : ""}>${f}</option>`).join("")}</select>
        <select class="rib-select" id="ctx-font-sz" style="width:44px">${[9, 10, 11, 12, 13, 14, 16, 18, 20, 24].map((z) => `<option value="${z}" ${(ac.fontSize || 11) === z ? "selected" : ""}>${z}</option>`).join("")}</select>
        <button class="rib-ico" title="${esc(t("font_inc_tip"))}" data-cmd="home.font_inc"><b>A⁺</b></button>
        <button class="rib-ico" title="${esc(t("font_dec_tip"))}" data-cmd="home.font_dec"><b>A⁻</b></button>
        <div class="rib-sep-v"></div>
        <button class="rib-ico ${ac.bold ? "active" : ""}" title="${esc(t("bold_tip"))}" data-cmd="home.bold"><b>B</b></button>
        <button class="rib-ico ${ac.italic ? "active" : ""}" title="${esc(t("italic_tip"))}" data-cmd="home.italic"><i>I</i></button>
        <button class="rib-ico ${ac.underline ? "active" : ""}" title="${esc(t("underline_tip"))}" data-cmd="home.underline"><u>U</u></button>
        <button class="rib-ico ${ac.strikethrough ? "active" : ""}" title="${esc(t("strike_tip"))}" data-cmd="home.strike"><s>S</s></button>
      </div>
      <div class="rib-row">
        <button class="rib-ico" title="${esc(t("currency_tip"))}" data-cmd="home.currency"><b>$</b></button>
        <button class="rib-ico" title="${esc(t("percent_tip"))}" data-cmd="home.percent"><b>%</b></button>
        <button class="rib-ico" title="${esc(t("comma_tip"))}" data-cmd="home.comma"><b>,</b></button>
        <div class="rib-sep-v"></div>
        <div class="rib-split" title="${esc(t("borders_tip"))}">
          <button class="rib-split-main" data-cmd="home.border" data-arg-style="${esc(state.lastBorderStyle)}" data-arg-line-style="${esc(state.borderLineStyle)}" data-arg-color="${esc(state.borderLineColor)}"><span class="border-glyph ${BORDER_GLYPH_MAP[state.lastBorderStyle] || "g-all"}" style="width:11px;height:11px"></span></button>
          <button class="rib-split-caret" data-open-border="1">▾</button>
        </div>
        <div class="rib-split" title="${esc(t("fill_tip"))}">
          <button class="rib-split-main" data-cmd="home.bg_color" data-arg-color="${esc(state.lastBgColor)}">${ic("fill")}<span class="color-bar" style="background:${esc(state.lastBgColor)}"></span></button>
          <button class="rib-split-caret" data-open-color="bg">▾</button>
        </div>
        <div class="rib-split" title="${esc(t("fg_tip"))}">
          <button class="rib-split-main" data-cmd="home.fg_color" data-arg-color="${esc(state.lastFgColor)}"><b style="font-size:11.5px">A</b><span class="color-bar" style="background:${esc(state.lastFgColor)}"></span></button>
          <button class="rib-split-caret" data-open-color="fg">▾</button>
        </div>
        <div class="rib-sep-v"></div>
        <button class="rib-ico ${inMerge ? "active" : ""}" title="${esc(t("merge_center"))}" data-cmd="home.merge" data-arg-mode="${esc(state.lastMergeMode)}">${ic("merge")}</button>
        <button class="rib-ico ${ac.hAlign === "left" ? "active" : ""}" title="${esc(t("align_left"))}" data-cmd="home.align_h" data-arg-value="left">${ic("alignL")}</button>
        <button class="rib-ico ${ac.hAlign === "center" ? "active" : ""}" title="${esc(t("align_center"))}" data-cmd="home.align_h" data-arg-value="center">${ic("alignC")}</button>
        <button class="rib-ico ${ac.hAlign === "right" ? "active" : ""}" title="${esc(t("align_right"))}" data-cmd="home.align_h" data-arg-value="right">${ic("alignR")}</button>
        <button class="rib-ico ${s.formatPainterActive ? "active" : ""}" title="${esc(t("format_painter"))}" data-cmd="home.format_painter">${ic("brush")}</button>
      </div>
    </div>` : ""}
    <div class="ctx-menu">
      <button class="ctx-item" data-cmd="home.cut" data-close-ctx="1"><span>${esc(t("ctx_cut"))}</span><span class="k">Ctrl+X</span></button>
      <button class="ctx-item" data-cmd="home.copy" data-close-ctx="1"><span>${esc(t("ctx_copy"))}</span><span class="k">Ctrl+C</span></button>
      <button class="ctx-item" data-cmd="home.paste" data-close-ctx="1"><span>${esc(t("paste"))}</span><span class="k">Ctrl+V</span></button>
      <button class="ctx-item ${state.ctxPasteSub ? "active" : ""}" id="btn-ctx-paste-sub"><span>${esc(t("ctx_paste_spec"))}</span><span class="k">▸</span></button>
      <div class="ctx-sep"></div>
      <button class="ctx-item" data-cmd="home.insert_row" data-close-ctx="1"><span>${esc(t("ctx_insert_row"))}</span></button>
      <button class="ctx-item" data-cmd="home.delete_row" data-close-ctx="1"><span>${esc(t("ctx_delete_row"))}</span></button>
      <button class="ctx-item" data-cmd="home.clear_contents" data-close-ctx="1"><span>${esc(t("ctx_clear_contents"))}</span><span class="k">Del</span></button>
      <div class="ctx-sep"></div>
      <button class="ctx-item" data-cmd="data.filter_toggle" data-close-ctx="1"><span>${esc(t("ctx_filter"))}</span><span class="k">›</span></button>
      <button class="ctx-item" data-cmd="data.sort_asc" data-close-ctx="1"><span>${esc(t("ctx_sort_az"))}</span></button>
      <div class="ctx-sep"></div>
      <button class="ctx-item" data-open-modal="comment" data-close-ctx="1"><span>${esc(t("ctx_new_comment"))}</span></button>
      <button class="ctx-item" data-open-fmt="Number" data-close-ctx="1"><span>${esc(t("ctx_format_cells"))}</span><span class="k">Ctrl+1</span></button>
      <button class="ctx-item" data-open-xray="trace" data-close-ctx="1"><span>${esc(t("ctx_xray"))}</span><span class="k">F9</span></button>
    </div>
  </div>`;
}

export function renderPasteGalleryInnerHtml() {
  const tile = (cmd, ico, lbl) => `<button class="paste-tile" data-cmd="${cmd}" data-close-paste="1" data-close-ctx="1" title="${esc(lbl)}">${ico}</button>`;
  return `
    <div class="paste-group-lbl">${esc(t("ps_grp_paste"))}</div>
    <div class="paste-gallery-grid">
      ${tile("home.paste", ic("paste"), t("ps_all"))}
      ${tile("home.paste_formulas", ic("pasteFormulas"), t("ps_form"))}
      ${tile("home.paste_formulas_numfmt", ic("fx"), t("ps_form_num"))}
      ${tile("home.paste_keep_source_fmt", ic("styles"), t("ps_keep_src"))}
      ${tile("home.paste_no_borders", ic("pasteNoBorder"), t("ps_no_borders"))}
      ${tile("home.paste_keep_col_widths", ic("pasteColW"), t("ps_col_widths"))}
      ${tile("home.paste_transpose", ic("pasteTranspose"), t("ps_trans"))}
    </div>
    <div class="border-sep"></div>
    <div class="paste-group-lbl">${esc(t("ps_grp_values"))}</div>
    <div class="paste-gallery-grid">
      ${tile("home.paste_values", ic("pasteValues"), t("ps_val"))}
      ${tile("home.paste_values_numfmt", ic("sum"), t("ps_val_num"))}
      ${tile("home.paste_values_source_fmt", ic("format"), t("ps_val_src"))}
    </div>
    <div class="border-sep"></div>
    <div class="paste-group-lbl">${esc(t("ps_grp_other"))}</div>
    <div class="paste-gallery-grid">
      ${tile("home.paste_format", ic("brush"), t("ps_fmt"))}
      ${tile("home.paste_link", ic("pasteLink"), t("ps_link"))}
    </div>
    <div class="border-sep"></div>
    <button class="border-opt" data-open-modal="paste_special" data-close-paste="1" data-close-ctx="1"><span class="border-opt-left">${ic("paste")}<span>${esc(t("ctx_paste_spec"))}</span></span></button>`;
}

export function renderPasteGalleryPopover() {
  if (!state.pastePop) return "";
  const pos = clampPopupPos(state.pastePop.x, state.pastePop.y, 244, 290);
  return `<div class="paste-gallery-pop" style="left:${pos.left}px;top:${pos.top}px">${renderPasteGalleryInnerHtml()}</div>`;
}

// Unified 4-tier color palette reused across Fill, Font Color, Border Line Color, and Format Cells.
export function renderColorPaletteHtml({ kind, inline, selectedColor, closePop }) {
  const resetLabel = kind === "bg" ? t("pal_no_fill") : t("pal_auto");
  const sel = String(selectedColor || "").toUpperCase();
  const closeAttr = closePop ? ` data-close-color="1"` : "";
  const themeHtml = THEME_COLORS_GRID.map((c, idx) => {
    const isBase = idx < 10;
    const isSel = sel && sel === c.toUpperCase();
    return `<button class="swatch ${isBase ? "base-row" : ""} ${isSel ? "selected" : ""}" style="background:${c}" title="${c}" data-pick-color="${c}" data-color-kind="${kind}"${closeAttr}></button>`;
  }).join("");
  const stdHtml = STANDARD_COLORS.map((c) => {
    const isSel = sel && sel === c.toUpperCase();
    return `<button class="swatch ${isSel ? "selected" : ""}" style="background:${c}" title="${c}" data-pick-color="${c}" data-color-kind="${kind}"${closeAttr}></button>`;
  }).join("");
  const hexVal = /^#[0-9a-fA-F]{6}$/.test(state.palHexValue) ? state.palHexValue : "#0F7643";
  return `<div class="${inline ? "color-pop inline-palette" : "color-pop-inner"}">
    <button class="pal-reset-btn" data-pick-color="" data-color-kind="${kind}"${closeAttr}>
      <span class="pal-reset-box ${kind === "bg" ? "" : "auto"}"></span>
      <span>${esc(resetLabel)}</span>
    </button>
    <div class="pal-tier-lbl">${esc(t("pal_theme_colors"))}</div>
    <div class="swatch-theme-grid">${themeHtml}</div>
    <div class="pal-tier-lbl">${esc(t("pal_std_colors"))}</div>
    <div class="swatch-grid">${stdHtml}</div>
    <div class="pal-more-row">
      ${state.palHexOpen ? `
        <input type="color" class="pal-native-color" id="pal-native-inp" value="${esc(hexVal)}">
        <input type="text" class="pal-hex-inp" id="pal-hex-inp" value="${esc(hexVal)}" maxlength="7" placeholder="#0F7643">
        <button class="pal-apply-btn" data-apply-hex="${kind}"${closeAttr}>${esc(t("opt_ok"))}</button>
      ` : `<button class="pal-more-btn" data-open-hex="1"><span class="border-color-chip" style="background:conic-gradient(#ef4444,#eab308,#22c55e,#3b82f6,#a855f7,#ef4444)"></span><span>${esc(t("pal_more_colors"))}</span></button>`}
    </div>
  </div>`;
}

export function renderColorPopover() {
  if (!state.colorPop) return "";
  const { kind, x, y } = state.colorPop;
  const pos = clampPopupPos(x, y, 214, state.palHexOpen ? 290 : 270);
  return `<div class="color-pop" style="left:${pos.left}px;top:${pos.top}px">${renderColorPaletteHtml({ kind, inline: false, selectedColor: kind === "bg" ? state.lastBgColor : state.lastFgColor, closePop: true })}</div>`;
}

export function renderLineStyleListHtml(closeOnPick) {
  const col = safeCssColor(state.borderLineColor) || "#1E293B";
  return LINE_STYLES.map((ls) => {
    const active = state.borderLineStyle === ls.id;
    let prev = "";
    if (ls.id === "none") {
      prev = `<span style="display:block;width:100%;height:1px;border-bottom:1px dashed var(--grid-line)"></span>`;
    } else if (ls.dbl) {
      prev = `<svg viewBox="0 0 110 12" preserveAspectRatio="none"><line x1="0" y1="3.5" x2="110" y2="3.5" stroke="${esc(col)}" stroke-width="1"/><line x1="0" y1="8.5" x2="110" y2="8.5" stroke="${esc(col)}" stroke-width="1"/></svg>`;
    } else {
      const dash = ls.dash ? ` stroke-dasharray="${ls.dash}"` : "";
      prev = `<svg viewBox="0 0 110 12" preserveAspectRatio="none"><line x1="0" y1="6" x2="110" y2="6" stroke="${esc(col)}" stroke-width="${ls.width}"${dash}/></svg>`;
    }
    return `<button class="line-style-opt ${active ? "active" : ""}" data-pick-line-style="${ls.id}"${closeOnPick ? ` data-auto-pencil="1"` : ""}>
      <span class="line-style-chk">${active ? "✓" : ""}</span>
      <span class="line-style-prev">${prev}</span>
      <span class="line-style-lbl">${esc(t(ls.labelKey))}</span>
    </button>`;
  }).join("");
}

export function renderBorderPopover() {
  if (!state.borderPop) return "";
  // 19 items across 5 sections matching classic spreadsheet workflow:
  // Sec 1 (4): Bottom, Top, Left, Right
  // Sec 2 (4): No Border, All Borders, Outside Borders, Thick Outside Borders
  // Sec 3 (5): Bottom Double, Thick Bottom, Top and Bottom, Top and Thick Bottom, Top and Double Bottom
  // Sec 4 (3): Draw Border, Draw Border Grid, Erase Border
  // Sec 5 (3): Line Color ▸, Line Style ▸, More Borders…
  const presetRow = (k, cls, lbl) => `<button class="border-opt" data-border-preset="${k}"><span class="border-opt-left"><span class="border-glyph ${cls}"></span><span>${esc(lbl)}</span></span></button>`;
  const pos = clampPopupPos(state.borderPop.x, state.borderPop.y, 224, 520);
  let submenuHtml = "";
  if (state.borderSubmenu === "color") {
    const subX = pos.left + 226 + 214 <= (window.innerWidth || 1280) ? pos.left + 226 : Math.max(8, pos.left - 216);
    const subPos = clampPopupPos(subX, pos.top + 360, 214, 290);
    submenuHtml = `<div class="border-submenu color-pop" style="left:${subPos.left}px;top:${subPos.top}px">${renderColorPaletteHtml({ kind: "border", inline: false, selectedColor: state.borderLineColor, closePop: false })}</div>`;
  } else if (state.borderSubmenu === "style") {
    const subX = pos.left + 226 + 252 <= (window.innerWidth || 1280) ? pos.left + 226 : Math.max(8, pos.left - 254);
    const subPos = clampPopupPos(subX, pos.top + 220, 252, 330);
    submenuHtml = `<div class="border-submenu line-style-pop" style="left:${subPos.left}px;top:${subPos.top}px">${renderLineStyleListHtml(true)}</div>`;
  }
  return `<div class="border-pop" style="left:${pos.left}px;top:${pos.top}px">
    ${presetRow("bottom", "g-bottom", t("border_bottom"))}
    ${presetRow("top", "g-top", t("border_top"))}
    ${presetRow("left", "g-left", t("border_left"))}
    ${presetRow("right", "g-right", t("border_right"))}
    <div class="border-sep"></div>
    ${presetRow("none", "g-none", t("border_none"))}
    ${presetRow("all", "g-all", t("border_all"))}
    ${presetRow("outside", "g-outside", t("border_outside"))}
    ${presetRow("thick_box", "g-thick", t("border_thick_box"))}
    <div class="border-sep"></div>
    ${presetRow("double_bottom", "g-double-bottom", t("border_double_bottom"))}
    ${presetRow("thick_bottom", "g-thick-bottom", t("border_thick_bottom"))}
    ${presetRow("top_thin_bottom_thin", "g-top-thin-bottom", t("border_top_thin_bottom"))}
    ${presetRow("top_thick_bottom", "g-top-thick-bottom", t("border_top_thick_bottom"))}
    ${presetRow("top_bottom", "g-tb", t("border_top_double_bottom"))}
    <div class="border-sep"></div>
    <div class="border-sec-lbl">${esc(t("border_sec_draw"))}</div>
    <button class="border-opt ${state.borderDrawMode === "pencil" ? "active" : ""}" data-border-mode="pencil"><span class="border-opt-left">${ic("pencil")}<span>${esc(t("border_draw_pencil"))}</span></span></button>
    <button class="border-opt ${state.borderDrawMode === "grid" ? "active" : ""}" data-border-mode="grid"><span class="border-opt-left">${ic("pencilGrid")}<span>${esc(t("border_draw_grid"))}</span></span></button>
    <button class="border-opt ${state.borderDrawMode === "eraser" ? "active" : ""}" data-border-mode="eraser"><span class="border-opt-left">${ic("eraser")}<span>${esc(t("border_erase"))}</span></span></button>
    <div class="border-sep"></div>
    <button class="border-opt ${state.borderSubmenu === "color" ? "active" : ""}" data-border-sub="color"><span class="border-opt-left"><span class="border-color-chip" style="background:${esc(safeCssColor(state.borderLineColor) || "#1E293B")}"></span><span>${esc(t("border_line_color"))}</span></span><span class="sub-arr">▸</span></button>
    <button class="border-opt ${state.borderSubmenu === "style" ? "active" : ""}" data-border-sub="style"><span class="border-opt-left">${ic("borders")}<span>${esc(t("border_line_style"))}</span></span><span class="sub-arr">▸</span></button>
    <button class="border-opt" data-open-fmt="Border" data-close-border="1"><span class="border-opt-left">${ic("format")}<span>${esc(t("border_more"))}</span></span></button>
  </div>${submenuHtml}`;
}

export function renderNumFmtPopover() {
  if (!state.numFmtPop) return "";
  const ac = activeCell() || {};
  const curFmt = ac.numFmt || "general";
  const { hasNum, num, raw } = activeNumericValue();
  const items = [
    ["general", t("fmt_general")],
    ["number2", t("fmt_number")],
    ["currency", t("fmt_currency")],
    ["accounting", t("fmt_accounting")],
    ["date", t("fmt_short_date")],
    ["long_date", t("fmt_long_date")],
    ["time", t("fmt_time")],
    ["percent", t("fmt_percent")],
    ["fraction", t("fmt_fraction")],
    ["scientific", t("fmt_scientific")],
    ["text", t("fmt_text")],
  ];
  const pos = clampPopupPos(state.numFmtPop.x, state.numFmtPop.y, 238, 490);
  return `<div class="numfmt-pop" style="left:${pos.left}px;top:${pos.top}px">
    ${items.map(([id, lbl]) => {
      const sample = formatLiveSample(hasNum ? num : NaN, raw, id);
      const isActive = curFmt === id || (id === "date" && curFmt === "short_date");
      return `<button class="numfmt-opt ${isActive ? "active" : ""}" data-cmd="home.num_fmt" data-arg-value="${id}" data-close-numfmt="1">
        <div class="numfmt-opt-top"><span>${esc(lbl)}</span>${isActive ? "<span>✓</span>" : ""}</div>
        <div class="numfmt-opt-sample">${esc(sample)}</div>
      </button>`;
    }).join("")}
    <div class="border-sep"></div>
    <button class="border-opt" data-open-fmt="Number" data-close-numfmt="1"><span class="border-opt-left">${ic("format")}<span>${esc(t("fmt_more"))}</span></span></button>
  </div>`;
}

export function renderFreezePopover() {
  if (!state.freezePop) return "";
  const s = state.snap;
  const isFrozen = s.freezeRows > 0 || s.freezeCols > 0;
  const isTopRow = s.freezeRows === 1 && s.freezeCols === 0;
  const isFirstCol = s.freezeRows === 0 && s.freezeCols === 1;
  const isCustom = isFrozen && !isTopRow && !isFirstCol;
  const pos = clampPopupPos(state.freezePop.x, state.freezePop.y, 250, isFrozen ? 230 : 170);
  return `<div class="menu-pop" style="left:${pos.left}px;top:${pos.top}px;width:250px">
    ${isFrozen ? `<button class="menu-pop-item" data-cmd="view.unfreeze" data-close-freeze="1">${ic("x")}<div><div class="menu-pop-title">${esc(t("unfreeze_panes"))}</div><div class="menu-pop-desc">${esc(t("unfreeze_desc"))}</div></div></button><div class="border-sep"></div>` : ""}
    <button class="menu-pop-item ${isCustom ? "active" : ""}" data-cmd="view.freeze_panes" data-close-freeze="1">${ic("freeze")}<div><div class="menu-pop-title">${esc(t("freeze_panes_opt"))}${isCustom ? " ✓" : ""}</div><div class="menu-pop-desc">${esc(t("freeze_panes_desc"))}</div></div></button>
    <button class="menu-pop-item ${isTopRow ? "active" : ""}" data-cmd="view.freeze_top_row" data-close-freeze="1">${ic("freeze")}<div><div class="menu-pop-title">${esc(t("freeze_top_opt"))}${isTopRow ? " ✓" : ""}</div><div class="menu-pop-desc">${esc(t("freeze_top_desc"))}</div></div></button>
    <button class="menu-pop-item ${isFirstCol ? "active" : ""}" data-cmd="view.freeze_first_col" data-close-freeze="1">${ic("freeze")}<div><div class="menu-pop-title">${esc(t("freeze_col_opt"))}${isFirstCol ? " ✓" : ""}</div><div class="menu-pop-desc">${esc(t("freeze_col_desc"))}</div></div></button>
  </div>`;
}

export function renderMergePopover() {
  if (!state.mergePop) return "";
  const pos = clampPopupPos(state.mergePop.x, state.mergePop.y, 210, 150);
  return `<div class="menu-pop" style="left:${pos.left}px;top:${pos.top}px;width:210px">
    <button class="menu-pop-item" data-pick-merge="merge_center">${ic("merge")}<div><div class="menu-pop-title">${esc(t("merge_center"))}</div></div></button>
    <button class="menu-pop-item" data-pick-merge="merge_across">${ic("merge")}<div><div class="menu-pop-title">${esc(t("merge_across"))}</div></div></button>
    <button class="menu-pop-item" data-pick-merge="merge_cells">${ic("merge")}<div><div class="menu-pop-title">${esc(t("merge_cells"))}</div></div></button>
    <div class="border-sep"></div>
    <button class="menu-pop-item" data-pick-merge="unmerge">${ic("x")}<div><div class="menu-pop-title">${esc(t("unmerge_cells"))}</div></div></button>
  </div>`;
}
