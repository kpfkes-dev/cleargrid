// ClearGrid Studio — Main UI Controller entrypoint (100% offline, Tauri v2 IPC, persistent canvas shell)
import { TABS, TAB_KEYS } from "./modules/constants.js";
import { state, invoke, ui, esc, ic, t, applyThemeAndLocale, localizedStatus, renderBackstage, renderPivotPane, renderBottomDrawer } from "./modules/state.js";
import { fetchI18n } from "./modules/bridge.js";
import { highlightFormulaHtml } from "./modules/formula.js";
import { renderRibbon } from "./modules/ribbon.js";
import { renderGrid, renderGridParts, drawTraceArrows } from "./modules/grid.js";
import { scheduleCanvasDraw, drawCanvasGrid } from "./modules/canvas_grid.js";
import { renderModal } from "./modules/modals.js";
import { renderContextMenu, renderCtxPasteSubmenu, renderColorPopover, renderBorderPopover, renderNumFmtPopover, renderFreezePopover, renderMergePopover, renderPasteGalleryPopover } from "./modules/popovers.js";
import { renderDvDropdown } from "./modules/data_validation.js";
import { renderFilterPopover } from "./modules/autofilter.js";
import { bindEvents, bindGlobalListeners, bindFormulaBarOnce, bindScrollOnce } from "./modules/events.js";

let shellMounted = false;
const prevHtml = {
  header: "",
  tabs: "",
  ribbon: "",
  pivot: "",
  drawer: "",
  sheetbar: "",
  status: "",
  overlays: "",
  rulers: "",
  charts: "",
  strokes: "",
  inlineEditor: "",
};

function patchSlot(id, key, html) {
  if (prevHtml[key] === html) return false;
  const el = document.getElementById(id);
  if (!el) return false;
  el.innerHTML = html;
  prevHtml[key] = html;
  return true;
}

function buildHeaderHtml(s, isDark, hiddenQat) {
  return `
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
    </div>`;
}

function buildTabsHtml(s, hiddenTabs) {
  return [
    `<button class="tab-btn" id="btn-file-bs">${esc(t("tab_file"))}</button>`,
    ...TABS.filter((tb) => !hiddenTabs.has(tb)).map((tb) => `<button class="tab-btn ${state.tab === tb ? "active" : ""}" data-tab="${tb}">${esc(t(TAB_KEYS[tb] || tb))}</button>`),
    s.pivot.open ? `<button class="tab-btn contextual" data-tab="Data">${esc(t("tab_pivot_analyze"))}</button>` : "",
  ].join("");
}

function buildSheetBarHtml(s) {
  return `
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
    </div>`;
}

function buildStatusBarHtml(s) {
  const st = s.stats || { numCount: 0, count: 0, sum: 0, average: 0, min: 0, max: 0, truncated: false };
  const truncMark = st.truncated ? `<span class="badge-pill amber" title="${esc(t("stats_truncated_tip"))}">+</span>` : "";
  const statsHtml = st.numCount > 0
    ? `<span>${esc(t("avg_lbl"))}: <b>${st.average.toFixed(2)}</b></span><span>${esc(t("count_lbl"))}: <b>${st.count}${st.truncated ? "+" : ""}</b></span><span>${esc(t("min_lbl"))}: <b>${st.min.toFixed(2)}</b></span><span>${esc(t("max_lbl"))}: <b>${st.max.toFixed(2)}</b></span><span>${esc(t("sum_lbl"))}: <b>${st.sum.toFixed(2)}</b></span>${truncMark}`
    : (st.count > 1 ? `<span>${esc(t("count_lbl"))}: <b>${st.count}${st.truncated ? "+" : ""}</b></span>${truncMark}` : "");
  return `
    <div class="status-left"><span>${esc(localizedStatus(s.statusMessage))}</span>${s.protected ? `<span class="badge-pill amber">${esc(t("protected_badge"))}</span>` : ""}${state.borderDrawMode ? `<span class="draw-mode-badge ${state.borderDrawMode === "eraser" ? "eraser" : ""}">${esc(t(state.borderDrawMode === "pencil" ? "border_mode_pencil" : state.borderDrawMode === "grid" ? "border_mode_grid" : "border_mode_eraser"))} · Esc</span>` : ""}</div>
    <div class="status-right">
      ${statsHtml}
      <button class="view-mode-btn ${s.settings.viewMode === "normal" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="normal" title="${esc(t("view_normal"))}">${ic("normalView")}</button>
      <button class="view-mode-btn ${s.settings.viewMode === "break" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="break" title="${esc(t("view_break"))}">${ic("pageBreak")}</button>
      <button class="view-mode-btn ${s.settings.viewMode === "layout" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="layout" title="${esc(t("view_layout"))}">${ic("pageLayout")}</button>
      <input type="range" class="zoom-slider" id="zoom-slider" min="50" max="200" step="10" value="${s.zoom}">
      <span id="zoom-value" style="min-width:34px;text-align:right">${s.zoom}%</span>
    </div>`;
}

function buildOverlaysHtml(s) {
  return `${state.backstage ? renderBackstage(state) : ""}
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
}

function syncFormulaBar(s) {
  const bar = document.getElementById("cg-formula-bar");
  if (!bar) return;
  bar.style.display = s.settings.showFormulaBar ? "" : "none";
  if (!s.settings.showFormulaBar) return;

  const nb = document.getElementById("name-box");
  if (nb && document.activeElement !== nb) {
    nb.value = s.activeAddr || "";
    nb.title = t("name_box_tip");
  }
  const fInp = document.getElementById("formula-input");
  const fWrap = document.getElementById("formula-hl-wrap");
  const fMirror = document.getElementById("formula-hl-mirror");
  if (fInp) {
    if (!state.formulaFocused && document.activeElement !== fInp) {
      fInp.value = s.activeFormula || "";
      fInp.placeholder = t("formula_placeholder");
    }
    const isFormula = String(fInp.value || "").startsWith("=");
    if (fWrap) fWrap.classList.toggle("hl-active", state.formulaFocused && isFormula);
    if (fMirror) fMirror.innerHTML = highlightFormulaHtml(fInp.value || "");
  }
  const badges = document.getElementById("cg-fx-badges");
  if (badges) {
    badges.innerHTML =
      `${state.drawer === "xray" ? `<span class="eval-badge">${s.activeEvalMs.toFixed(2)} ms</span>` : ""}` +
      `${s.prBranch && s.prBranch.conflicts > 0 && state.drawer === "pr" ? `<span class="pr-conflict-tag">${esc(t("pr_conflict_tag"))}</span>` : ""}`;
  }
}

function mountShell(app, s) {
  app.innerHTML = `
    <header class="title-bar" id="cg-header"></header>
    <nav class="tab-strip" id="cg-tabs"></nav>
    <div class="ribbon-wrap"><div class="ribbon-card" id="cg-ribbon"></div></div>
    <div class="formula-bar" id="cg-formula-bar">
      <input class="name-box" id="name-box" value="${esc(s.activeAddr)}" title="${esc(t("name_box_tip"))}">
      <div class="fx-actions">
        <button class="fx-btn cancel" title="${esc(t("cancel_edit_tip"))}" id="fx-cancel">${ic("x")}</button>
        <button class="fx-btn ok" title="${esc(t("commit_edit_tip"))}" id="fx-ok">${ic("check")}</button>
        <button class="fx-btn fx" title="${esc(t("insert_fn_tip"))}" data-open-modal="fn">fx</button>
      </div>
      <div class="formula-hl-wrap" id="formula-hl-wrap">
        <div class="formula-hl-mirror" id="formula-hl-mirror"></div>
        <input class="formula-input" id="formula-input" autocomplete="off" autocorrect="off" autocapitalize="off" spellcheck="false" value="${esc(s.activeFormula)}" placeholder="${esc(t("formula_placeholder"))}">
      </div>
      <div id="cg-fx-badges" style="display:contents"></div>
    </div>
    <div class="workspace" id="cg-workspace">${renderGrid()}<div id="cg-pivot-slot" style="display:contents"></div></div>
    <div id="cg-drawer-slot" style="display:contents"></div>
    <div class="sheet-bar" id="cg-sheetbar"></div>
    <footer class="status-bar" id="cg-status"></footer>
    <div id="cg-overlays" style="display:contents"></div>`;
  const parts = renderGridParts();
  prevHtml.rulers = parts.rulerHtml;
  prevHtml.charts = parts.chartsHtml;
  prevHtml.strokes = parts.strokesHtml;
  prevHtml.inlineEditor = state.editing ? `${state.editing.sheet}:${state.editing.row}:${state.editing.col}` : "";
  shellMounted = true;
  bindFormulaBarOnce((id) => document.getElementById(id));
  bindScrollOnce((id) => document.getElementById(id));
}

function renderSelectionFast() {
  if (!state.snap || !shellMounted) return render();
  const s = state.snap;
  syncFormulaBar(s);
  const statusChanged = patchSlot("cg-status", "status", buildStatusBarHtml(s));
  // Ensure closed popups/context menus (incl. Paste Special submenu) are removed from DOM immediately.
  const overlaysChanged = patchSlot("cg-overlays", "overlays", buildOverlaysHtml(s));
  const gs = document.getElementById("grid-scroll");
  if (gs) {
    gs.className = `grid-container ${state.borderDrawMode ? `border-mode-${state.borderDrawMode}` : ""}`;
  }
  if (overlaysChanged) bindEvents();
  else if (statusChanged) bindEvents({ selectionOnly: true });
  drawCanvasGrid();
  drawTraceArrows();
}

function syncOverlaysOnly() {
  if (!state.snap || !shellMounted) return;
  if (patchSlot("cg-overlays", "overlays", buildOverlaysHtml(state.snap))) {
    bindEvents();
  }
}

function render() {
  if (!state.snap) return;
  const s = state.snap;
  const app = document.getElementById("app");
  if (!app) return;

  if (!shellMounted || !document.getElementById("grid-canvas") || !document.getElementById("grid-scroll")) {
    mountShell(app, s);
  }

  const isDark = document.documentElement.classList.contains("dark");
  const hiddenTabs = new Set(s.settings.hiddenRibbonTabs || []);
  const hiddenQat = new Set(s.settings.hiddenQatItems || []);

  const headerChanged = patchSlot("cg-header", "header", buildHeaderHtml(s, isDark, hiddenQat));
  const tabsChanged = patchSlot("cg-tabs", "tabs", buildTabsHtml(s, hiddenTabs));
  const ribbonChanged = patchSlot("cg-ribbon", "ribbon", renderRibbon());
  syncFormulaBar(s);

  const shell = document.getElementById("grid-shell");
  const gs = document.getElementById("grid-scroll");
  const parts = renderGridParts();
  if (shell) shell.classList.toggle("rulers-on", parts.showRuler);
  if (gs) gs.className = `grid-container ${state.borderDrawMode ? `border-mode-${state.borderDrawMode}` : ""}`;
  const sizer = document.getElementById("grid-sizer");
  if (sizer) {
    const sw = `${parts.sizerW}px`, sh = `${parts.sizerH}px`;
    if (sizer.style.width !== sw) sizer.style.width = sw;
    if (sizer.style.height !== sh) sizer.style.height = sh;
  }
  patchSlot("grid-rulers-slot", "rulers", parts.rulerHtml);
  const chartsChanged = patchSlot("chart-layer", "charts", parts.chartsHtml);
  const drawOverlay = document.getElementById("draw-overlay");
  let strokesChanged = false;
  if (drawOverlay) {
    drawOverlay.setAttribute("class", `draw-overlay ${parts.drawActive ? "active" : ""}`);
    if (prevHtml.strokes !== parts.strokesHtml) {
      drawOverlay.innerHTML = parts.strokesHtml;
      prevHtml.strokes = parts.strokesHtml;
      strokesChanged = true;
    }
  }

  // Keep inline editor alive across unrelated re-renders (e.g. cell.select IPC).
  const activeBefore = document.activeElement;
  const keepInline = state.editing && activeBefore && activeBefore.id === "inline-editor";
  const inlineKey = state.editing ? `${state.editing.sheet}:${state.editing.row}:${state.editing.col}` : "";
  if (!keepInline) {
    if (prevHtml.inlineEditor !== inlineKey) {
      const slot = document.getElementById("inline-editor-slot");
      if (slot) slot.innerHTML = parts.inlineEditorHtml;
      prevHtml.inlineEditor = inlineKey;
    }
  }

  const pivotChanged = patchSlot("cg-pivot-slot", "pivot", renderPivotPane(state));
  const drawerChanged = patchSlot("cg-drawer-slot", "drawer", renderBottomDrawer(state));
  const sheetChanged = patchSlot("cg-sheetbar", "sheetbar", buildSheetBarHtml(s));
  const statusChanged = patchSlot("cg-status", "status", buildStatusBarHtml(s));
  const overlaysChanged = patchSlot("cg-overlays", "overlays", buildOverlaysHtml(s));

  if (
    headerChanged || tabsChanged || ribbonChanged || chartsChanged ||
    strokesChanged || pivotChanged || drawerChanged || sheetChanged ||
    statusChanged || overlaysChanged || !keepInline
  ) {
    bindEvents();
  } else {
    drawCanvasGrid();
    drawTraceArrows();
  }
}

ui.render = render;
ui.renderSelection = renderSelectionFast;
ui.syncOverlays = syncOverlaysOnly;
ui.drawTraceArrows = drawTraceArrows;
ui.scheduleCanvasDraw = scheduleCanvasDraw;
bindGlobalListeners();

async function boot() {
  const [snap] = await Promise.all([invoke("get_snapshot"), fetchI18n()]);
  state.snap = snap;
  if (state.i18n) {
    if (state.i18n.locale) state.snap.locale = state.i18n.locale;
    if (state.i18n.locales) state.snap.locales = state.i18n.locales;
  }
  applyThemeAndLocale();
  render();
}
boot().catch((err) => {
  const app = document.getElementById("app");
  if (app) app.innerHTML = `<div style="padding:24px;color:#DC2626;font-family:monospace">Failed to initialize ClearGrid Studio: ${esc(err)}</div>`;
});
