// ClearGrid Studio — Modal dialogs renderer
import { FMT_PRESETS, SYMBOLS, PATTERN_STYLES } from "./constants.js";
import { state, esc, ic, t, activeCell, activeNumericValue, safeCssColor, safeCssFontFamily } from "./state.js";
import { findDvRule } from "./data_validation.js";
import { initFmtDraft, buildPatternDefSvg, buildOrientationDialSvg, buildBorderPreviewSvg, formatLiveSample } from "./format_cells.js";
import { renderColorPaletteHtml, renderLineStyleListHtml } from "./popovers.js";

export function fnSelectedEntry() {
  return state.fnResults.find((f) => f.name === state.fnSelected) || state.fnResults[0];
}

export function renderFnListHtml() {
  const sel = fnSelectedEntry();
  return state.fnResults.map((f) => `<button class="fn-item ${sel && sel.name === f.name ? "active" : ""}" data-fn-pick="${esc(f.name)}"><b>${esc(f.name)}</b><span style="color:var(--text-muted);font-size:11px;text-align:right">${esc(f.category)} · ${esc(f.description.slice(0, 56))}</span></button>`).join("") || `<div style="padding:12px;color:var(--text-muted)">${esc(t("mod_fn_none"))}</div>`;
}

export function renderFnDocHtml(sel) {
  return sel ? `<div class="fn-sig">${esc(sel.signature)}</div><div style="font-size:11.5px;margin-top:4px">${esc(sel.description)}</div>` : "";
}

// Update the open Functions modal in place (no full render(), keeps input focus/caret).
export function updateFnModalLive() {
  const list = document.getElementById("fn-list");
  const doc = document.getElementById("fn-doc");
  const btn = document.getElementById("btn-insert-fn");
  const sel = fnSelectedEntry();
  if (list) list.innerHTML = renderFnListHtml();
  if (doc) {
    doc.innerHTML = renderFnDocHtml(sel);
    doc.style.display = sel ? "" : "none";
  }
  if (btn) btn.disabled = !sel;
}

export function renderModal() {
  if (!state.modal) return "";
  const s = state.snap;
  const ac = activeCell() || {};
  if (state.modal === "unsaved_confirm" && state.unsavedConfirm) {
    const info = state.unsavedConfirm;
    return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:420px">
      <div class="modal-head"><span>Unsaved Changes</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
      <div class="modal-body" style="font-size:12px;line-height:1.45">${esc(info.message || "You have unsaved changes. Save before continuing?")}</div>
      <div class="modal-foot">
        <button class="btn-secondary" id="btn-unsaved-cancel" data-close-modal="1">${esc(t("opt_cancel"))}</button>
        <button class="btn-danger-outline" id="btn-unsaved-discard">Discard</button>
        <button class="btn-primary" id="btn-unsaved-save">Save</button>
      </div>
    </div></div>`;
  }
  if (state.modal === "input") {
    const p = state.inputPrompt || {};
    return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:380px">
      <div class="modal-head"><span>${esc(p.title || "")}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
      <div class="modal-body">
        <label style="font-size:11px;font-weight:600;display:flex;flex-direction:column;gap:4px">${esc(p.label || p.title || "")}
          <input class="field-input" id="input-modal-inp" autocomplete="off" value="${esc(p.value == null ? "" : p.value)}">
        </label>
      </div>
      <div class="modal-foot"><button class="btn-secondary" data-close-modal="1">${esc(t("opt_cancel"))}</button><button class="btn-primary" id="btn-input-modal-ok">${esc(t("opt_ok"))}</button></div>
    </div></div>`;
  }
  if (state.modal === "format") {
    if (!state.fmtDraft) initFmtDraft();
    const d = state.fmtDraft;
    const tabs = [["Number", t("mod_fmt_number")], ["Alignment", t("mod_fmt_align")], ["Font", t("mod_fmt_font")], ["Border", t("mod_fmt_border")], ["Fill", t("mod_fmt_fill")], ["Protection", t("mod_fmt_prot")]];
    const cats = Object.keys(FMT_PRESETS);
    const presets = FMT_PRESETS[d.numCat] || ["general"];
    const { hasNum, num, raw } = activeNumericValue();
    const liveSample = formatLiveSample(hasNum ? num : NaN, raw, d.customFmt || d.numFmt || "general", Boolean(s && s.date1904));
    const fontSampleDeco = [d.underlineStyle && d.underlineStyle !== "none" ? "underline" : "", d.strikethrough ? "line-through" : ""].filter(Boolean).join(" ") || "none";
    const fontSampleStyle = `font-family:'${esc(safeCssFontFamily(d.fontFamily) || "Inter")}',var(--font-ui);font-size:${Math.min(28, d.fontSize || 11)}px;font-weight:${d.fontStyle === "bold" || d.fontStyle === "bold_italic" ? 700 : 400};font-style:${d.fontStyle === "italic" || d.fontStyle === "bold_italic" ? "italic" : "normal"};text-decoration:${fontSampleDeco};color:${esc(safeCssColor(d.fgColor) || "var(--text)")};${d.superscript ? "vertical-align:super;font-size:0.75em;" : ""}${d.subscript ? "vertical-align:sub;font-size:0.75em;" : ""}`;
    const fillPreviewBg = safeCssColor(d.bgColor) || "var(--grid-bg)";
    const fmtCatLabel = (c) => {
      const keyMap = { General: "fmt_general", Number: "fmt_number", Currency: "fmt_currency", Accounting: "fmt_accounting", Date: "fmt_date", Time: "fmt_time", Percentage: "fmt_percent", Fraction: "fmt_fraction", Scientific: "fmt_scientific", Text: "fmt_text", Special: "fmt_special", Custom: "fmt_custom" };
      return t(keyMap[c] || "fmt_general");
    };
    const edgeActive = (k) => !!(d.borderEdges && d.borderEdges[k]);
    return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card fmt-modal-card">
      <div class="modal-head"><span>${ic("format")} ${esc(t("mod_fmt_title"))} <span class="badge-pill gray" style="margin-left:6px">${esc(s.selRange || s.activeAddr)}</span></span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
      <div class="modal-body">
        <div class="modal-tabs">${tabs.map(([id, lbl]) => `<button class="modal-tab ${state.fmtTab === id ? "active" : ""}" data-fmt-tab="${id}">${esc(lbl)}</button>`).join("")}</div>
        ${state.fmtTab === "Number" ? `
          <div style="display:grid;grid-template-columns:150px 1fr;gap:14px">
            <div style="border:1px solid var(--ribbon-border);border-radius:6px;padding:4px;max-height:260px;overflow:auto">${cats.map((c) => `<button class="list-row-btn ${d.numCat === c ? "active" : ""}" data-fmt-cat="${c}">${esc(fmtCatLabel(c))}</button>`).join("")}</div>
            <div>
              <div class="sample-box"><div><div style="font-size:10px;color:var(--text-muted)">${esc(t("mod_sample_prev"))}</div><div class="sample-pos">${esc(liveSample)}</div></div><div style="text-align:right"><div style="font-size:10px;color:var(--text-muted)">${esc(t("mod_neg_val"))}</div><div class="sample-neg">-230</div></div></div>
              <label style="font-size:11px;font-weight:600">${esc(t("mod_type"))}<input class="field-input" id="fmt-custom" value="${esc(d.customFmt)}" style="margin-top:4px;font-family:var(--font-mono)"></label>
              <div style="border:1px solid var(--ribbon-border);border-radius:6px;margin-top:8px;padding:4px;max-height:130px;overflow:auto">
                ${presets.map((p) => `<button class="list-row-btn ${d.customFmt === p ? "active" : ""}" data-fmt-preset="${esc(p)}" style="font-family:var(--font-mono)">${esc(p)}</button>`).join("")}
              </div>
            </div>
          </div>` : state.fmtTab === "Alignment" ? `
          <div style="display:grid;grid-template-columns:1fr 176px;gap:14px;align-items:start">
            <div style="display:flex;flex-direction:column;gap:10px">
              <div style="display:grid;grid-template-columns:1fr 82px;gap:8px">
                <label style="font-size:11px;font-weight:600">${esc(t("mod_halign"))}<select class="field-input" id="fmt-halign" style="margin-top:3px">${[["auto", "al_general"], ["left", "al_left"], ["center", "al_center"], ["right", "al_right"], ["fill", "al_fill"], ["justify", "al_justify"], ["distributed", "al_distributed"]].map(([v, lk]) => `<option value="${v}" ${d.hAlign === v ? "selected" : ""}>${esc(t(lk))}</option>`).join("")}</select></label>
                <label style="font-size:11px;font-weight:600">${esc(t("fmt_indent"))}<input class="field-input" type="number" min="0" max="15" id="fmt-indent" value="${d.indent}" style="margin-top:3px"></label>
              </div>
              <label style="font-size:11px;font-weight:600">${esc(t("mod_valign"))}<select class="field-input" id="fmt-valign" style="margin-top:3px">${[["top", "al_top"], ["middle", "al_center"], ["bottom", "al_bottom"], ["justify", "al_justify"], ["distributed", "al_distributed"]].map(([v, lk]) => `<option value="${v}" ${d.vAlign === v ? "selected" : ""}>${esc(t(lk))}</option>`).join("")}</select></label>
              <div style="display:flex;flex-direction:column;gap:5px;padding-top:2px">
                <label class="ps-radio-lbl"><input type="checkbox" id="fmt-wrap" ${d.wrap ? "checked" : ""}> ${esc(t("wrap_text"))}</label>
                <label class="ps-radio-lbl"><input type="checkbox" id="fmt-shrink" ${d.shrinkToFit ? "checked" : ""}> ${esc(t("fmt_shrink"))}</label>
                <label class="ps-radio-lbl"><input type="checkbox" id="fmt-merge" ${d.mergeCells ? "checked" : ""}> ${esc(t("fmt_merge_cells"))}</label>
              </div>
              <label style="font-size:11px;font-weight:600">${esc(t("fmt_text_dir"))}<select class="field-input" id="fmt-dir" style="margin-top:3px">${[["context", "dir_context"], ["ltr", "dir_ltr"], ["rtl", "dir_rtl"]].map(([v, lk]) => `<option value="${v}" ${d.readingOrder === v ? "selected" : ""}>${esc(t(lk))}</option>`).join("")}</select></label>
            </div>
            <div class="fmt-dial-wrap">
              <div style="font-size:11px;font-weight:700">${esc(t("fmt_orientation"))}</div>
              ${buildOrientationDialSvg(d.textRotation)}
              <div style="display:flex;align-items:center;gap:6px">
                <input class="field-input" type="number" min="-90" max="90" id="fmt-rot-deg" value="${d.textRotation}" style="width:64px;text-align:center">
                <span style="font-size:11px;color:var(--text-muted)">${esc(t("fmt_degrees"))}</span>
              </div>
            </div>
          </div>` : state.fmtTab === "Font" ? `
          <div style="display:grid;grid-template-columns:1.2fr 1fr 78px;gap:10px">
            <div>
              <div style="font-size:11px;font-weight:600;margin-bottom:3px">${esc(t("mod_font_fam"))}</div>
              <div class="fmt-font-list">${["Inter", "Segoe UI", "Calibri", "Arial", "Consolas", "Georgia", "Times New Roman", "Verdana"].map((f) => `<button class="fmt-opt-row ${d.fontFamily === f ? "active" : ""}" data-fmt-font="${f}" style="font-family:'${f}'">${f}</button>`).join("")}</div>
            </div>
            <div>
              <div style="font-size:11px;font-weight:600;margin-bottom:3px">${esc(t("fmt_font_style"))}</div>
              <div class="fmt-font-list">${[["regular", "fstyle_regular"], ["italic", "fstyle_italic"], ["bold", "fstyle_bold"], ["bold_italic", "fstyle_bold_italic"]].map(([v, lk]) => `<button class="fmt-opt-row ${d.fontStyle === v ? "active" : ""}" data-fmt-fstyle="${v}">${esc(t(lk))}</button>`).join("")}</div>
            </div>
            <div>
              <div style="font-size:11px;font-weight:600;margin-bottom:3px">${esc(t("opt_font_size"))}</div>
              <div class="fmt-font-list">${[8, 9, 10, 11, 12, 14, 16, 18, 20, 22, 24, 28, 36].map((z) => `<button class="fmt-opt-row ${d.fontSize === z ? "active" : ""}" data-fmt-fsize="${z}">${z}</button>`).join("")}</div>
            </div>
          </div>
          <div style="display:grid;grid-template-columns:1fr 1fr;gap:14px;margin-top:10px">
            <div style="display:flex;flex-direction:column;gap:8px">
              <label style="font-size:11px;font-weight:600">${esc(t("mod_under"))}<select class="field-input" id="fmt-under-style" style="margin-top:3px">${[["none", "ul_none"], ["single", "ul_single"], ["double", "ul_double"], ["single_accounting", "ul_single_acc"], ["double_accounting", "ul_double_acc"]].map(([v, lk]) => `<option value="${v}" ${d.underlineStyle === v ? "selected" : ""}>${esc(t(lk))}</option>`).join("")}</select></label>
              <div style="font-size:11px;font-weight:600">${esc(t("fmt_effects"))}</div>
              <label class="ps-radio-lbl"><input type="checkbox" id="fmt-strike" ${d.strikethrough ? "checked" : ""}> ${esc(t("mod_strike"))}</label>
              <label class="ps-radio-lbl"><input type="checkbox" id="fmt-super" ${d.superscript ? "checked" : ""}> ${esc(t("fmt_superscript"))}</label>
              <label class="ps-radio-lbl"><input type="checkbox" id="fmt-sub" ${d.subscript ? "checked" : ""}> ${esc(t("fmt_subscript"))}</label>
              <div class="fmt-sample-box" style="margin-top:4px;margin-bottom:0"><span style="${fontSampleStyle}">${esc(s.activeDisplay || "AaBbCcYyZz")}</span></div>
            </div>
            <div>
              <div style="font-size:11px;font-weight:600;margin-bottom:4px">${esc(t("fg_tip"))}</div>
              ${renderColorPaletteHtml({ kind: "fg", inline: true, selectedColor: d.fgColor })}
            </div>
          </div>` : state.fmtTab === "Border" ? `
          <div class="fmt-border-layout">
            <div>
              <div style="font-size:11px;font-weight:600;margin-bottom:4px">${esc(t("border_line_style"))}</div>
              <div style="max-height:175px;overflow:auto;border:1px solid var(--ribbon-border);border-radius:6px;padding:3px;background:var(--grid-bg)">${renderLineStyleListHtml(false)}</div>
              <div style="font-size:11px;font-weight:600;margin:8px 0 4px 0">${esc(t("border_line_color"))}</div>
              ${renderColorPaletteHtml({ kind: "border", inline: true, selectedColor: state.borderLineColor })}
            </div>
            <div>
              <div style="font-size:11px;font-weight:600;margin-bottom:4px">${esc(t("fmt_presets"))}</div>
              <div class="fmt-border-presets">
                <button class="fmt-border-preset-btn" data-fmt-bpreset="none">${esc(t("border_none"))}</button>
                <button class="fmt-border-preset-btn" data-fmt-bpreset="outline">${esc(t("fmt_outline"))}</button>
                <button class="fmt-border-preset-btn" data-fmt-bpreset="inside">${esc(t("fmt_inside"))}</button>
              </div>
              <div style="font-size:11px;font-weight:600;margin-bottom:4px">${esc(t("fmt_border_preview"))}</div>
              <div class="fmt-border-stage">
                ${buildBorderPreviewSvg(d.borderEdges)}
                <button class="fmt-edge-btn ${edgeActive("t") ? "active" : ""}" style="left:6px;top:24px" data-fmt-edge="t" title="${esc(t("border_top"))}">▔</button>
                <button class="fmt-edge-btn ${edgeActive("mh") ? "active" : ""}" style="left:6px;top:76px" data-fmt-edge="mh" title="${esc(t("border_inside_h"))}">―</button>
                <button class="fmt-edge-btn ${edgeActive("b") ? "active" : ""}" style="left:6px;top:128px" data-fmt-edge="b" title="${esc(t("border_bottom"))}">▁</button>
                <button class="fmt-edge-btn ${edgeActive("l") ? "active" : ""}" style="left:36px;top:148px" data-fmt-edge="l" title="${esc(t("border_left"))}">▏</button>
                <button class="fmt-edge-btn ${edgeActive("mv") ? "active" : ""}" style="left:92px;top:148px" data-fmt-edge="mv" title="${esc(t("border_inside_v"))}">│</button>
                <button class="fmt-edge-btn ${edgeActive("r") ? "active" : ""}" style="left:148px;top:148px" data-fmt-edge="r" title="${esc(t("border_right"))}">▕</button>
                <button class="fmt-edge-btn ${edgeActive("dd") ? "active" : ""}" style="right:6px;top:128px" data-fmt-edge="dd" title="${esc(t("border_diag_down"))}">╲</button>
                <button class="fmt-edge-btn ${edgeActive("du") ? "active" : ""}" style="right:6px;top:24px" data-fmt-edge="du" title="${esc(t("border_diag_up"))}">╱</button>
              </div>
              <div style="font-size:10px;color:var(--text-muted);text-align:center;margin-top:6px">${esc(t("fmt_border_hint"))}</div>
            </div>
          </div>` : state.fmtTab === "Fill" ? `
          <div style="display:grid;grid-template-columns:1fr 1fr;gap:14px">
            <div>
              <div style="font-size:11px;font-weight:600;margin-bottom:4px">${esc(t("fmt_bg_color"))}</div>
              ${renderColorPaletteHtml({ kind: "bg", inline: true, selectedColor: d.bgColor })}
            </div>
            <div style="display:flex;flex-direction:column;gap:8px">
              <label style="font-size:11px;font-weight:600">${esc(t("fmt_pattern_style"))}<select class="field-input" id="fmt-pattern-type" style="margin-top:3px">${PATTERN_STYLES.map(([v, lk]) => `<option value="${v}" ${d.patternType === v ? "selected" : ""}>${esc(t(lk))}</option>`).join("")}</select></label>
              <label style="font-size:11px;font-weight:600">${esc(t("fmt_pattern_color"))}<div style="display:flex;align-items:center;gap:8px;margin-top:3px"><input type="color" id="fmt-pattern-color" value="${esc(/^#[0-9a-fA-F]{6}$/.test(d.patternColor) ? d.patternColor : "#94A3B8")}" style="width:42px;height:26px;border:1px solid var(--input-border);border-radius:4px;padding:1px;background:var(--grid-bg)"><span id="fmt-pattern-color-val" style="font-family:var(--font-mono);font-size:11px">${esc(d.patternColor || "#94A3B8")}</span></div></label>
              <div style="font-size:11px;font-weight:600">${esc(t("mod_sample_prev"))}</div>
              <div class="fmt-fill-preview" style="background:${esc(fillPreviewBg)}"><svg class="fmt-pattern-swatch" id="fmt-pattern-svg">${buildPatternDefSvg("fmtPatPreview", d.patternType, d.patternColor, d.bgColor)}</svg></div>
            </div>
          </div>` : `
          <div style="display:flex;flex-direction:column;gap:10px;padding:6px 0">
            <label class="ps-radio-lbl"><input type="checkbox" id="fmt-locked" ${d.locked ? "checked" : ""}> <span><b>${esc(t("fmt_locked"))}</b></span></label>
            <label class="ps-radio-lbl"><input type="checkbox" id="fmt-hidden-fn" ${d.hiddenFormula ? "checked" : ""}> <span><b>${esc(t("fmt_hidden_fn"))}</b></span></label>
            <div style="font-size:11px;color:var(--text-muted);background:var(--header-bg);padding:8px 10px;border-radius:6px;border:1px solid var(--ribbon-border)">${esc(t("fmt_prot_note"))}</div>
            <div class="ctx-sep"></div>
            <label class="ps-radio-lbl"><input type="checkbox" ${s.protected ? "checked" : ""} data-toggle-cmd="review.protect_toggle"> ${esc(t("mod_protect_lbl", { s: s.activeSheet }))}</label>
          </div>`}
      </div>
      <div class="modal-foot"><button class="btn-secondary" data-close-modal="1">${esc(t("opt_cancel"))}</button><button class="btn-primary" id="btn-apply-fmt">${esc(t("opt_ok"))}</button></div>
    </div></div>`;
  }

  if (state.modal === "fn") {
    const cats = ["All", "Recommended", "Financial", "Logical", "Lookup", "Math", "Stats", "Text", "Date", "Engineering"];
    const sel = fnSelectedEntry();
    return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card wide">
      <div class="modal-head"><span>${ic("fx")} ${esc(t("mod_fn_title"))} <span class="badge-pill gray" style="margin-left:6px">${esc(t("mod_fn_count", { n: s.fnCount }))}</span></span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
      <div class="modal-body">
        <input class="field-input" id="fn-search-inp" placeholder="${esc(t("mod_fn_search"))}" value="${esc(state.fnQuery)}">
        <div class="chip-row">${cats.map((c) => `<button class="chip ${state.fnCat === c ? "active" : ""}" data-fn-cat="${c}">${c}</button>`).join("")}</div>
        <div class="fn-list" id="fn-list">${renderFnListHtml()}</div>
        <div class="fn-doc-box" id="fn-doc" style="${sel ? "" : "display:none"}">${renderFnDocHtml(sel)}</div>
      </div>
      <div class="modal-foot"><button class="btn-secondary" data-close-modal="1">${esc(t("opt_cancel"))}</button><button class="btn-primary" id="btn-insert-fn" ${sel ? "" : "disabled"}>${esc(t("mod_insert_btn"))}</button></div>
    </div></div>`;
  }

  if (state.modal === "palette") {
    const q = state.paletteQuery.toLowerCase();
    const list = state.commands.filter((c) => !q || c.label.toLowerCase().includes(q) || c.id.toLowerCase().includes(q)).slice(0, 30);
    return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card">
      <div class="modal-head"><span>${ic("search")} ${esc(t("mod_pal_title"))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
      <div class="modal-body">
        <input class="field-input" id="pal-inp" placeholder="${esc(t("mod_pal_ph"))}" value="${esc(state.paletteQuery)}" autofocus>
        <div class="fn-list" id="pal-list" style="margin-top:10px;max-height:300px">
          ${list.map((c) => `<button class="fn-item" data-pal-cmd="${esc(c.id)}"><span><b>${esc(c.label)}</b> <span style="color:var(--text-muted);font-size:10.5px">${esc(c.tab)}</span></span><span style="color:var(--text-muted);font-size:10.5px">${esc(c.shortcut)}</span></button>`).join("")}
        </div>
      </div>
    </div></div>`;
  }

  if (state.modal === "find") {
    const matchCount = state.findMatches.length;
    const curIdx = matchCount > 0 ? Math.max(0, Math.min(matchCount - 1, state.findIndex)) : -1;
    const posLabel = matchCount > 0 ? `${curIdx + 1} / ${matchCount}` : "";
    return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:460px">
      <div class="modal-head"><span>${ic("search")} ${esc(t("mod_find_title"))} ${posLabel ? `<span class="badge-pill gray" style="margin-left:6px">${esc(posLabel)}</span>` : ""}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
      <div class="modal-body" style="display:flex;flex-direction:column;gap:8px">
        <input class="field-input" id="find-inp" placeholder="${esc(t("mod_find_ph"))}" value="${esc(state.findQuery)}">
        <input class="field-input" id="repl-inp" placeholder="${esc(t("mod_repl_ph"))}" value="${esc(state.findReplace || "")}">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;font-size:11.5px">
          <label class="ps-radio-lbl"><input type="checkbox" id="find-case" ${state.findCaseSensitive ? "checked" : ""}> ${esc(t("mod_match_case"))}</label>
          <label style="display:inline-flex;align-items:center;gap:6px">${esc(t("mod_search_in"))}
            <select class="rib-select" id="find-in">
              <option value="both" ${state.findSearchIn === "both" ? "selected" : ""}>${esc(t("mod_in_both"))}</option>
              <option value="formulas" ${state.findSearchIn === "formulas" ? "selected" : ""}>${esc(t("mod_in_formulas"))}</option>
              <option value="values" ${state.findSearchIn === "values" ? "selected" : ""}>${esc(t("mod_in_values"))}</option>
            </select>
          </label>
        </div>
        <div style="display:flex;gap:6px;flex-wrap:wrap">
          <button class="btn-secondary" id="btn-find-prev" ${matchCount ? "" : "disabled"}>${esc(t("mod_find_prev"))}</button>
          <button class="btn-secondary" id="btn-find-next">${esc(t("mod_find_next"))}</button>
          <button class="btn-secondary" id="btn-find-go">${esc(t("mod_find_all"))}</button>
          <button class="btn-secondary" id="btn-repl-one">${esc(t("mod_replace"))}</button>
          <button class="btn-primary" id="btn-repl-all">${esc(t("mod_replace_all"))}</button>
        </div>
        <div class="fn-list" style="max-height:180px">
          ${state.findMatches.map((m, i) => `<button class="fn-item ${i === curIdx ? "active" : ""}" data-jump-cell="${esc(m.sheet)}!${esc(m.addr)}" data-find-idx="${i}"><b>${esc(m.sheet)}!${esc(m.addr)}</b><span style="color:var(--text-muted)">${esc(state.findSearchIn === "formulas" ? m.raw : m.display)}</span></button>`).join("") || `<div style="padding:10px;color:var(--text-muted)">${esc(t("mod_find_empty"))}</div>`}
        </div>
      </div>
    </div></div>`;
  }

  if (state.modal === "comment") {
    return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:420px">
      <div class="modal-head"><span>${ic("comment")} ${esc(t("mod_comment_title", { a: s.activeAddr }))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
      <div class="modal-body"><textarea class="field-input" id="comment-txt" style="height:90px;padding:8px;resize:vertical" placeholder="${esc(t("mod_comment_ph"))}">${esc(ac.comment || "")}</textarea></div>
      <div class="modal-foot">
        ${ac.comment ? `<button class="btn-danger-outline" data-cmd="review.comment_delete" data-close-modal="1">${esc(t("delete"))}</button>` : ""}
        <button class="btn-secondary" data-close-modal="1">${esc(t("opt_cancel"))}</button>
        <button class="btn-primary" id="btn-save-comment">${esc(t("mod_save"))}</button>
      </div>
    </div></div>`;
  }

  if (state.modal === "link") {
    return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:420px">
      <div class="modal-head"><span>${ic("link")} ${esc(t("mod_link_title"))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
      <div class="modal-body" style="display:flex;flex-direction:column;gap:8px">
        <label>${esc(t("mod_link_text"))}<input class="field-input" id="link-text" value="${esc(ac.raw || "")}" placeholder="ClearGrid Docs"></label>
        <label>${esc(t("mod_link_url"))}<input class="field-input" id="link-url" value="${esc(ac.hyperlink || "https://")}" placeholder="https://example.com"></label>
      </div>
      <div class="modal-foot"><button class="btn-secondary" data-close-modal="1">${esc(t("opt_cancel"))}</button><button class="btn-primary" id="btn-save-link">${esc(t("mod_insert_btn"))}</button></div>
    </div></div>`;
  }

  if (state.modal === "symbol") {
    return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:420px">
      <div class="modal-head"><span>${ic("symbol")} ${esc(t("mod_sym_title"))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
      <div class="modal-body"><div class="sym-grid">${SYMBOLS.map((sym) => `<button class="sym-btn" data-cmd="insert.symbol" data-arg-symbol="${esc(sym)}" data-close-modal="1">${esc(sym)}</button>`).join("")}</div></div>
    </div></div>`;
  }

  if (state.modal === "condfmt") {
    return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:440px">
      <div class="modal-head"><span>${ic("condFmt")} ${esc(t("mod_cf_title", { r: s.selRange }))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
      <div class="modal-body" style="display:flex;flex-direction:column;gap:6px">
        <button class="list-row-btn" data-cmd="home.cond_fmt_add" data-arg-preset="data_bar_blue" data-close-modal="1"><span>${esc(t("cf_blue"))}</span><span class="badge-pill blue">${esc(t("cf_range"))}</span></button>
        <button class="list-row-btn" data-cmd="home.cond_fmt_add" data-arg-preset="data_bar_green" data-close-modal="1"><span>${esc(t("cf_green"))}</span><span class="badge-pill green">${esc(t("cf_range"))}</span></button>
        <button class="list-row-btn" data-cmd="home.cond_fmt_add" data-arg-preset="icon_set_arrows" data-close-modal="1"><span>${esc(t("cf_arrows"))}</span><span class="badge-pill amber">${esc(t("cf_3tier"))}</span></button>
        <button class="list-row-btn" data-cmd="home.cond_fmt_add" data-arg-preset="negative_red" data-close-modal="1"><span>${esc(t("cf_neg"))}</span><span class="badge-pill red">&lt; 0</span></button>
        <button class="list-row-btn" data-cmd="home.cond_fmt_add" data-arg-preset="greater_than" data-close-modal="1"><span>${esc(t("cf_gt"))}</span></button>
        <div class="ctx-sep"></div>
        <button class="btn-danger-outline" data-cmd="home.cond_fmt_clear" data-close-modal="1">${esc(t("cf_clear"))}</button>
      </div>
    </div></div>`;
  }

  if (state.modal === "names") {
    return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card">
      <div class="modal-head"><span>${esc(t("mod_names_title"))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
      <div class="modal-body" style="display:flex;flex-direction:column;gap:8px">
        <div style="display:grid;grid-template-columns:1fr 1.4fr auto;gap:6px">
          <input class="field-input" id="nr-name" placeholder="${esc(t("mod_names_ph"))}">
          <input class="field-input" id="nr-ref" value="${esc(s.activeSheet)}!${esc(s.selRange)}">
          <button class="btn-primary" id="btn-add-name">${esc(t("mod_add"))}</button>
        </div>
        <div class="fn-list">${s.namedRanges.map((n) => `<div class="fn-item"><b>${esc(n.name)}</b><span style="font-family:var(--font-mono);color:var(--text-muted)">${esc(n.refersTo)}</span><button class="qat-btn" data-cmd="formulas.delete_name" data-arg-name="${esc(n.name)}">${ic("trash")}</button></div>`).join("")}</div>
      </div>
    </div></div>`;
  }

  if (state.modal === "goalseek") {
    const defTarget = s.activeAddr || "A1";
    const defChange = (s.tracePrecedents && s.tracePrecedents[0]) || defTarget;
    return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:400px">
      <div class="modal-head"><span>${ic("goalSeek")} ${esc(t("mod_gs_title"))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
      <div class="modal-body" style="display:flex;flex-direction:column;gap:8px">
        <label>${esc(t("mod_gs_set"))}<input class="field-input" id="gs-target" value="${esc(defTarget)}"></label>
        <label>${esc(t("mod_gs_to"))}<input class="field-input" type="number" id="gs-value" value="${esc(parseFloat(String(s.activeDisplay || "0").replace(/[^0-9.-]/g, "")) || 0)}"></label>
        <label>${esc(t("mod_gs_by"))}<input class="field-input" id="gs-change" value="${esc(defChange)}"></label>
      </div>
      <div class="modal-foot"><button class="btn-secondary" data-close-modal="1">${esc(t("opt_cancel"))}</button><button class="btn-primary" id="btn-run-gs">${esc(t("mod_gs_solve"))}</button></div>
    </div></div>`;
  }

  if (state.modal === "paste_special") {
    const ps = state.psDraft || { mode: "all", operation: "none", skipBlanks: false, transpose: false };
    return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:430px">
      <div class="modal-head"><span>${ic("paste")} ${esc(t("mod_ps_title"))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
      <div class="modal-body" style="display:flex;flex-direction:column;gap:10px">
        <div class="ps-classic-grid">
          <fieldset class="ps-fieldset"><legend>${esc(t("ps_grp_paste"))}</legend>
            ${[["all", "ps_all"], ["formulas", "ps_form"], ["values", "ps_val"], ["format", "ps_fmt"], ["formulas_numfmt", "ps_form_num"], ["values_numfmt", "ps_val_num"], ["no_borders", "ps_no_borders"], ["keep_col_widths", "ps_col_widths"], ["link", "ps_link"]].map(([v, lk]) => `<label class="ps-radio-lbl"><input type="radio" name="ps-mode" value="${v}" ${ps.mode === v ? "checked" : ""}> ${esc(t(lk))}</label>`).join("")}
          </fieldset>
          <fieldset class="ps-fieldset"><legend>${esc(t("ps_grp_op"))}</legend>
            ${[["none", "ps_op_none"], ["add", "ps_op_add"], ["sub", "ps_op_sub"], ["mul", "ps_op_mul"], ["div", "ps_op_div"]].map(([v, lk]) => `<label class="ps-radio-lbl"><input type="radio" name="ps-op" value="${v}" ${ps.operation === v ? "checked" : ""}> ${esc(t(lk))}</label>`).join("")}
          </fieldset>
        </div>
        <div style="display:flex;gap:18px;padding:0 4px">
          <label class="ps-radio-lbl"><input type="checkbox" id="ps-skip-blanks" ${ps.skipBlanks ? "checked" : ""}> ${esc(t("ps_skip_blanks"))}</label>
          <label class="ps-radio-lbl"><input type="checkbox" id="ps-transpose" ${ps.transpose ? "checked" : ""}> ${esc(t("ps_trans"))}</label>
        </div>
      </div>
      <div class="modal-foot">
        <button class="btn-secondary" data-close-modal="1">${esc(t("opt_cancel"))}</button>
        <button class="btn-primary" id="btn-apply-ps">${esc(t("opt_ok"))}</button>
      </div>
    </div></div>`;
  }

  if (state.modal === "dv_config") {
    const existing = findDvRule(s, s.activeRow, s.activeCol);
    const kind = existing ? existing.kind : "list";
    const op = existing ? existing.operator : "between";
    return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:440px">
      <div class="modal-head"><span>${ic("validation")} ${esc(t("dv_title"))} <span class="badge-pill gray" style="margin-left:6px">${esc(s.selRange)}</span></span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
      <div class="modal-body" style="display:flex;flex-direction:column;gap:8px">
        <label style="font-size:11px;font-weight:600">${esc(t("dv_allow"))}<select class="field-input" id="dv-kind" style="margin-top:3px">
          ${[["list", "dv_k_list"], ["whole", "dv_k_whole"], ["decimal", "dv_k_decimal"], ["date", "dv_k_date"], ["text_length", "dv_k_len"]].map(([v, lk]) => `<option value="${v}" ${kind === v ? "selected" : ""}>${esc(t(lk))}</option>`).join("")}
        </select></label>
        <label style="font-size:11px;font-weight:600;${kind === "list" ? "display:none" : ""}" id="dv-op-wrap">${esc(t("dv_data_op"))}<select class="field-input" id="dv-op" style="margin-top:3px">
          ${[["between", "dv_op_between"], ["not_between", "dv_op_not_between"], ["equal", "flt_op_eq"], ["not_equal", "flt_op_neq"], ["greater_than", "flt_op_gt"], ["greater_or_equal", "flt_op_gte"], ["less_than", "flt_op_lt"], ["less_or_equal", "flt_op_lte"]].map(([v, lk]) => `<option value="${v}" ${op === v ? "selected" : ""}>${esc(t(lk))}</option>`).join("")}
        </select></label>
        <label style="font-size:11px;font-weight:600">${esc(t("dv_source_min"))}<input class="field-input" id="dv-f1" value="${esc(existing ? existing.formula1 : "Approved,Pending,Review")}" style="margin-top:3px"></label>
        <label style="font-size:11px;font-weight:600;${kind === "list" ? "display:none" : ""}" id="dv-f2-wrap">${esc(t("dv_max"))}<input class="field-input" id="dv-f2" value="${esc(existing ? existing.formula2 : "")}" style="margin-top:3px"></label>
        <label class="ps-radio-lbl"><input type="checkbox" id="dv-dropdown" ${!existing || existing.showDropdown !== false ? "checked" : ""}> ${esc(t("dv_in_cell_dd"))}</label>
        <label style="font-size:11px;font-weight:600">${esc(t("dv_err_msg"))}<input class="field-input" id="dv-err-msg" value="${esc(existing ? existing.errorMessage : "")}" placeholder="${esc(t("dv_err_ph"))}" style="margin-top:3px"></label>
      </div>
      <div class="modal-foot">
        <button class="btn-danger-outline" data-cmd="data.validation_clear" data-close-modal="1">${esc(t("clear"))}</button>
        <button class="btn-secondary" data-close-modal="1">${esc(t("opt_cancel"))}</button>
        <button class="btn-primary" id="btn-save-dv">${esc(t("opt_ok"))}</button>
      </div>
    </div></div>`;
  }

  if (state.modal === "dv_error" && state.dvError) {
    const ev = state.dvError;
    return `<div class="modal-backdrop"><div class="modal-card dv-err-card">
      <div class="modal-head"><span>${esc((ev.rule && ev.rule.errorTitle) || t("dv_err_title"))}</span><button class="qat-btn" id="btn-dv-cancel-x">${ic("x")}</button></div>
      <div class="modal-body">
        <div class="dv-err-row">
          <div class="dv-err-icon">×</div>
          <div style="font-size:12px;line-height:1.45">
            <div><b>${esc(ev.addr)}</b>: ${esc(ev.message)}</div>
            ${state.dvHelpOpen ? `<div style="margin-top:8px;padding:7px 9px;border-radius:5px;background:var(--header-bg);border:1px solid var(--ribbon-border);font-size:11px;color:var(--text-muted)">${esc(t("dv_help_text"))} <code>${esc(ev.rule.kind)}</code> (${esc(ev.rule.formula1)}${ev.rule.formula2 ? ` .. ${esc(ev.rule.formula2)}` : ""})</div>` : ""}
          </div>
        </div>
      </div>
      <div class="modal-foot">
        <button class="btn-primary" id="btn-dv-retry">${esc(t("dv_retry"))}</button>
        <button class="btn-secondary" id="btn-dv-cancel">${esc(t("opt_cancel"))}</button>
        <button class="btn-secondary" id="btn-dv-help">${esc(t("dv_help"))}</button>
      </div>
    </div></div>`;
  }

  if (state.modal === "textcols") {
    const delims = [["tab", t("tc_delim_tab")], ["comma", t("tc_delim_comma")], ["semicolon", t("tc_delim_semicolon")], ["space", t("tc_delim_space")]];
    return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:380px">
      <div class="modal-head"><span>${ic("table")} ${esc(t("mod_textcols_title"))} <span class="badge-pill gray" style="margin-left:6px">${esc(s.selRange)}</span></span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
      <div class="modal-body">
        <label style="font-size:11px;font-weight:600">${esc(t("mod_textcols_delim"))}<select class="field-input" id="textcols-delim" style="margin-top:4px">${delims.map(([v, l]) => `<option value="${v}" ${v === "comma" ? "selected" : ""}>${esc(l)}</option>`).join("")}</select></label>
      </div>
      <div class="modal-foot"><button class="btn-secondary" data-close-modal="1">${esc(t("opt_cancel"))}</button><button class="btn-primary" id="btn-apply-textcols">${esc(t("opt_ok"))}</button></div>
    </div></div>`;
  }

  if (state.modal === "help") {
    return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:460px">
      <div class="modal-head"><span>${esc(t("mod_help_title"))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
      <div class="modal-body" style="display:flex;flex-direction:column;gap:6px;font-size:12px">
        <div><b>${esc(t("mod_help_engine"))}</b> ${esc(t("mod_help_engine_v", { n: s.fnCount }))}</div>
        <div><b>${esc(t("mod_help_clean"))}</b> ${esc(t("mod_help_clean_v"))}</div>
        <div class="ctx-sep"></div>
        <div style="display:grid;grid-template-columns:1fr 1fr;gap:4px">
          <span><code>F2</code> ${esc(t("hk_edit"))}</span><span><code>Ctrl+K</code> ${esc(t("hk_pal"))}</span>
          <span><code>Ctrl+Z / Y</code> ${esc(t("hk_undo"))}</span><span><code>Ctrl+C / X / V</code> ${esc(t("hk_clip"))}</span>
          <span><code>Ctrl+B / I / U</code> ${esc(t("hk_style"))}</span><span><code>Ctrl+1</code> ${esc(t("hk_fmt"))}</span>
          <span><code>Ctrl+F</code> ${esc(t("hk_find"))}</span><span><code>F9</code> ${esc(t("hk_recalc"))}</span>
          <span><code>Ctrl+S / O</code> ${esc(t("hk_save"))}</span><span><code>Alt+=</code> ${esc(t("hk_sum"))}</span>
        </div>
      </div>
      <div class="modal-foot"><button class="btn-primary" data-close-modal="1">${esc(t("mod_close"))}</button></div>
    </div></div>`;
  }
  return "";
}
