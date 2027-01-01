// ClearGrid Studio — Main UI Controller entrypoint (100% offline, Tauri v2 IPC, zero stubs)
import { TABS, TAB_KEYS } from "./modules/constants.js";
import { state, invoke, ui, esc, ic, t, applyThemeAndLocale, localizedStatus, renderBackstage, renderPivotPane, renderBottomDrawer } from "./modules/state.js";
import { highlightFormulaHtml } from "./modules/formula.js";
import { renderRibbon } from "./modules/ribbon.js";
import { renderGrid, drawTraceArrows } from "./modules/grid.js";
import { scheduleCanvasDraw } from "./modules/canvas_grid.js";
import { renderModal } from "./modules/modals.js";
import { renderContextMenu, renderCtxPasteSubmenu, renderColorPopover, renderBorderPopover, renderNumFmtPopover, renderFreezePopover, renderMergePopover, renderPasteGalleryPopover } from "./modules/popovers.js";
import { renderDvDropdown } from "./modules/data_validation.js";
import { renderFilterPopover } from "./modules/autofilter.js";
import { bindEvents, bindGlobalListeners } from "./modules/events.js";

function render() {
  if (!state.snap) return;
  const s = state.snap;
  const isDark = document.documentElement.classList.contains("dark");
  const hiddenTabs = new Set(s.settings.hiddenRibbonTabs || []);
  const hiddenQat = new Set(s.settings.hiddenQatItems || []);
  const tabButtons = [
    `<button class="tab-btn" id="btn-file-bs">${esc(t("tab_file"))}</button>`,
    ...TABS.filter((tb) => !hiddenTabs.has(tb)).map((tb) => `<button class="tab-btn ${state.tab === tb ? "active" : ""}" data-tab="${tb}">${esc(t(TAB_KEYS[tb] || tb))}</button>`),
    s.pivot.open ? `<button class="tab-btn contextual" data-tab="Data">${esc(t("tab_pivot_analyze"))}</button>` : "",
  ].join("");

  const html = `
    <header class="title-bar">
      <div class="title-left">
        <div class="brand-badge">${ic("logo")}</div>
        ${hiddenQat.has("autosave") ? "" : `<label class="autosave-wrap">${esc(t("autosave"))} <button class="pill-switch ${s.settings.autosave ? "on" : ""}" data-cmd="file.toggle_autosave" aria-label="${esc(t("autosave"))}"></button></label>`}
        ${hiddenQat.has("save") ? "" : `<button class="qat-btn" title="${esc(t("save_tip"))}" data-cmd="file.save">${ic("save")}</button>`}
        ${hiddenQat.has("undo") ? "" : `<button class="qat-btn" title="${esc(t("undo_tip"))}" data-cmd="home.undo" ${s.canUndo ? "" : "disabled"}>${ic("undo")}</button>`}
        ${hiddenQat.has("redo") ? "" : `<button class="qat-btn" title="${esc(t("redo_tip"))}" data-cmd="home.redo" ${s.canRedo ? "" : "disabled"}>${ic("redo")}</button>`}
      </div>
      <div class="title-center">${esc(s.fileName)}${s.dirty ? " *" : ""}</div>
      <div class="title-right">
        ${hiddenQat.has("search") ? "" : `<button class="cmd-search-trigger" data-open-modal="palette">${ic("search")}<span>${esc(t("search_cmd_placeholder"))}</span></button>`}
        ${s.settings.riskBadgeEnabled ? `<button class="risk-pill ${s.riskCount ? "" : "clean"}" data-open-xray="trace" title="${esc(t("open_risk_tip"))}">${ic("risk")}<span>${esc(t("risk_prefix"))} ${s.riskCount}</span></button>` : ""}
        ${hiddenQat.has("theme") ? "" : `<button class="qat-btn" title="${esc(t("toggle_theme"))}" data-cmd="view.theme">${ic(isDark ? "sun" : "moon")}</button>`}
      </div>
    </header>
    <nav class="tab-strip">${tabButtons}</nav>
    <div class="ribbon-wrap"><div class="ribbon-card">${renderRibbon()}</div></div>
    ${s.settings.showFormulaBar ? `
      <div class="formula-bar">
        <input class="name-box" id="name-box" value="${esc(s.activeAddr)}" title="${esc(t("name_box_tip"))}">
        <div class="fx-actions">
          <button class="fx-btn cancel" title="${esc(t("cancel_edit_tip"))}" id="fx-cancel">${ic("x")}</button>
          <button class="fx-btn ok" title="${esc(t("commit_edit_tip"))}" id="fx-ok">${ic("check")}</button>
          <button class="fx-btn fx" title="${esc(t("insert_fn_tip"))}" data-open-modal="fn">fx</button>
        </div>
        <div class="formula-hl-wrap ${state.formulaFocused && String(s.activeFormula || "").startsWith("=") ? "hl-active" : ""}" id="formula-hl-wrap">
          <div class="formula-hl-mirror" id="formula-hl-mirror">${highlightFormulaHtml(s.activeFormula || "")}</div>
          <input class="formula-input" id="formula-input" autocomplete="off" autocorrect="off" autocapitalize="off" spellcheck="false" value="${esc(s.activeFormula)}" placeholder="${esc(t("formula_placeholder"))}">
        </div>
        ${state.drawer === "xray" ? `<span class="eval-badge">${s.activeEvalMs.toFixed(2)} ms</span>` : ""}
        ${s.prBranch && s.prBranch.conflicts > 0 && state.drawer === "pr" ? `<span class="pr-conflict-tag">${esc(t("pr_conflict_tag"))}</span>` : ""}
      </div>` : ""}
    <div class="workspace">${renderGrid()}${renderPivotPane(state)}</div>
    ${renderBottomDrawer(state)}
    <div class="sheet-bar">
      <div class="sheet-nav">
        <button class="qat-btn" style="width:18px;height:18px" id="btn-sheet-prev">${ic("chevL")}</button>
        <button class="qat-btn" style="width:18px;height:18px" id="btn-sheet-next">${ic("chevR")}</button>
        <button class="qat-btn" style="width:18px;height:18px" id="btn-sheet-list" title="${esc(t("all_sheets_tip"))}">${ic("menu")}</button>
      </div>
      <div class="sheet-tabs">
        ${s.sheets.map((sh) => `<button class="sheet-tab ${sh.name === s.activeSheet ? "active" : ""}" data-sheet="${esc(sh.name)}" title="${esc(t("rename_sheet_tip"))}">${esc(sh.name)}</button>`).join("")}
        <button class="qat-btn" style="width:20px;height:20px" title="${esc(t("add_sheet_tip"))}" data-cmd="insert.sheet">${ic("plus")}</button>
      </div>
      <div class="sheet-spacer">
        <div class="h-scroll-track" id="h-scroll-sync"><div class="h-scroll-thumb" id="h-scroll-thumb"></div></div>
      </div>
    </div>
    <footer class="status-bar">
      <div class="status-left"><span>${esc(localizedStatus(s.statusMessage))}</span>${s.protected ? `<span class="badge-pill amber">${esc(t("protected_badge"))}</span>` : ""}${state.borderDrawMode ? `<span class="draw-mode-badge ${state.borderDrawMode === "eraser" ? "eraser" : ""}">${esc(t(state.borderDrawMode === "pencil" ? "border_mode_pencil" : state.borderDrawMode === "grid" ? "border_mode_grid" : "border_mode_eraser"))} · Esc</span>` : ""}</div>
      <div class="status-right">
        ${s.stats.numCount > 0 ? `<span>${esc(t("avg_lbl"))}: <b>${s.stats.average.toFixed(2)}</b></span><span>${esc(t("count_lbl"))}: <b>${s.stats.count}</b></span><span>${esc(t("sum_lbl"))}: <b>${s.stats.sum.toFixed(2)}</b></span>` : ""}
        <button class="view-mode-btn ${s.settings.viewMode === "normal" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="normal" title="${esc(t("view_normal"))}">${ic("normalView")}</button>
        <button class="view-mode-btn ${s.settings.viewMode === "break" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="break" title="${esc(t("view_break"))}">${ic("pageBreak")}</button>
        <button class="view-mode-btn ${s.settings.viewMode === "layout" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="layout" title="${esc(t("view_layout"))}">${ic("pageLayout")}</button>
        <input type="range" class="zoom-slider" id="zoom-slider" min="50" max="200" step="10" value="${s.zoom}">
        <span id="zoom-value" style="min-width:34px;text-align:right">${s.zoom}%</span>
      </div>
    </footer>
    ${state.backstage ? renderBackstage(state) : ""}
    ${renderModal()}
    ${renderContextMenu()}
    ${renderCtxPasteSubmenu()}
    ${renderColorPopover()}
    ${renderBorderPopover()}
    ${renderNumFmtPopover()}
    ${renderFreezePopover()}
    ${renderMergePopover()}
    ${renderPasteGalleryPopover()}
    ${renderDvDropdown()}
    ${renderFilterPopover()}
    ${state.sheetListOpen ? `<div class="color-pop" style="left:48px;bottom:52px">${s.sheets.map((sh) => `<button class="list-row-btn ${sh.name === s.activeSheet ? "active" : ""}" data-sheet="${esc(sh.name)}">${esc(sh.name)}</button>`).join("")}</div>` : ""}`;

  const activeBefore = document.activeElement;
  const focusSnap = activeBefore && (activeBefore.id === "inline-editor" || activeBefore.id === "formula-input")
    ? {
        id: activeBefore.id,
        value: activeBefore.value,
        start: activeBefore.selectionStart,
        end: activeBefore.selectionEnd,
        editing: state.editing,
        formulaCell: state.formulaCell,
        fxOriginal: state.fxOriginal,
      }
    : null;
  const app = document.getElementById("app");
  app.innerHTML = html;
  bindEvents();
  // Re-renders triggered by async IPC (e.g. cell.select after dblclick) must
  // not steal focus or the caret from an open inline editor / formula bar.
  if (focusSnap) {
    const el = document.getElementById(focusSnap.id);
    if (el) {
      if (focusSnap.id === "inline-editor") {
        if (state.editing === focusSnap.editing && state.editing) {
          if (el.value !== state.editing.text) el.value = state.editing.text;
          el.focus();
          const len = el.value.length;
          const s = Math.min(focusSnap.start == null ? len : focusSnap.start, len);
          const e = Math.min(focusSnap.end == null ? len : focusSnap.end, len);
          el.setSelectionRange(s, e);
        }
      } else if (state.formulaFocused) {
        el.value = focusSnap.value;
        state.formulaCell = focusSnap.formulaCell;
        state.fxOriginal = focusSnap.fxOriginal;
        el.focus();
        const len = el.value.length;
        const s = Math.min(focusSnap.start == null ? len : focusSnap.start, len);
        const e = Math.min(focusSnap.end == null ? len : focusSnap.end, len);
        el.setSelectionRange(s, e);
      }
    }
  }
}

ui.render = render;
ui.drawTraceArrows = drawTraceArrows;
ui.scheduleCanvasDraw = scheduleCanvasDraw;
bindGlobalListeners();

async function boot() {
  state.snap = await invoke("get_snapshot");
  applyThemeAndLocale();
  render();
}
boot().catch((err) => {
  document.getElementById("app").innerHTML = `<div style="padding:24px;color:#DC2626;font-family:monospace">Failed to initialize ClearGrid Studio: ${esc(err)}</div>`;
});
