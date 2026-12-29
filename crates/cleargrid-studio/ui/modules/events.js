// ClearGrid Studio — Event wiring for tabs, ribbon, formula bar, grid, sheets, backstage, modals, draw, and global keys
import { state, invoke, ui, t, showToast, closePopups, cellMap, activeCell } from "./state.js";
import { activeFormulaHighlightText, extractFormulaRefRanges, highlightFormulaHtml, updateRefHighlightsOnGrid, currentFnAc, cancelFnAc, updateFnAutocomplete, renderFnAc, applyFnAutocomplete, cycleRefAbsMode } from "./formula.js";
import { optimisticActive, trackPendingCommit, commitInlineEdit, cancelInlineEdit, buildSelectionTsv, writeOsClipboard, runCmd, openXray, loadFunctions } from "./bridge.js";
import { bindFilterEvents } from "./autofilter.js";
import { openFormatCellsModal, bindFormatCellsEvents } from "./format_cells.js";
import { findDvRule, resolveDvItems, bindDataValidationEvents } from "./data_validation.js";
import { computeColWindow, buildGridColgroupHtml, buildGridTheadHtml, buildRulerTicksHtml, buildGridRowsHtml, drawTraceArrows } from "./grid.js";
import { drawCanvasGrid, scheduleCanvasDraw, hitTestCanvas, getGridGeometry } from "./canvas_grid.js";
import { bindChartEvents, bindChartGlobalListeners } from "./charts.js";

const render = () => ui.render();

export function bindEvents() {
  const q = (id) => document.getElementById(id);

  // Tab switches
  const fileBtn = q("btn-file-bs");
  if (fileBtn) fileBtn.onclick = () => { closePopups(); state.backstage = true; state.backstagePage = "home"; render(); };
  document.querySelectorAll("[data-tab]").forEach((el) => {
    el.onclick = () => { closePopups(); state.tab = el.dataset.tab; render(); };
  });

  // Generic commands
  document.querySelectorAll("[data-cmd]").forEach((el) => {
    el.onclick = async (e) => {
      e.stopPropagation();
      const cmd = el.dataset.cmd;
      const payload = {};
      for (const [k, v] of Object.entries(el.dataset)) {
        if (k.startsWith("arg")) {
          const pk = k.slice(3, 4).toLowerCase() + k.slice(4);
          payload[pk] = /^\d+(\.\d+)?$/.test(v) ? Number(v) : v;
        }
      }
      if (el.dataset.closeBs) state.backstage = false;
      if (el.dataset.closeModal) state.modal = null;
      if (el.dataset.closeCtx) state.ctxMenu = null;
      if (el.dataset.closeColor) state.colorPop = null;
      if (el.dataset.closeBorder) { state.borderPop = null; state.borderSubmenu = null; }
      if (el.dataset.closeNumfmt) state.numFmtPop = null;
      if (el.dataset.closeFreeze) state.freezePop = null;
      if (el.dataset.closeMerge) state.mergePop = null;
      if (cmd === "home.border" && payload.style) state.lastBorderStyle = payload.style;
      if (cmd === "home.bg_color" && payload.color) state.lastBgColor = payload.color;
      if (cmd === "home.fg_color" && payload.color) state.lastFgColor = payload.color;
      await runCmd(cmd, payload, { openXray: !!el.dataset.openXray });
    };
  });

  document.querySelectorAll("[data-toggle-cmd]").forEach((el) => {
    el.onchange = () => runCmd(el.dataset.toggleCmd, {});
  });

  // Modals / Drawers / Backstage navigation
  document.querySelectorAll("[data-open-bs]").forEach((el) => el.onclick = () => { state.backstage = true; state.backstagePage = el.dataset.openBs; render(); });
  document.querySelectorAll("[data-bs-page]").forEach((el) => el.onclick = () => { state.backstagePage = el.dataset.bsPage; render(); });
  document.querySelectorAll("[data-close-bs]:not([data-cmd])").forEach((el) => el.onclick = () => { state.backstage = false; render(); });
  document.querySelectorAll("[data-opt-cat]").forEach((el) => el.onclick = () => { state.optionsCat = Number(el.dataset.optCat); render(); });
  document.querySelectorAll("[data-recent-tab]").forEach((el) => el.onclick = () => { state.recentTab = el.dataset.recentTab; render(); });
  document.querySelectorAll("[data-open-pr]").forEach((el) => el.onclick = () => { state.drawer = state.drawer === "pr" ? null : "pr"; render(); });
  document.querySelectorAll("[data-open-xray]").forEach((el) => {
    el.onclick = async (e) => {
      if (e) e.stopPropagation();
      if (el.dataset.closeCtx) state.ctxMenu = null;
      if (el.dataset.closeModal) state.modal = null;
      if (el.dataset.closeColor) state.colorPop = null;
      if (el.dataset.closeBorder) state.borderPop = null;
      if (el.dataset.cmd) {
        const payload = {};
        for (const [k, v] of Object.entries(el.dataset)) {
          if (k.startsWith("arg")) {
            const pk = k.slice(3, 4).toLowerCase() + k.slice(4);
            payload[pk] = /^\d+(\.\d+)?$/.test(v) ? Number(v) : v;
          }
        }
        await runCmd(el.dataset.cmd, payload, {});
        state.backstage = false;
      } else {
        state.backstage = false;
      }
      const tab = el.dataset.openXray === "heatmap" ? "heatmap" : "trace";
      await openXray(tab);
    };
  });
  document.querySelectorAll("[data-ctx-row-height]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const row = Number(el.dataset.ctxRowHeight);
      const cur = (state.snap.rowHeights && state.snap.rowHeights[row]) || 20;
      state.ctxMenu = null;
      const raw = window.prompt(t("row_height_prompt"), String(cur));
      if (raw == null) { render(); return; }
      const h = Number(raw);
      if (Number.isFinite(h) && h > 0) runCmd("home.set_row_height", { row, height: Math.round(h) });
      else render();
    };
  });
  document.querySelectorAll("[data-ctx-col-width]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const col = Number(el.dataset.ctxColWidth);
      const cur = (state.snap.colWidths && state.snap.colWidths[col]) || 92;
      state.ctxMenu = null;
      const raw = window.prompt(t("col_width_prompt"), String(cur));
      if (raw == null) { render(); return; }
      const w = Number(raw);
      if (Number.isFinite(w) && w > 0) runCmd("home.set_col_width", { col, width: Math.round(w) });
      else render();
    };
  });
  document.querySelectorAll("[data-xray-tab]").forEach((el) => el.onclick = () => { state.xrayTab = el.dataset.xrayTab; render(); });
  document.querySelectorAll("[data-refresh-xray]").forEach((el) => el.onclick = () => openXray(state.xrayTab));
  document.querySelectorAll("[data-close-drawer]").forEach((el) => el.onclick = () => { state.drawer = null; render(); });

  document.querySelectorAll("[data-open-modal]").forEach((el) => {
    el.onclick = async (e) => {
      e.stopPropagation();
      state.ctxMenu = null;
      state.ctxPasteSub = false;
      state.filterPop = null;
      state.pastePop = null;
      state.dvPop = null;
      state.colorPop = null;
      state.borderPop = null;
      state.borderSubmenu = null;
      state.numFmtPop = null;
      state.freezePop = null;
      state.mergePop = null;
      state.modal = el.dataset.openModal;
      if (state.modal === "palette" && !state.commands.length) state.commands = await invoke("list_commands");
      if (state.modal === "fn") { await loadFunctions(); return; }
      render();
    };
  });
  document.querySelectorAll("[data-open-fmt]").forEach((el) => { el.onclick = (e) => { e.stopPropagation(); openFormatCellsModal(el.dataset.openFmt); }; });
  document.querySelectorAll("[data-open-paste]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const r = el.getBoundingClientRect();
      const was = !!state.pastePop;
      closePopups();
      state.pastePop = was ? null : { x: r.left, y: r.bottom + 4 };
      render();
    };
  });
  document.querySelectorAll("[data-close-paste]").forEach((el) => {
    el.addEventListener("click", () => { state.pastePop = null; state.ctxPasteSub = false; });
  });
  if (q("btn-ctx-paste-sub")) {
    q("btn-ctx-paste-sub").onclick = (e) => {
      e.stopPropagation();
      state.ctxPasteSub = !state.ctxPasteSub;
      render();
    };
  }
  document.querySelectorAll("[data-dv-open]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const [r, c] = el.dataset.dvOpen.split(":").map(Number);
      const rule = findDvRule(state.snap, r, c);
      if (!rule) return;
      const items = resolveDvItems(state.snap, rule);
      const rect = el.getBoundingClientRect();
      const was = state.dvPop && state.dvPop.row === r && state.dvPop.col === c;
      closePopups();
      state.dvPop = was ? null : { row: r, col: c, x: rect.left - 104, y: rect.bottom + 2, items };
      render();
    };
  });
  document.querySelectorAll("[data-dv-pick]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const r = Number(el.dataset.dvR), c = Number(el.dataset.dvC);
      const val = el.dataset.dvPick;
      state.dvPop = null;
      runCmd("cell.set", { row: r, col: c, value: val });
    };
  });
  document.querySelectorAll("[data-open-fn-cat]").forEach((el) => { el.onclick = async () => { state.modal = "fn"; state.fnCat = el.dataset.openFnCat; state.fnQuery = ""; await loadFunctions(); }; });
  document.querySelectorAll("[data-close-modal]:not([data-cmd])").forEach((el) => {
    el.onclick = (e) => { if (e.target === el || el.tagName === "BUTTON") { state.modal = null; render(); } };
  });

  // Borders dropdown popover + submenus + draw modes
  document.querySelectorAll("[data-open-border]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const r = el.getBoundingClientRect();
      const wasOpen = !!state.borderPop;
      state.colorPop = null; state.filterPop = null; state.numFmtPop = null; state.freezePop = null; state.mergePop = null;
      state.borderSubmenu = null; state.palHexOpen = false;
      state.borderPop = wasOpen ? null : { x: r.left, y: r.bottom + 4 };
      render();
    };
  });
  document.querySelectorAll("[data-border-sub]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const sub = el.dataset.borderSub;
      state.palHexOpen = false;
      state.borderSubmenu = state.borderSubmenu === sub ? null : sub;
      render();
    };
  });
  document.querySelectorAll("[data-border-preset]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const style = el.dataset.borderPreset;
      state.lastBorderStyle = style;
      const noClose = !!el.dataset.borderNoClose;
      if (!noClose) { state.borderPop = null; state.borderSubmenu = null; }
      runCmd("home.border", { style, lineStyle: state.borderLineStyle, color: state.borderLineColor });
    };
  });
  document.querySelectorAll("[data-border-mode]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const mode = el.dataset.borderMode;
      state.borderDrawMode = state.borderDrawMode === mode ? null : mode;
      state.borderPop = null; state.borderSubmenu = null;
      render();
    };
  });
  document.querySelectorAll("[data-pick-line-style]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const st = el.dataset.pickLineStyle;
      state.borderLineStyle = st;
      if (el.dataset.autoPencil) {
        state.borderDrawMode = st === "none" ? "eraser" : "pencil";
        state.borderPop = null; state.borderSubmenu = null;
      }
      render();
    };
  });
  document.querySelectorAll("[data-close-border]").forEach((el) => {
    el.addEventListener("click", () => { state.borderPop = null; state.borderSubmenu = null; });
  });

  // Live Number Format / Freeze / Merge dropdowns
  document.querySelectorAll("[data-open-numfmt]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const r = el.getBoundingClientRect();
      const was = !!state.numFmtPop;
      closePopups();
      state.numFmtPop = was ? null : { x: r.left, y: r.bottom + 4 };
      render();
    };
  });
  document.querySelectorAll("[data-open-freeze]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const r = el.getBoundingClientRect();
      const was = !!state.freezePop;
      closePopups();
      state.freezePop = was ? null : { x: r.left, y: r.bottom + 4 };
      render();
    };
  });
  document.querySelectorAll("[data-open-merge]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const r = el.getBoundingClientRect();
      const was = !!state.mergePop;
      closePopups();
      state.mergePop = was ? null : { x: r.left, y: r.bottom + 4 };
      render();
    };
  });
  document.querySelectorAll("[data-pick-merge]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const mode = el.dataset.pickMerge;
      if (mode !== "unmerge") state.lastMergeMode = mode;
      state.mergePop = null;
      runCmd("home.merge", { mode });
    };
  });
  document.querySelectorAll("[data-close-numfmt]").forEach((el) => {
    el.addEventListener("click", () => { state.numFmtPop = null; });
  });
  document.querySelectorAll("[data-close-freeze]").forEach((el) => {
    el.addEventListener("click", () => { state.freezePop = null; });
  });

  // Unified 4-tier color picker popover & inline palettes
  document.querySelectorAll("[data-open-color]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const r = el.getBoundingClientRect();
      const kind = el.dataset.openColor;
      const was = state.colorPop && state.colorPop.kind === kind;
      state.borderPop = null; state.borderSubmenu = null; state.numFmtPop = null; state.freezePop = null; state.mergePop = null; state.filterPop = null;
      state.palHexOpen = false;
      state.colorPop = was ? null : { kind, x: r.left, y: r.bottom + 4 };
      render();
    };
  });
  const applyPickedColor = (kind, color, closePop) => {
    if (state.modal === "format" && state.fmtDraft) {
      if (kind === "border") {
        state.borderLineColor = color || "#1E293B";
        render();
        return;
      }
      if (kind === "bg") {
        state.fmtDraft.bgColor = color || "";
        render();
        return;
      }
      if (kind === "fg") {
        state.fmtDraft.fgColor = color || "";
        render();
        return;
      }
    }
    if (kind === "border") {
      if (color) state.borderLineColor = color;
      else state.borderLineColor = "#1E293B";
      // Auto-activate pencil mode when choosing border line color from Borders menu
      if (state.borderPop) {
        state.borderDrawMode = "pencil";
        state.borderPop = null;
        state.borderSubmenu = null;
      }
      state.palHexOpen = false;
      render();
      return;
    }
    if (color) {
      if (kind === "bg") state.lastBgColor = color;
      if (kind === "fg") state.lastFgColor = color;
    }
    if (closePop) state.colorPop = null;
    state.palHexOpen = false;
    runCmd(kind === "bg" ? "home.bg_color" : "home.fg_color", { color });
  };
  document.querySelectorAll("[data-pick-color]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      applyPickedColor(el.dataset.colorKind, el.dataset.pickColor, !!el.dataset.closeColor);
    };
  });
  document.querySelectorAll("[data-open-hex]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      state.palHexOpen = true;
      render();
      const hi = q("pal-hex-inp");
      if (hi) hi.focus();
    };
  });
  if (q("pal-native-inp")) {
    q("pal-native-inp").oninput = (e) => {
      state.palHexValue = e.target.value.toUpperCase();
      if (q("pal-hex-inp")) q("pal-hex-inp").value = state.palHexValue;
    };
  }
  if (q("pal-hex-inp")) {
    q("pal-hex-inp").oninput = (e) => {
      state.palHexValue = e.target.value.trim();
      if (/^#[0-9a-fA-F]{6}$/.test(state.palHexValue) && q("pal-native-inp")) {
        q("pal-native-inp").value = state.palHexValue;
      }
    };
  }
  document.querySelectorAll("[data-apply-hex]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const raw = (q("pal-hex-inp") ? q("pal-hex-inp").value : state.palHexValue).trim();
      const hex = raw.startsWith("#") ? raw : "#" + raw;
      if (!/^#[0-9a-fA-F]{6}$/.test(hex)) { showToast("Invalid hex color (#RRGGBB)"); return; }
      state.palHexValue = hex.toUpperCase();
      applyPickedColor(el.dataset.applyHex, state.palHexValue, !!el.dataset.closeColor);
    };
  });

  bindFilterEvents(q);

  // Ribbon & mini-toolbar selects
  if (q("rib-font-fam")) q("rib-font-fam").onchange = (e) => runCmd("home.font_family", { value: e.target.value });
  if (q("rib-font-sz")) q("rib-font-sz").onchange = (e) => runCmd("home.font_size", { value: Number(e.target.value) });
  if (q("ctx-font")) q("ctx-font").onchange = (e) => runCmd("home.font_family", { value: e.target.value });
  if (q("ctx-font-sz")) q("ctx-font-sz").onchange = (e) => runCmd("home.font_size", { value: Number(e.target.value) });
  if (q("rib-page-size")) q("rib-page-size").onchange = (e) => runCmd("page.size", { value: e.target.value });
  if (q("rib-page-margins")) q("rib-page-margins").onchange = (e) => runCmd("page.margins", { value: e.target.value });
  if (q("zoom-slider")) q("zoom-slider").oninput = (e) => runCmd("view.zoom", { value: Number(e.target.value) }, { silent: true });

  // Formula bar & Name box
  const fInp = q("formula-input");
  if (fInp) {
    const fWrap = q("formula-hl-wrap");
    const fMirror = q("formula-hl-mirror");
    const syncFormulaHl = () => {
      const isFormula = String(fInp.value || "").startsWith("=");
      if (fWrap) fWrap.classList.toggle("hl-active", state.formulaFocused && isFormula);
      if (fMirror) fMirror.innerHTML = highlightFormulaHtml(fInp.value);
      updateRefHighlightsOnGrid(state.formulaFocused ? fInp.value : activeFormulaHighlightText());
    };
    const clearFormulaPending = (commit) => {
      if (state.formulaBlurTimer) { clearTimeout(state.formulaBlurTimer); state.formulaBlurTimer = null; }
      const pend = state.formulaPending;
      state.formulaPending = null;
      if (commit && pend && pend.value !== pend.original) {
        trackPendingCommit((async () => {
          await runCmd("cell.set", { row: pend.target.row, col: pend.target.col, value: pend.value });
        })());
      }
      return pend;
    };
    const commitFormulaBar = (nav) => {
      clearFormulaPending(false);
      const target = state.formulaCell || { row: state.snap.activeRow, col: state.snap.activeCol };
      const value = fInp.value;
      state.formulaCell = null;
      state.fxOriginal = null;
      state.formulaFocused = false;
      cancelFnAc();
      if (nav) optimisticActive(nav.row, nav.col);
      fInp.blur();
      const p = (async () => {
        await runCmd("cell.set", { row: target.row, col: target.col, value });
        if (nav) await runCmd("cell.select", { row: nav.row, col: nav.col }, { silent: true });
      })();
      return trackPendingCommit(p);
    };
    const cancelFormulaBar = () => {
      clearFormulaPending(false);
      const restore = state.fxOriginal != null ? state.fxOriginal : state.snap.activeFormula;
      state.formulaCell = null;
      state.fxOriginal = null;
      state.formulaFocused = false;
      cancelFnAc();
      fInp.value = restore;
      syncFormulaHl();
      fInp.blur();
    };
    fInp.onfocus = () => {
      // Focus restored by render()/focusSnap: keep the in-progress edit.
      if (state.formulaFocused && state.formulaCell) { syncFormulaHl(); return; }
      clearFormulaPending(true);
      if (state.editing) {
        // Seamlessly continue an inline edit in the formula bar.
        const edit = state.editing;
        const edEl = document.getElementById("inline-editor");
        const txt = edEl ? edEl.value : String(edit.text == null ? "" : edit.text);
        state.editing = null;
        cancelFnAc();
        const origCell = state.snap.cells.find((x) => x.row === edit.row && x.col === edit.col);
        state.formulaFocused = true;
        state.formulaCell = { row: edit.row, col: edit.col };
        state.fxOriginal = origCell ? origCell.raw : "";
        if (edEl) edEl.remove();
        fInp.value = txt;
        syncFormulaHl();
        updateFnAutocomplete(fInp, txt);
        updateRefHighlightsOnGrid(txt);
        return;
      }
      state.formulaFocused = true;
      state.formulaCell = { row: state.snap.activeRow, col: state.snap.activeCol };
      state.fxOriginal = fInp.value;
      syncFormulaHl();
    };
    fInp.onblur = () => {
      const target = state.formulaCell;
      const value = fInp.value;
      const original = state.fxOriginal;
      state.formulaFocused = false;
      state.formulaCell = null;
      state.fxOriginal = null;
      if (!target) { syncFormulaHl(); return; }
      // Clicking another cell/control commits the formula bar value to the
      // cell that was active when editing started (never silently drops it).
      clearTimeout(state.formulaBlurTimer);
      const rec = { target, value, original };
      state.formulaPending = rec;
      state.formulaBlurTimer = setTimeout(() => {
        if (state.formulaPending !== rec) return;
        state.formulaPending = null;
        state.formulaBlurTimer = null;
        cancelFnAc();
        if (rec.value !== rec.original) {
          trackPendingCommit((async () => {
            await runCmd("cell.set", { row: target.row, col: target.col, value: rec.value });
          })());
        }
      }, 120);
      syncFormulaHl();
    };
    fInp.oninput = () => {
      syncFormulaHl();
      updateFnAutocomplete(fInp, fInp.value);
    };
    fInp.onkeydown = (e) => {
      if (e.isComposing || e.keyCode === 229) return;
      if (e.key === "F4") {
        e.preventDefault();
        if (cycleRefAbsMode(fInp)) syncFormulaHl();
        return;
      }
      const ac = currentFnAc(fInp);
      if (ac && ac.items && ac.items.length) {
        if (e.key === "ArrowDown") { e.preventDefault(); e.stopPropagation(); ac.idx = (ac.idx + 1) % ac.items.length; renderFnAc(); return; }
        if (e.key === "ArrowUp") { e.preventDefault(); e.stopPropagation(); ac.idx = (ac.idx - 1 + ac.items.length) % ac.items.length; renderFnAc(); return; }
        if (e.key === "Tab" || e.key === "Enter") { e.preventDefault(); e.stopPropagation(); applyFnAutocomplete(ac.items[ac.idx].name); return; }
        if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); cancelFnAc(); return; }
      }
      const target = state.formulaCell || { row: state.snap.activeRow, col: state.snap.activeCol };
      if (e.key === "Enter") {
        e.preventDefault();
        e.stopPropagation();
        commitFormulaBar({ row: e.shiftKey ? Math.max(0, target.row - 1) : target.row + 1, col: target.col });
      } else if (e.key === "Tab") {
        e.preventDefault();
        e.stopPropagation();
        commitFormulaBar({ row: target.row, col: e.shiftKey ? Math.max(0, target.col - 1) : target.col + 1 });
      } else if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        cancelFormulaBar();
      }
    };
    if (q("fx-ok")) q("fx-ok").onclick = () => commitFormulaBar(null);
    if (q("fx-cancel")) q("fx-cancel").onclick = () => cancelFormulaBar();
  }
  if (q("name-box")) q("name-box").onkeydown = (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      const m = q("name-box").value.trim().match(/^([A-Za-z]+)(\d+)$/);
      if (m) {
        let c = 0;
        for (const ch of m[1].toUpperCase()) c = c * 26 + (ch.charCodeAt(0) - 64);
        optimisticActive(Number(m[2]) - 1, c - 1);
        runCmd("cell.select", { row: Number(m[2]) - 1, col: c - 1 }, { silent: true });
      }
    }
  };

  function bindGridCellHandlers() {
    const tbodyEl = document.getElementById("grid-tbody");
    if (!tbodyEl || tbodyEl.dataset.delegated === "1") return;
    tbodyEl.dataset.delegated = "1";
    const cellFromEvent = (e) => {
      const td = e.target && e.target.closest ? e.target.closest("td.cell") : null;
      if (!td || !tbodyEl.contains(td)) return null;
      return { td, r: Number(td.dataset.r), c: Number(td.dataset.c) };
    };
    tbodyEl.addEventListener("mousedown", (e) => {
      const fh = e.target && e.target.closest ? e.target.closest("[data-fill-handle]") : null;
      if (fh) {
        e.stopPropagation();
        e.preventDefault();
        const sr0 = state.snap.selR0, sc0 = state.snap.selC0;
        const sr1 = state.snap.selR1, sc1 = state.snap.selC1;
        let tr1 = sr1, tc1 = sc1;
        const mv = (ev) => {
          const el = document.elementFromPoint(ev.clientX, ev.clientY);
          const td = el && el.closest("td.cell");
          if (!td) return;
          tr1 = Math.max(sr1, Number(td.dataset.r));
          tc1 = Math.max(sc1, Number(td.dataset.c));
          tbodyEl.querySelectorAll("td.cell").forEach((cell) => {
            const cr = Number(cell.dataset.r), cc = Number(cell.dataset.c);
            const inPreview = cr >= sr0 && cr <= tr1 && cc >= sc0 && cc <= tc1;
            cell.classList.toggle("fill-preview", inPreview && (cr > sr1 || cc > sc1));
          });
        };
        const up = () => {
          window.removeEventListener("mousemove", mv);
          window.removeEventListener("mouseup", up);
          tbodyEl.querySelectorAll("td.cell.fill-preview").forEach((c) => c.classList.remove("fill-preview"));
          if (tr1 > sr1 || tc1 > sc1) {
            runCmd("home.fill_series", { sr0, sc0, sr1, sc1, tr1, tc1 });
          }
        };
        window.addEventListener("mousemove", mv);
        window.addEventListener("mouseup", up);
        return;
      }
      if (e.button !== 0) return;
      if (e.target.closest("[data-filter-col]") || e.target.closest("[data-cb-cell]") || e.target.closest("#inline-editor")) return;
      const hit = cellFromEvent(e);
      if (!hit) return;
      const { r, c } = hit;
      if (state.borderDrawMode) {
        closePopups();
        const td = e.target.closest("td.cell");
        if (td && (state.borderDrawMode === "pencil" || state.borderDrawMode === "eraser")) {
          const rect = td.getBoundingClientRect();
          const dt = Math.abs(e.clientY - rect.top);
          const db = Math.abs(rect.bottom - e.clientY);
          const dl = Math.abs(e.clientX - rect.left);
          const dr = Math.abs(rect.right - e.clientX);
          const mn = Math.min(dt, db, dl, dr);
          if (mn <= 8) {
            const edge = mn === dt ? "t" : mn === db ? "b" : mn === dl ? "l" : "r";
            runCmd("home.border_edge", {
              row: r, col: c, edge,
              erase: state.borderDrawMode === "eraser",
              lineStyle: state.borderLineStyle,
              color: state.borderLineColor,
            });
            return;
          }
        }
        state.borderDrawDrag = { r0: r, c0: c, r1: r, c1: c };
        return;
      }
      closePopups();
      if (e.shiftKey) {
        runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol, rowEnd: r, colEnd: c }, { silent: true });
      } else {
        if (state.editing && (state.editing.row !== r || state.editing.col !== c)) {
          commitInlineEdit(null, false);
        }
        state.tabAnchorCol = null;
        state.draggingSel = { r0: r, c0: c, r1: r, c1: c };
        optimisticActive(r, c);
      }
    });
    tbodyEl.addEventListener("mouseover", (e) => {
      if (state.borderDrawDrag) {
        const hit = cellFromEvent(e);
        if (!hit) return;
        state.borderDrawDrag.r1 = hit.r;
        state.borderDrawDrag.c1 = hit.c;
        const sr0 = Math.min(state.borderDrawDrag.r0, hit.r), sr1 = Math.max(state.borderDrawDrag.r0, hit.r);
        const sc0 = Math.min(state.borderDrawDrag.c0, hit.c), sc1 = Math.max(state.borderDrawDrag.c0, hit.c);
        tbodyEl.querySelectorAll("td.cell").forEach((el) => {
          const er = Number(el.dataset.r), ec = Number(el.dataset.c);
          const inside = er >= sr0 && er <= sr1 && ec >= sc0 && ec <= sc1;
          el.classList.toggle("fill-preview", inside);
        });
        return;
      }
      if (!state.draggingSel) return;
      const hit = cellFromEvent(e);
      if (!hit) return;
      const { r, c } = hit;
      if (state.draggingSel.r1 === r && state.draggingSel.c1 === c) return;
      state.draggingSel.r1 = r;
      state.draggingSel.c1 = c;
      const sr0 = Math.min(state.draggingSel.r0, r), sr1 = Math.max(state.draggingSel.r0, r);
      const sc0 = Math.min(state.draggingSel.c0, c), sc1 = Math.max(state.draggingSel.c0, c);
      tbodyEl.querySelectorAll("td.cell").forEach((el) => {
        const er = Number(el.dataset.r), ec = Number(el.dataset.c);
        const inside = er >= sr0 && er <= sr1 && ec >= sc0 && ec <= sc1;
        el.classList.toggle("in-sel", inside && !(er === state.draggingSel.r0 && ec === state.draggingSel.c0));
        el.classList.toggle("sel-top", inside && er === sr0);
        el.classList.toggle("sel-bot", inside && er === sr1);
        el.classList.toggle("sel-left", inside && ec === sc0);
        el.classList.toggle("sel-right", inside && ec === sc1);
      });
    });
    tbodyEl.addEventListener("click", (e) => {
      const fa = e.target && e.target.closest ? e.target.closest("[data-filter-col]") : null;
      if (fa) {
        e.stopPropagation();
        const rect = fa.getBoundingClientRect();
        const col = Number(fa.dataset.filterCol);
        const colDef = (state.snap.filterColumns || []).find((f) => f.col === col);
        closePopups();
        state.fltSearch = "";
        state.fltDraftHidden = new Set((colDef && colDef.hiddenValues) || []);
        state.filterPop = { col, x: rect.left, y: rect.bottom + 2 };
        render();
        return;
      }
      if (e.target.closest("[data-cb-cell]") || e.target.closest("#inline-editor") || e.target.closest("[data-fill-handle]")) return;
      const hit = cellFromEvent(e);
      if (!hit) return;
      const { r, c } = hit;
      if (state.borderDrawMode) return;
      if (state.draggingSel && (state.draggingSel.r0 !== state.draggingSel.r1 || state.draggingSel.c0 !== state.draggingSel.c1)) return;
      if (e.shiftKey || e.detail > 1) return;
      if (!(state.editing && state.editing.row === r && state.editing.col === c)) {
        if (state.editing) commitInlineEdit(null, false);
        else state.editing = null;
      }
      optimisticActive(r, c);
      runCmd("cell.select", { row: r, col: c }, { silent: true });
    });
    tbodyEl.addEventListener("dblclick", (e) => {
      const hit = cellFromEvent(e);
      if (!hit) return;
      const { r, c } = hit;
      if (state.editing) commitInlineEdit(null, false);
      const cell = state.snap.cells.find((x) => x.row === r && x.col === c);
      if (cell && cell.spillOrigin) {
        optimisticActive(r, c);
        showToast(t("spill_readonly", { origin: cell.spillOrigin }));
        return;
      }
      optimisticActive(r, c);
      state.tabAnchorCol = null;
      state.editing = { row: r, col: c, text: cell ? cell.raw : "" };
      cancelFnAc();
      render();
      const ed = q("inline-editor");
      if (ed) {
        ed.focus();
        ed.setSelectionRange(ed.value.length, ed.value.length);
        updateRefHighlightsOnGrid(ed.value);
      }
    });
    tbodyEl.addEventListener("contextmenu", (e) => {
      const rowHdr = e.target && e.target.closest ? e.target.closest("th.row-hdr[data-row-hdr]") : null;
      if (rowHdr) {
        e.preventDefault();
        state.ctxMenu = { x: e.clientX, y: e.clientY, kind: "row", index: Number(rowHdr.dataset.rowHdr) };
        render();
        return;
      }
      const hit = cellFromEvent(e);
      if (!hit) return;
      const { r, c } = hit;
      e.preventDefault();
      const snap = state.snap;
      const insideSel = snap && r >= snap.selR0 && r <= snap.selR1 && c >= snap.selC0 && c <= snap.selC1;
      if (insideSel) {
        state.ctxMenu = { x: e.clientX, y: e.clientY };
        render();
        return;
      }
      optimisticActive(r, c);
      runCmd("cell.select", { row: r, col: c }, { silent: true }).then(() => {
        state.ctxMenu = { x: e.clientX, y: e.clientY };
        render();
      });
    });
    tbodyEl.addEventListener("change", (e) => {
      const cb = e.target && e.target.closest ? e.target.closest("[data-cb-cell]") : null;
      if (!cb) return;
      const [r, c] = cb.dataset.cbCell.split(":").map(Number);
      runCmd("cell.toggle_checkbox", { row: r, col: c });
    });
  }
  function bindCanvasGridHandlers() {
    const canvas = q("grid-canvas");
    if (!canvas || canvas.dataset.delegated === "1") return;
    canvas.dataset.delegated = "1";
    let suppressNextClick = false;
    let lastColResizeClick = { col: -1, ts: 0 };

    canvas.addEventListener("mousemove", (e) => {
      if (state.draggingSel || state.borderDrawDrag || state.fillPreviewRange || state.colResizePreview) return;
      const hit = hitTestCanvas(e.clientX, e.clientY);
      if (!hit) { canvas.style.cursor = ""; return; }
      if (hit.kind === "col_resize") canvas.style.cursor = "col-resize";
      else if (hit.kind === "fill_handle") canvas.style.cursor = "crosshair";
      else if (hit.kind === "filter_arrow" || hit.kind === "dv_arrow" || hit.kind === "checkbox") canvas.style.cursor = "pointer";
      else canvas.style.cursor = "";
    });

    canvas.addEventListener("mousedown", (e) => {
      if (e.button !== 0) return;
      const hit = hitTestCanvas(e.clientX, e.clientY);
      if (!hit) return;

      if (hit.kind === "col_resize") {
        e.stopPropagation();
        e.preventDefault();
        const col = hit.col;
        const now = Date.now();
        if (lastColResizeClick.col === col && now - lastColResizeClick.ts < 350) {
          lastColResizeClick = { col: -1, ts: 0 };
          suppressNextClick = true;
          runCmd("home.autofit_col", { col });
          return;
        }
        lastColResizeClick = { col, ts: now };
        const startX = e.clientX;
        const scale = Math.max(0.05, (state.snap.zoom || 100) / 100);
        const startW = (state.snap.colWidths && state.snap.colWidths[col]) || 92;
        let lastW = startW;
        const mv = (ev) => {
          lastW = Math.max(42, Math.min(480, Math.round(startW + (ev.clientX - startX) / scale)));
          state.colResizePreview = { col, width: lastW };
          scheduleCanvasDraw();
        };
        const up = () => {
          window.removeEventListener("mousemove", mv);
          window.removeEventListener("mouseup", up);
          state.colResizePreview = null;
          if (lastW !== startW) {
            runCmd("home.set_col_width", { col, width: lastW }, { silent: true });
          } else {
            scheduleCanvasDraw();
          }
        };
        window.addEventListener("mousemove", mv);
        window.addEventListener("mouseup", up);
        suppressNextClick = true;
        return;
      }

      if (hit.kind === "fill_handle") {
        e.stopPropagation();
        e.preventDefault();
        const sr0 = state.snap.selR0, sc0 = state.snap.selC0;
        const sr1 = state.snap.selR1, sc1 = state.snap.selC1;
        let tr1 = sr1, tc1 = sc1;
        state.fillPreviewRange = { r0: sr0, c0: sc0, r1: sr1, c1: sc1 };
        const mv = (ev) => {
          const ch = hitTestCanvas(ev.clientX, ev.clientY);
          if (!ch || (ch.kind !== "cell" && ch.kind !== "filter_arrow" && ch.kind !== "checkbox")) return;
          tr1 = Math.max(sr1, ch.row);
          tc1 = Math.max(sc1, ch.col);
          state.fillPreviewRange = { r0: sr0, c0: sc0, r1: tr1, c1: tc1 };
          scheduleCanvasDraw();
        };
        const up = () => {
          window.removeEventListener("mousemove", mv);
          window.removeEventListener("mouseup", up);
          state.fillPreviewRange = null;
          if (tr1 > sr1 || tc1 > sc1) {
            runCmd("home.fill_series", { sr0, sc0, sr1, sc1, tr1, tc1 });
          } else {
            scheduleCanvasDraw();
          }
        };
        window.addEventListener("mousemove", mv);
        window.addEventListener("mouseup", up);
        suppressNextClick = true;
        return;
      }

      if (hit.kind === "filter_arrow") {
        e.stopPropagation();
        suppressNextClick = true;
        const col = hit.col;
        const colDef = (state.snap.filterColumns || []).find((f) => f.col === col);
        closePopups();
        state.fltSearch = "";
        state.fltDraftHidden = new Set((colDef && colDef.hiddenValues) || []);
        state.filterPop = { col, x: hit.rect.left, y: hit.rect.bottom + 2 };
        render();
        return;
      }

      if (hit.kind === "dv_arrow") {
        e.stopPropagation();
        suppressNextClick = true;
        const rule = findDvRule(state.snap, hit.row, hit.col);
        if (!rule) return;
        const items = resolveDvItems(state.snap, rule);
        const was = state.dvPop && state.dvPop.row === hit.row && state.dvPop.col === hit.col;
        closePopups();
        state.dvPop = was ? null : { row: hit.row, col: hit.col, x: hit.rect.left - 104, y: hit.rect.bottom + 2, items };
        render();
        return;
      }

      if (hit.kind === "checkbox") {
        e.stopPropagation();
        suppressNextClick = true;
        runCmd("cell.toggle_checkbox", { row: hit.row, col: hit.col });
        return;
      }

      if (hit.kind === "col_hdr") {
        const g = getGridGeometry(state.snap);
        const maxR = g ? Math.max(31, g.numRows - 1) : 31;
        closePopups();
        suppressNextClick = true;
        runCmd("cell.select", { row: 0, col: hit.col, rowEnd: Math.min(maxR, 999), colEnd: hit.col }, { silent: true });
        return;
      }

      if (hit.kind === "row_hdr") {
        const g = getGridGeometry(state.snap);
        const maxC = g ? Math.max(15, g.numCols - 1) : 15;
        closePopups();
        suppressNextClick = true;
        runCmd("cell.select", { row: hit.row, col: 0, rowEnd: hit.row, colEnd: Math.min(maxC, 49) }, { silent: true });
        return;
      }

      if (hit.kind !== "cell") return;
      const { row: r, col: c, edgeDist } = hit;

      if (state.borderDrawMode) {
        closePopups();
        if (state.borderDrawMode === "pencil" || state.borderDrawMode === "eraser") {
          const mn = Math.min(edgeDist.t, edgeDist.b, edgeDist.l, edgeDist.r);
          if (mn <= 8) {
            const edge = mn === edgeDist.t ? "t" : mn === edgeDist.b ? "b" : mn === edgeDist.l ? "l" : "r";
            suppressNextClick = true;
            runCmd("home.border_edge", {
              row: r, col: c, edge,
              erase: state.borderDrawMode === "eraser",
              lineStyle: state.borderLineStyle,
              color: state.borderLineColor,
            });
            return;
          }
        }
        state.borderDrawDrag = { r0: r, c0: c, r1: r, c1: c };
        const mvBorder = (ev) => {
          if (!state.borderDrawDrag) return;
          const h2 = hitTestCanvas(ev.clientX, ev.clientY);
          if (!h2 || h2.kind !== "cell") return;
          if (state.borderDrawDrag.r1 === h2.row && state.borderDrawDrag.c1 === h2.col) return;
          state.borderDrawDrag.r1 = h2.row;
          state.borderDrawDrag.c1 = h2.col;
          scheduleCanvasDraw();
        };
        const upBorder = () => {
          window.removeEventListener("mousemove", mvBorder);
          window.removeEventListener("mouseup", upBorder);
        };
        window.addEventListener("mousemove", mvBorder);
        window.addEventListener("mouseup", upBorder);
        suppressNextClick = true;
        return;
      }

      closePopups();
      if (e.shiftKey) {
        suppressNextClick = true;
        runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol, rowEnd: r, colEnd: c }, { silent: true });
        return;
      }

      if (state.editing && (state.editing.row !== r || state.editing.col !== c)) {
        commitInlineEdit(null, false);
      }
      state.tabAnchorCol = null;
      state.draggingSel = { r0: r, c0: c, r1: r, c1: c };
      optimisticActive(r, c);
      scheduleCanvasDraw();
      const mvSel = (ev) => {
        if (!state.draggingSel) return;
        const h2 = hitTestCanvas(ev.clientX, ev.clientY);
        if (!h2 || h2.kind !== "cell") return;
        if (state.draggingSel.r1 === h2.row && state.draggingSel.c1 === h2.col) return;
        state.draggingSel.r1 = h2.row;
        state.draggingSel.c1 = h2.col;
        scheduleCanvasDraw();
      };
      const upSel = () => {
        window.removeEventListener("mousemove", mvSel);
        window.removeEventListener("mouseup", upSel);
      };
      window.addEventListener("mousemove", mvSel);
      window.addEventListener("mouseup", upSel);
    });

    canvas.addEventListener("click", (e) => {
      if (suppressNextClick) { suppressNextClick = false; return; }
      const hit = hitTestCanvas(e.clientX, e.clientY);
      if (!hit || hit.kind !== "cell") return;
      if (state.borderDrawMode) return;
      if (state.draggingSel && (state.draggingSel.r0 !== state.draggingSel.r1 || state.draggingSel.c0 !== state.draggingSel.c1)) return;
      if (e.shiftKey || e.detail > 1) return;
      const { row: r, col: c } = hit;
      if (!(state.editing && state.editing.row === r && state.editing.col === c)) {
        if (state.editing) commitInlineEdit(null, false);
        else state.editing = null;
      }
      optimisticActive(r, c);
      runCmd("cell.select", { row: r, col: c }, { silent: true });
    });

    canvas.addEventListener("dblclick", (e) => {
      const hit = hitTestCanvas(e.clientX, e.clientY);
      if (!hit || hit.kind !== "cell") return;
      const { row: r, col: c } = hit;
      if (state.editing) commitInlineEdit(null, false);
      const cell = state.snap.cells.find((x) => x.row === r && x.col === c);
      if (cell && cell.spillOrigin) {
        optimisticActive(r, c);
        showToast(t("spill_readonly", { origin: cell.spillOrigin }));
        return;
      }
      optimisticActive(r, c);
      state.tabAnchorCol = null;
      state.editing = { row: r, col: c, text: cell ? cell.raw : "" };
      cancelFnAc();
      render();
      const ed = q("inline-editor");
      if (ed) {
        ed.focus();
        ed.setSelectionRange(ed.value.length, ed.value.length);
        updateRefHighlightsOnGrid(ed.value);
      }
    });

    canvas.addEventListener("contextmenu", (e) => {
      const hit = hitTestCanvas(e.clientX, e.clientY);
      if (!hit) return;
      if (hit.kind === "row_hdr") {
        e.preventDefault();
        state.ctxMenu = { x: e.clientX, y: e.clientY, kind: "row", index: hit.row };
        render();
        return;
      }
      if (hit.kind === "col_hdr") {
        e.preventDefault();
        state.ctxMenu = { x: e.clientX, y: e.clientY, kind: "col", index: hit.col };
        render();
        return;
      }
      if (hit.kind !== "cell") return;
      e.preventDefault();
      const { row: r, col: c } = hit;
      const snap = state.snap;
      const insideSel = snap && r >= snap.selR0 && r <= snap.selR1 && c >= snap.selC0 && c <= snap.selC1;
      if (insideSel) {
        state.ctxMenu = { x: e.clientX, y: e.clientY };
        render();
        return;
      }
      optimisticActive(r, c);
      runCmd("cell.select", { row: r, col: c }, { silent: true }).then(() => {
        state.ctxMenu = { x: e.clientX, y: e.clientY };
        render();
      });
    });
  }
  bindCanvasGridHandlers();
  bindGridCellHandlers();
  const theadElForCtx = q("grid-thead");
  if (theadElForCtx) {
    theadElForCtx.addEventListener("contextmenu", (e) => {
      const colHdr = e.target && e.target.closest ? e.target.closest("th.col-hdr[data-col-hdr]") : null;
      if (!colHdr) return;
      e.preventDefault();
      state.ctxMenu = { x: e.clientX, y: e.clientY, kind: "col", index: Number(colHdr.dataset.colHdr) };
      render();
    });
  }

  const ed = q("inline-editor");
  if (ed) {
    ed.oninput = () => {
      if (state.editing) state.editing.text = ed.value;
      updateFnAutocomplete(ed, ed.value);
      updateRefHighlightsOnGrid(ed.value);
    };
    ed.onkeydown = (e) => {
      e.stopPropagation();
      if (e.isComposing || e.keyCode === 229) return;
      if (e.key === "F4") {
        e.preventDefault();
        cycleRefAbsMode(ed);
        return;
      }
      const ac = currentFnAc(ed);
      if (ac && ac.items && ac.items.length) {
        if (e.key === "ArrowDown") { e.preventDefault(); ac.idx = (ac.idx + 1) % ac.items.length; renderFnAc(); return; }
        if (e.key === "ArrowUp") { e.preventDefault(); ac.idx = (ac.idx - 1 + ac.items.length) % ac.items.length; renderFnAc(); return; }
        if (e.key === "Tab" || e.key === "Enter") { e.preventDefault(); applyFnAutocomplete(ac.items[ac.idx].name); return; }
        if (e.key === "Escape") { e.preventDefault(); cancelFnAc(); return; }
      }
      const edit = state.editing;
      if (!edit) return;
      if (e.key === "Enter") {
        e.preventDefault();
        const { row, col } = edit;
        const nextCol = e.shiftKey ? col : (state.tabAnchorCol != null ? state.tabAnchorCol : col);
        const nextRow = e.shiftKey ? Math.max(0, row - 1) : row + 1;
        state.tabAnchorCol = null;
        commitInlineEdit({ row: nextRow, col: nextCol }, true);
      } else if (e.key === "Tab") {
        e.preventDefault();
        const { row, col } = edit;
        if (state.tabAnchorCol == null) state.tabAnchorCol = col;
        const nextCol = e.shiftKey ? Math.max(0, col - 1) : col + 1;
        commitInlineEdit({ row, col: nextCol }, true);
      } else if (e.key === "Escape") {
        e.preventDefault();
        cancelInlineEdit();
      }
    };
    ed.onblur = () => {
      const edit = state.editing;
      if (!edit) return;
      setTimeout(() => {
        if (state.editing !== edit) return;
        if (!ed.isConnected || document.getElementById("inline-editor") !== ed) return;
        const ae = document.activeElement;
        if (ae && (ae.id === "inline-editor" || ae.id === "formula-input")) return;
        commitInlineEdit(null, true);
        cancelFnAc();
      }, 120);
    };
  }

  // Column drag-to-resize + double-click AutoFit (UX5)
  document.querySelectorAll("[data-resize-col]").forEach((el) => {
    const col = Number(el.dataset.resizeCol);
    el.ondblclick = (e) => { e.stopPropagation(); runCmd("home.autofit_col", { col }); };
    el.onmousedown = (e) => {
      e.stopPropagation();
      e.preventDefault();
      const startX = e.clientX;
      const startW = state.snap.colWidths[col] || 96;
      const cols = document.querySelectorAll(".grid-table colgroup col");
      const colEl = cols[col + 1];
      let lastW = startW;
      const mv = (ev) => {
        lastW = Math.max(42, Math.min(480, Math.round(startW + (ev.clientX - startX))));
        if (colEl) colEl.style.width = `${lastW}px`;
      };
      const up = () => {
        window.removeEventListener("mousemove", mv);
        window.removeEventListener("mouseup", up);
        if (lastW !== startW) runCmd("home.set_col_width", { col, width: lastW }, { silent: true });
      };
      window.addEventListener("mousemove", mv);
      window.addEventListener("mouseup", up);
    };
  });

  // Sheet tabs
  document.querySelectorAll("[data-sheet]").forEach((el) => {
    el.onclick = () => { state.sheetListOpen = false; runCmd("sheet.select", { name: el.dataset.sheet }, { silent: true }); };
    el.ondblclick = () => {
      const next = window.prompt(t("rename_prompt"), el.dataset.sheet);
      if (next && next.trim()) runCmd("sheet.rename", { oldName: el.dataset.sheet, newName: next.trim() });
    };
  });
  if (q("btn-sheet-list")) q("btn-sheet-list").onclick = (e) => { e.stopPropagation(); state.sheetListOpen = !state.sheetListOpen; render(); };
  if (q("btn-sheet-prev")) q("btn-sheet-prev").onclick = () => {
    const idx = state.snap.sheets.findIndex((x) => x.name === state.snap.activeSheet);
    if (idx > 0) runCmd("sheet.select", { name: state.snap.sheets[idx - 1].name }, { silent: true });
  };
  if (q("btn-sheet-next")) q("btn-sheet-next").onclick = () => {
    const idx = state.snap.sheets.findIndex((x) => x.name === state.snap.activeSheet);
    if (idx >= 0 && idx < state.snap.sheets.length - 1) runCmd("sheet.select", { name: state.snap.sheets[idx + 1].name }, { silent: true });
  };

  // PR diff per-cell buttons
  document.querySelectorAll("[data-pr-accept]").forEach((el) => el.onclick = () => { const [sheet, addr] = el.dataset.prAccept.split("|"); runCmd("review.pr_accept_cell", { sheet, addr }); });
  document.querySelectorAll("[data-pr-reject]").forEach((el) => el.onclick = () => { const [sheet, addr] = el.dataset.prReject.split("|"); runCmd("review.pr_reject_cell", { sheet, addr }); });

  // Jump to cell
  document.querySelectorAll("[data-jump-cell]").forEach((el) => el.onclick = () => {
    const [sheet, addr] = el.dataset.jumpCell.split("!");
    const m = addr.match(/^([A-Za-z]+)(\d+)$/);
    if (m) {
      let c = 0;
      for (const ch of m[1].toUpperCase()) c = c * 26 + (ch.charCodeAt(0) - 64);
      state.modal = null;
      optimisticActive(Number(m[2]) - 1, c - 1);
      runCmd("cell.select", { sheet, row: Number(m[2]) - 1, col: c - 1 });
    }
  });

  // Backstage controls
  if (q("bs-search")) q("bs-search").oninput = (e) => { state.recentQuery = e.target.value; render(); q("bs-search").focus(); };
  document.querySelectorAll("[data-pin-path]").forEach((el) => el.onclick = () => runCmd("file.pin_recent", { path: el.dataset.pinPath }));
  document.querySelectorAll("[data-open-recent]").forEach((el) => el.onclick = () => { state.backstage = false; runCmd("file.open", { path: el.dataset.openRecent }); });
  document.querySelectorAll("[data-set-theme]").forEach((el) => el.onclick = () => runCmd("view.theme", { theme: el.dataset.setTheme }));
  document.querySelectorAll("[data-set-lang]").forEach((el) => el.onclick = () => runCmd("settings.language", { code: el.dataset.setLang }));
  // Live Options persistence (never resets when switching categories)
  document.querySelectorAll("[data-opt-field]").forEach((el) => {
    el.onchange = () => {
      const field = el.dataset.optField;
      let val;
      if (el.type === "checkbox") val = el.checked;
      else if (el.dataset.optType === "num") val = Math.round(Number(el.value) || 0);
      else if (el.dataset.optType === "float") val = Number(el.value) || 0.001;
      else val = el.value;
      runCmd("settings.save", { [field]: val }, { silent: true });
    };
  });
  document.querySelectorAll("[data-opt-ribbon]").forEach((el) => {
    el.onchange = () => {
      const cur = new Set(state.snap.settings.hiddenRibbonTabs || []);
      if (el.checked) cur.delete(el.dataset.optRibbon);
      else cur.add(el.dataset.optRibbon);
      runCmd("settings.save", { hiddenRibbonTabs: Array.from(cur) }, { silent: true });
    };
  });
  document.querySelectorAll("[data-opt-qat]").forEach((el) => {
    el.onchange = () => {
      const cur = new Set(state.snap.settings.hiddenQatItems || []);
      if (el.checked) cur.delete(el.dataset.optQat);
      else cur.add(el.dataset.optQat);
      runCmd("settings.save", { hiddenQatItems: Array.from(cur) }, { silent: true });
    };
  });
  if (q("btn-save-options")) q("btn-save-options").onclick = () => {
    const payload = {};
    document.querySelectorAll("[data-opt-field]").forEach((el) => {
      const field = el.dataset.optField;
      if (el.type === "checkbox") payload[field] = el.checked;
      else if (el.dataset.optType === "num") payload[field] = Math.round(Number(el.value) || 0);
      else if (el.dataset.optType === "float") payload[field] = Number(el.value) || 0.001;
      else payload[field] = el.value;
    });
    if (Object.keys(payload).length) {
      runCmd("settings.save", payload);
    } else {
      showToast(t("opt_saved"));
    }
    state.backstage = false;
    render();
  };
  if (q("btn-apply-print")) q("btn-apply-print").onclick = async () => {
    await runCmd("page.orientation", { value: q("pr-orient").value }, { silent: true });
    await runCmd("page.size", { value: q("pr-size").value }, { silent: true });
    await runCmd("page.margins", { value: q("pr-margins").value }, { silent: true });
    await runCmd("page.scale", { value: Number(q("pr-scale").value) }, { silent: true });
    await runCmd("insert.header_footer", { header: q("pr-header").value, footer: q("pr-footer").value });
    window.print();
  };

  bindFormatCellsEvents(q);

  // Classic Paste Special dialog
  document.querySelectorAll("input[name='ps-mode']").forEach((el) => el.onchange = () => { state.psDraft.mode = el.value; });
  document.querySelectorAll("input[name='ps-op']").forEach((el) => el.onchange = () => { state.psDraft.operation = el.value; });
  if (q("ps-skip-blanks")) q("ps-skip-blanks").onchange = (e) => { state.psDraft.skipBlanks = e.target.checked; };
  if (q("ps-transpose")) q("ps-transpose").onchange = (e) => { state.psDraft.transpose = e.target.checked; };
  if (q("btn-apply-ps")) q("btn-apply-ps").onclick = () => {
    const ps = { ...state.psDraft };
    state.modal = null;
    state.copyRange = null;
    runCmd("home.paste", ps);
  };

  bindDataValidationEvents(q);

  // Insert Function modal
  if (q("fn-search-inp")) q("fn-search-inp").oninput = (e) => { state.fnQuery = e.target.value; loadFunctions(); };
  document.querySelectorAll("[data-fn-cat]").forEach((el) => el.onclick = () => { state.fnCat = el.dataset.fnCat; loadFunctions(); });
  document.querySelectorAll("[data-fn-pick]").forEach((el) => el.onclick = () => { state.fnSelected = el.dataset.fnPick; render(); });
  if (q("btn-insert-fn")) q("btn-insert-fn").onclick = () => {
    const name = state.fnSelected;
    state.modal = null;
    runCmd("formulas.insert_fn", { formula: `=${name}()` });
  };

  // Command Search palette
  if (q("pal-inp")) q("pal-inp").oninput = (e) => { state.paletteQuery = e.target.value; render(); q("pal-inp").focus(); };
  document.querySelectorAll("[data-pal-cmd]").forEach((el) => el.onclick = () => { state.modal = null; runCmd(el.dataset.palCmd, {}); });

  // Find & Replace
  if (q("btn-find-go")) q("btn-find-go").onclick = async () => {
    state.findQuery = q("find-inp").value;
    state.findMatches = await invoke("find_in_workbook", { query: state.findQuery, caseSensitive: false });
    render();
  };
  if (q("btn-repl-one")) q("btn-repl-one").onclick = async () => {
    const res = await invoke("replace_in_workbook", { find: q("find-inp").value, replace: q("repl-inp").value, all: false });
    state.snap = res.snapshot; showToast(res.message); render();
  };
  if (q("btn-repl-all")) q("btn-repl-all").onclick = async () => {
    const res = await invoke("replace_in_workbook", { find: q("find-inp").value, replace: q("repl-inp").value, all: true });
    state.snap = res.snapshot; showToast(res.message); render();
  };

  // Comment / Link / Names / Goal Seek
  if (q("btn-save-comment")) q("btn-save-comment").onclick = () => { const t = q("comment-txt").value; state.modal = null; runCmd("review.comment_add", { text: t }); };
  if (q("btn-apply-textcols")) q("btn-apply-textcols").onclick = () => {
    const choice = q("textcols-delim") ? q("textcols-delim").value : "comma";
    const delimiter = { tab: "\t", comma: ",", semicolon: ";", space: " " }[choice] || ",";
    state.modal = null;
    runCmd("data.text_to_columns", { delimiter }, {});
  };
  if (q("btn-save-link")) q("btn-save-link").onclick = () => { const text = q("link-text").value, url = q("link-url").value; state.modal = null; runCmd("insert.link", { text, url }); };
  if (q("btn-add-name")) q("btn-add-name").onclick = () => runCmd("formulas.define_name", { name: q("nr-name").value, refersTo: q("nr-ref").value });
  if (q("btn-run-gs")) q("btn-run-gs").onclick = () => {
    const p = { targetCell: q("gs-target").value, targetValue: Number(q("gs-value").value), changingCell: q("gs-change").value };
    state.modal = null;
    runCmd("data.goal_seek", p);
  };

  // Pivot pane controls
  if (q("btn-rebuild-pivot")) q("btn-rebuild-pivot").onclick = () => {
    runCmd("insert.pivot", { rowField: q("pv-row-field").value, aggregation: q("pv-agg").value, valueFields: state.snap.pivot.valueFields });
  };
  document.querySelectorAll("[data-pv-remove]").forEach((el) => el.onclick = () => {
    const vf = state.snap.pivot.valueFields.filter((v) => v !== el.dataset.pvRemove);
    runCmd("data.pivot_config", { valueFields: vf });
  });
  document.querySelectorAll("[data-pv-toggle]").forEach((el) => {
    el.onchange = () => {
      const pv = state.snap.pivot;
      const field = el.dataset.pvToggle;
      const checked = [...document.querySelectorAll("[data-pv-toggle]")].filter((x) => x.checked).map((x) => x.dataset.pvToggle);
      let rowField = pv.rowField;
      let valueFields = (pv.valueFields || []).filter((v) => v !== field);
      if (el.checked) {
        if (field !== rowField && !valueFields.includes(field)) valueFields.push(field);
      } else if (field === rowField) {
        const candidates = checked.filter((f) => f !== field);
        if (candidates.length) {
          rowField = candidates[0];
          valueFields = valueFields.filter((v) => v !== rowField);
        } else {
          rowField = field;
        }
      }
      runCmd("data.pivot_config", { rowField, valueFields, aggregation: pv.aggregation });
    };
  });

  // Scroll sync + live virtualized row windowing
  const gs = q("grid-scroll"), thumb = q("h-scroll-thumb");
  if (gs) {
    if (state.gridScrollTop && gs.scrollTop !== state.gridScrollTop) gs.scrollTop = state.gridScrollTop;
    if (state.gridScrollLeft && gs.scrollLeft !== state.gridScrollLeft) gs.scrollLeft = state.gridScrollLeft;
    let scrollRaf = 0;
    const sync = () => {
      if (thumb) {
        const max = Math.max(1, gs.scrollWidth - gs.clientWidth);
        const pct = Math.min(1, gs.scrollLeft / max);
        thumb.style.left = `${pct * 68}%`;
      }
      state.gridScrollTop = gs.scrollTop;
      state.gridScrollLeft = gs.scrollLeft;
      const rulerTopMove = document.getElementById("ruler-top-inner");
      if (rulerTopMove) rulerTopMove.style.transform = `translateX(-${gs.scrollLeft}px)`;
      const rulerLeftMove = document.getElementById("ruler-left-inner");
      if (rulerLeftMove) rulerLeftMove.style.transform = `translateY(-${gs.scrollTop}px)`;
      if (!scrollRaf && state.virtualMeta && state.snap) {
        scrollRaf = requestAnimationFrame(() => {
          scrollRaf = 0;
          const s = state.snap;
          const vm = state.virtualMeta;
          const viewH = gs.clientHeight || 640;
          const viewW = gs.clientWidth || 1280;
          if (document.getElementById("grid-canvas")) {
            drawCanvasGrid();
            const rulerTopInner = document.getElementById("ruler-top-inner");
            const rulerLeftInner = document.getElementById("ruler-left-inner");
            if (rulerTopInner || rulerLeftInner) {
              const ticks = buildRulerTicksHtml(s, vm.totalTableW, vm.rowMetrics, vm.scale, gs.scrollLeft, gs.scrollTop, viewW, viewH);
              if (rulerTopInner) {
                rulerTopInner.innerHTML = ticks.top;
                rulerTopInner.style.transform = `translateX(-${gs.scrollLeft}px)`;
              }
              if (rulerLeftInner) {
                rulerLeftInner.innerHTML = ticks.left;
                rulerLeftInner.style.transform = `translateY(-${gs.scrollTop}px)`;
              }
            }
            const traceActive = s.traceMode && s.traceMode !== "none";
            const copyActive = !!(state.copyRange && state.copyRange.sheet === s.activeSheet);
            if (traceActive || copyActive) drawTraceArrows();
            return;
          }
          const rw = vm.rowMetrics
            ? vm.rowMetrics.rowWindow(gs.scrollTop, viewH, vm.overscanRows)
            : { rStart: Math.max(0, Math.floor(gs.scrollTop / vm.rowH) - vm.overscanRows), rEnd: Math.min(vm.numRows - 1, Math.ceil((gs.scrollTop + viewH) / vm.rowH) + vm.overscanRows) };
          const newStart = rw.rStart;
          const newEnd = rw.rEnd;
          const cw = computeColWindow(gs.scrollLeft, viewW, vm.colLeft, vm.colWArr, vm.numCols, vm.freezeCols, vm.overscanCols);
          const rowMoved = Math.abs(newStart - state.lastRStart) >= 2 || Math.abs(newEnd - state.lastREnd) >= 2;
          const colMoved = cw.cStart !== state.lastCStart || cw.cEnd !== state.lastCEnd;
          const hiddenRows = new Set(s.hiddenRows || []);
          const hiddenCols = new Set(s.hiddenCols || []);
          if (rowMoved || colMoved) {
            state.lastRStart = newStart;
            state.lastREnd = newEnd;
            state.lastCStart = cw.cStart;
            state.lastCEnd = cw.cEnd;
            if (colMoved) {
              const colgroupEl = document.getElementById("grid-colgroup");
              const theadEl = document.getElementById("grid-thead");
              if (colgroupEl) colgroupEl.innerHTML = buildGridColgroupHtml(s.settings.showHeadings, vm.freezeCols, vm.colWArr, cw.cStart, cw.cEnd, cw.leftSpacerW, cw.rightSpacerW, hiddenCols);
              if (theadEl) theadEl.innerHTML = buildGridTheadHtml(s, vm.freezeCols, vm.colWArr, cw.cStart, cw.cEnd, cw.leftSpacerW, cw.rightSpacerW, hiddenCols);
            }
            const tbodyEl = document.getElementById("grid-tbody");
            if (tbodyEl) {
              const map = cellMap();
              const hlRanges = extractFormulaRefRanges(activeFormulaHighlightText());
              tbodyEl.innerHTML = buildGridRowsHtml(s, map, hiddenRows, hiddenCols, vm.numRows, vm.numCols, newStart, newEnd, cw.cStart, cw.cEnd, vm.freezeCols, vm.colWArr, cw.leftSpacerW, cw.rightSpacerW, vm.scale, vm.rowMetrics, hlRanges);
            }
            const rulerTopInner = document.getElementById("ruler-top-inner");
            const rulerLeftInner = document.getElementById("ruler-left-inner");
            if (rulerTopInner || rulerLeftInner) {
              const ticks = buildRulerTicksHtml(s, vm.totalTableW, vm.rowMetrics, vm.scale, gs.scrollLeft, gs.scrollTop, viewW, viewH);
              if (rulerTopInner) {
                rulerTopInner.innerHTML = ticks.top;
                rulerTopInner.style.transform = `translateX(-${gs.scrollLeft}px)`;
              }
              if (rulerLeftInner) {
                rulerLeftInner.innerHTML = ticks.left;
                rulerLeftInner.style.transform = `translateY(-${gs.scrollTop}px)`;
              }
            }
          }
          const traceActive = s.traceMode && s.traceMode !== "none";
          const copyActive = !!(state.copyRange && state.copyRange.sheet === s.activeSheet);
          if (traceActive || copyActive) drawTraceArrows();
        });
      }
    };
    gs.onscroll = sync;
    if (thumb) {
      const max = Math.max(1, gs.scrollWidth - gs.clientWidth);
      thumb.style.left = `${Math.min(1, gs.scrollLeft / max) * 68}%`;
    }
  }

  bindChartEvents();

  // Draw freehand strokes
  const ov = q("draw-overlay");
  if (ov && ov.classList.contains("active")) {
    ov.onmousedown = (e) => {
      const rect = ov.getBoundingClientRect();
      const pts = [[e.clientX - rect.left, e.clientY - rect.top]];
      const line = document.createElementNS("http://www.w3.org/2000/svg", "polyline");
      line.setAttribute("fill", "none");
      line.setAttribute("stroke", state.snap.drawColor);
      line.setAttribute("stroke-width", state.snap.drawTool === "highlighter" ? "10" : "2.4");
      line.setAttribute("opacity", state.snap.drawTool === "highlighter" ? "0.35" : "0.95");
      ov.appendChild(line);
      const mv = (ev) => {
        pts.push([ev.clientX - rect.left, ev.clientY - rect.top]);
        line.setAttribute("points", pts.map((p) => `${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(" "));
      };
      const up = () => {
        window.removeEventListener("mousemove", mv);
        window.removeEventListener("mouseup", up);
        runCmd("draw.stroke_add", { points: pts, width: state.snap.drawTool === "highlighter" ? 10 : 2.4 }, { silent: true });
      };
      window.addEventListener("mousemove", mv);
      window.addEventListener("mouseup", up);
    };
  }

  // Expose hook for automated E2E verification
  window.__CG_APP__ = { state, runCmd, openXray, render, openFormatCellsModal, drawCanvasGrid, hitTestCanvas };
  drawCanvasGrid();
  drawTraceArrows();
}

export function bindGlobalListeners() {
  bindChartGlobalListeners();
  window.addEventListener("resize", () => scheduleCanvasDraw());

document.addEventListener("click", (e) => {
  if ((state.filterPop || state.ctxMenu || state.colorPop || state.borderPop || state.numFmtPop || state.freezePop || state.mergePop || state.pastePop || state.dvPop || state.sheetListOpen) &&
      !e.target.closest(".color-pop") &&
      !e.target.closest(".filter-pop") &&
      !e.target.closest(".flt-submenu") &&
      !e.target.closest(".paste-gallery-pop") &&
      !e.target.closest(".dv-dropdown") &&
      !e.target.closest("[data-dv-open]") &&
      !e.target.closest(".border-pop") &&
      !e.target.closest(".border-submenu") &&
      !e.target.closest(".numfmt-pop") &&
      !e.target.closest(".menu-pop") &&
      !e.target.closest(".ctx-wrap") &&
      !e.target.closest("[data-filter-col]") &&
      !e.target.closest("[data-open-color]") &&
      !e.target.closest("[data-open-border]") &&
      !e.target.closest("[data-open-numfmt]") &&
      !e.target.closest("[data-open-freeze]") &&
      !e.target.closest("[data-open-merge]") &&
      !e.target.closest("[data-open-paste]") &&
      !e.target.closest("#btn-sheet-list")) {
    closePopups();
    render();
  }
});

// Global keyboard shortcuts
window.addEventListener("keydown", async (e) => {
  if (e.isComposing || e.keyCode === 229) return;
  if (e.key === "Escape") {
    if (state.editing) { cancelInlineEdit(); return; }
    if (state.fnAc) { cancelFnAc(); return; }
    if (state.ctxMenu || state.colorPop || state.borderPop || state.borderSubmenu || state.numFmtPop || state.freezePop || state.mergePop || state.pastePop || state.dvPop || state.filterPop || state.sheetListOpen) { closePopups(); render(); return; }
    if (state.borderDrawMode) { state.borderDrawMode = null; state.borderDrawDrag = null; render(); return; }
    if (state.copyRange) { state.copyRange = null; drawTraceArrows(); return; }
    if (state.modal) { state.modal = null; render(); return; }
    if (state.backstage) { state.backstage = false; render(); return; }
  }
  const tag = (e.target && e.target.tagName) || "";
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
  if (state.backstage || state.modal) return;
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") { e.preventDefault(); state.modal = "palette"; state.commands = await invoke("list_commands"); render(); return; }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") { e.preventDefault(); state.modal = "find"; render(); return; }
  if ((e.ctrlKey || e.metaKey) && e.key === "1") { e.preventDefault(); openFormatCellsModal("Number"); return; }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
    e.preventDefault();
    runCmd("cell.select", { row: 0, col: 0, rowEnd: 31, colEnd: 15 }, { silent: true });
    return;
  }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") { e.preventDefault(); runCmd("file.save", {}); return; }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "o") { e.preventDefault(); runCmd("file.open", {}); return; }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") { e.preventDefault(); runCmd("home.undo", {}); return; }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "y") { e.preventDefault(); runCmd("home.redo", {}); return; }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "c") {
    e.preventDefault();
    state.copyRange = { sheet: state.snap.activeSheet, r0: state.snap.selR0, c0: state.snap.selC0, r1: state.snap.selR1, c1: state.snap.selC1 };
    const syncTsv = buildSelectionTsv();
    if (syncTsv) { state.lastCopyTsv = normalizeTsv(syncTsv); writeOsClipboard(syncTsv); }
    runCmd("home.copy", {});
    return;
  }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "x") {
    e.preventDefault();
    state.copyRange = { sheet: state.snap.activeSheet, r0: state.snap.selR0, c0: state.snap.selC0, r1: state.snap.selR1, c1: state.snap.selC1 };
    const syncTsv = buildSelectionTsv();
    if (syncTsv) { state.lastCopyTsv = normalizeTsv(syncTsv); writeOsClipboard(syncTsv); }
    runCmd("home.cut", {});
    return;
  }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "v") {
    e.preventDefault();
    state.copyRange = null;
    runCmd("home.paste", {});
    return;
  }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "b") { e.preventDefault(); runCmd("home.bold", {}); return; }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "i") { e.preventDefault(); runCmd("home.italic", {}); return; }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "u") { e.preventDefault(); runCmd("home.underline", {}); return; }
  if (e.key === "F2") {
    e.preventDefault();
    const ac = activeCell();
    if (ac && ac.spillOrigin) { showToast(t("spill_readonly", { origin: ac.spillOrigin })); return; }
    state.tabAnchorCol = null;
    state.editing = { row: state.snap.activeRow, col: state.snap.activeCol, text: ac ? ac.raw : "" };
    cancelFnAc();
    render();
    const ed = document.getElementById("inline-editor");
    if (ed) { ed.focus(); ed.setSelectionRange(ed.value.length, ed.value.length); updateRefHighlightsOnGrid(ed.value); }
    return;
  }
  if (e.key === "F9") { e.preventDefault(); openXray("trace"); return; }
  if (e.key === "Delete") { e.preventDefault(); runCmd("home.clear_contents", {}); return; }
  if (e.key === "Enter") {
    e.preventDefault();
    const nextRow = e.shiftKey ? Math.max(0, state.snap.activeRow - 1) : state.snap.activeRow + 1;
    const nextCol = e.shiftKey ? state.snap.activeCol : (state.tabAnchorCol != null ? state.tabAnchorCol : state.snap.activeCol);
    state.tabAnchorCol = null;
    optimisticActive(nextRow, nextCol);
    runCmd("cell.select", { row: nextRow, col: nextCol }, { silent: true });
    return;
  }
  if (e.key === "Tab") {
    e.preventDefault();
    if (state.tabAnchorCol == null) state.tabAnchorCol = state.snap.activeCol;
    const nextCol = e.shiftKey ? Math.max(0, state.snap.activeCol - 1) : state.snap.activeCol + 1;
    optimisticActive(state.snap.activeRow, nextCol);
    runCmd("cell.select", { row: state.snap.activeRow, col: nextCol }, { silent: true });
    return;
  }
  if (e.key === "Home") { e.preventDefault(); state.tabAnchorCol = null; const r = e.ctrlKey ? 0 : state.snap.activeRow; optimisticActive(r, 0); runCmd("cell.select", { row: r, col: 0 }, { silent: true }); return; }
  if (e.key === "End") { e.preventDefault(); state.tabAnchorCol = null; optimisticActive(state.snap.activeRow, 15); runCmd("cell.select", { row: state.snap.activeRow, col: 15 }, { silent: true }); return; }
  if (e.shiftKey && e.key === "ArrowDown") { e.preventDefault(); runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol, rowEnd: Math.min(31, state.snap.selR1 + 1), colEnd: state.snap.selC1 }, { silent: true }); return; }
  if (e.shiftKey && e.key === "ArrowUp") { e.preventDefault(); runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol, rowEnd: Math.max(0, state.snap.selR1 - 1), colEnd: state.snap.selC1 }, { silent: true }); return; }
  if (e.shiftKey && e.key === "ArrowRight") { e.preventDefault(); runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol, rowEnd: state.snap.selR1, colEnd: Math.min(15, state.snap.selC1 + 1) }, { silent: true }); return; }
  if (e.shiftKey && e.key === "ArrowLeft") { e.preventDefault(); runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol, rowEnd: state.snap.selR1, colEnd: Math.max(0, state.snap.selC1 - 1) }, { silent: true }); return; }
  if (e.key === "ArrowDown") { e.preventDefault(); state.tabAnchorCol = null; const r = state.snap.activeRow + 1, c = state.snap.activeCol; optimisticActive(r, c); runCmd("cell.select", { row: r, col: c }, { silent: true }); return; }
  if (e.key === "ArrowUp") { e.preventDefault(); state.tabAnchorCol = null; const r = Math.max(0, state.snap.activeRow - 1), c = state.snap.activeCol; optimisticActive(r, c); runCmd("cell.select", { row: r, col: c }, { silent: true }); return; }
  if (e.key === "ArrowRight") { e.preventDefault(); state.tabAnchorCol = null; const r = state.snap.activeRow, c = state.snap.activeCol + 1; optimisticActive(r, c); runCmd("cell.select", { row: r, col: c }, { silent: true }); return; }
  if (e.key === "ArrowLeft") { e.preventDefault(); state.tabAnchorCol = null; const r = state.snap.activeRow, c = Math.max(0, state.snap.activeCol - 1); optimisticActive(r, c); runCmd("cell.select", { row: r, col: c }, { silent: true }); return; }
  const altGraph = !!(e.getModifierState && e.getModifierState("AltGraph"));
  if (e.key.length === 1 && ((!e.ctrlKey && !e.metaKey && !e.altKey) || altGraph) && !e.metaKey) {
    e.preventDefault();
    if (state.editing) {
      // Focus was lost while editing: append the character to the same edit.
      state.editing.text = String(state.editing.text == null ? "" : state.editing.text) + e.key;
      if (state.snap) {
        state.snap.activeRow = state.editing.row;
        state.snap.activeCol = state.editing.col;
      }
      render();
      const ed = document.getElementById("inline-editor");
      if (ed) {
        ed.focus();
        ed.setSelectionRange(ed.value.length, ed.value.length);
        updateFnAutocomplete(ed, ed.value);
        updateRefHighlightsOnGrid(ed.value);
      }
      return;
    }
    const ac = activeCell();
    if (ac && ac.spillOrigin) { showToast(t("spill_readonly", { origin: ac.spillOrigin })); return; }
    state.tabAnchorCol = null;
    state.editing = { row: state.snap.activeRow, col: state.snap.activeCol, text: e.key };
    cancelFnAc();
    render();
    const ed = document.getElementById("inline-editor");
    if (ed) {
      ed.focus();
      ed.setSelectionRange(ed.value.length, ed.value.length);
      updateFnAutocomplete(ed, ed.value);
      updateRefHighlightsOnGrid(ed.value);
    }
  }
});

window.addEventListener("paste", (e) => {
  const tag = (e.target && e.target.tagName) || "";
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
  if (state.backstage || state.modal) return;
  const text = e.clipboardData && e.clipboardData.getData("text/plain");
  if (text != null && text !== "") {
    e.preventDefault();
    state.copyRange = null;
    runCmd("home.paste", { externalText: text });
  }
});
}
