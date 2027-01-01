// ClearGrid Studio — Event wiring orchestrator (delegates to events_menus, events_canvas, events_keyboard)
import { state, ui, t, closePopups, safeCssColor } from "./state.js";
import { activeFormulaHighlightText, highlightFormulaHtml, updateRefHighlightsOnGrid, currentFnAc, cancelFnAc, updateFnAutocomplete, renderFnAc, applyFnAutocomplete, cycleRefAbsMode, clearPointRef } from "./formula.js";
import { optimisticActive, trackPendingCommit, commitInlineEdit, cancelInlineEdit, runCmd, openXray } from "./bridge.js";
import { openFormatCellsModal } from "./format_cells.js";
import { buildRulerTicksHtml, drawTraceArrows } from "./grid.js";
import { drawCanvasGrid, scheduleCanvasDraw, hitTestCanvas, scrollCellIntoView } from "./canvas_grid.js";
import { MAX_EXCEL_ROWS, MAX_EXCEL_COLS } from "./canvas_geometry.js";
import { bindChartEvents, bindChartGlobalListeners } from "./charts.js";
import { bindMenusAndDialogs, openInputModal } from "./events_menus.js";
import { bindCanvasGridHandlers } from "./events_canvas.js";
import { bindGlobalKeyboard } from "./events_keyboard.js";

const render = () => ui.render();

export function bindFormulaBarOnce(q) {
  const fInp = q("formula-input");
  if (fInp && fInp.dataset.bound !== "1") {
    fInp.dataset.bound = "1";
    const fWrap = q("formula-hl-wrap");
    const fMirror = q("formula-hl-mirror");
    const syncFormulaHl = () => {
      const isFormula = String(fInp.value || "").startsWith("=");
      if (fWrap) fWrap.classList.toggle("hl-active", state.formulaFocused && isFormula);
      if (fMirror) fMirror.innerHTML = highlightFormulaHtml(fInp.value);
      updateRefHighlightsOnGrid(state.formulaFocused ? fInp.value : activeFormulaHighlightText());
    };
    const clearFormulaPending = (commit) => {
      const pend = state.formulaPending;
      state.formulaPending = null;
      if (commit && pend && pend.value !== pend.original) {
        const payload = { sheet: pend.sheet, row: pend.row, col: pend.col, value: pend.value };
        if (String(pend.value).includes("\n")) payload.wrap = true;
        trackPendingCommit((async () => {
          await runCmd("cell.set", payload);
        })());
      }
      return pend;
    };
    const flushFormulaPending = () => clearFormulaPending(true);
    // Called by bridge.runCmd() before any command so an active formula-bar
    // edit commits synchronously to the sheet/cell where it started.
    ui.flushPendingEdit = () => {
      if (state.formulaFocused && state.formulaCell) {
        const target = state.formulaCell;
        const value = fInp.value;
        const original = state.fxOriginal;
        state.formulaFocused = false;
        state.formulaCell = null;
        state.fxOriginal = null;
        state.inputMode = "ready";
        clearPointRef();
        cancelFnAc();
        state.formulaPending = { sheet: target.sheet, row: target.row, col: target.col, value, original };
      }
      flushFormulaPending();
    };
    const commitFormulaBar = (nav) => {
      clearFormulaPending(false);
      const target = state.formulaCell || { sheet: state.snap.activeSheet, row: state.snap.activeRow, col: state.snap.activeCol };
      const value = fInp.value;
      const sheet = target.sheet || state.snap.activeSheet;
      state.formulaCell = null;
      state.fxOriginal = null;
      state.formulaFocused = false;
      state.inputMode = "ready";
      clearPointRef();
      cancelFnAc();
      if (nav) { optimisticActive(nav.row, nav.col); scrollCellIntoView(nav.row, nav.col); }
      fInp.blur();
      const setPayload = { sheet, row: target.row, col: target.col, value };
      if (String(value).includes("\n")) setPayload.wrap = true;
      const p = (async () => {
        await runCmd("cell.set", setPayload);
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
      state.inputMode = "ready";
      clearPointRef();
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
        state.formulaCell = { sheet: edit.sheet || state.snap.activeSheet, row: edit.row, col: edit.col };
        state.fxOriginal = origCell ? origCell.raw : "";
        if (state.inputMode !== "point") state.inputMode = "edit";
        if (state.pointRefRange && state.pointRefRange.inputId === "inline-editor") {
          state.pointRefRange.inputId = "formula-input";
        }
        if (edEl) edEl.remove();
        fInp.value = txt;
        syncFormulaHl();
        updateFnAutocomplete(fInp, txt);
        updateRefHighlightsOnGrid(txt);
        return;
      }
      state.formulaFocused = true;
      state.formulaCell = { sheet: state.snap.activeSheet, row: state.snap.activeRow, col: state.snap.activeCol };
      state.fxOriginal = fInp.value;
      state.inputMode = "edit";
      clearPointRef();
      syncFormulaHl();
    };
    fInp.onblur = (e) => {
      if (state.suppressFxBlur) return;
      const rt = (e && e.relatedTarget) || null;
      const isFormulaVal = String(fInp.value || "").startsWith("=");
      if (rt && (rt.id === "fx-ok" || rt.id === "fx-cancel" || rt.closest?.(".fx-actions") || rt.id === "grid-canvas" || (isFormulaVal && (rt.dataset?.sheet || rt.id === "btn-sheet-prev" || rt.id === "btn-sheet-next")))) {
        return;
      }
      const target = state.formulaCell;
      if (!target) {
        state.formulaFocused = false;
        state.inputMode = "ready";
        clearPointRef();
        cancelFnAc();
        syncFormulaHl();
        return;
      }
      // Keep unfinished formula alive when clicking grid cells / fx controls / sheet tabs.
      if (isFormulaVal && state.inputMode === "point") {
        syncFormulaHl();
        return;
      }
      const value = fInp.value;
      const original = state.fxOriginal;
      state.formulaFocused = false;
      state.formulaCell = null;
      state.fxOriginal = null;
      state.inputMode = "ready";
      clearPointRef();
      cancelFnAc();
      // Commit synchronously to the sheet/cell captured at focus time.
      state.formulaPending = { sheet: target.sheet, row: target.row, col: target.col, value, original };
      flushFormulaPending();
      syncFormulaHl();
    };
    fInp.oninput = () => {
      clearPointRef();
      if (state.inputMode === "point") state.inputMode = "edit";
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
      if (e.key === "F2") {
        e.preventDefault();
        state.inputMode = state.inputMode === "edit" ? "enter" : "edit";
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
        commitFormulaBar({
          row: Math.min(MAX_EXCEL_ROWS - 1, Math.max(0, e.shiftKey ? target.row - 1 : target.row + 1)),
          col: target.col,
        });
      } else if (e.key === "Tab") {
        e.preventDefault();
        e.stopPropagation();
        commitFormulaBar({
          row: target.row,
          col: Math.min(MAX_EXCEL_COLS - 1, Math.max(0, e.shiftKey ? target.col - 1 : target.col + 1)),
        });
      } else if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        cancelFormulaBar();
      }
    };
    const guardFxBtn = (btn) => {
      if (!btn) return;
      btn.onmousedown = (e) => {
        e.preventDefault();
        state.suppressFxBlur = true;
        setTimeout(() => { state.suppressFxBlur = false; }, 0);
      };
    };
    if (q("fx-ok")) { guardFxBtn(q("fx-ok")); q("fx-ok").onclick = () => commitFormulaBar(null); }
    if (q("fx-cancel")) { guardFxBtn(q("fx-cancel")); q("fx-cancel").onclick = () => cancelFormulaBar(); }
    document.querySelectorAll(".fx-actions [data-open-modal='fn']").forEach(guardFxBtn);
  }
  const nbEl = q("name-box");
  if (nbEl && nbEl.dataset.bound !== "1") {
    nbEl.dataset.bound = "1";
    nbEl.onkeydown = (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      const nb = q("name-box");
      const m = nb.value.trim().match(/^([A-Za-z]+)(\d+)$/);
      if (m) {
        let c = 0;
        let overflow = false;
        for (const ch of m[1].toUpperCase()) {
          c = c * 26 + (ch.charCodeAt(0) - 64);
          if (c > MAX_EXCEL_COLS) { overflow = true; break; }
        }
        const rowNum = Number(m[2]);
        const row = rowNum - 1;
        const col = c - 1;
        if (!overflow && Number.isSafeInteger(row) && Number.isSafeInteger(col) && row >= 0 && row < MAX_EXCEL_ROWS && col >= 0 && col < MAX_EXCEL_COLS) {
          optimisticActive(row, col);
          scrollCellIntoView(row, col);
          runCmd("cell.select", { row, col }, { silent: true });
          return;
        }
      }
      if (state.snap && state.snap.activeAddr) nb.value = state.snap.activeAddr;
    }
    };
  }
}

export function bindScrollOnce(q) {
  const gs = q("grid-scroll");
  if (!gs || gs.dataset.scrollBound === "1") return;
  gs.dataset.scrollBound = "1";
  let scrollRaf = 0;
  const sync = () => {
    const thumb = q("h-scroll-thumb");
    if (thumb) {
      const max = Math.max(1, gs.scrollWidth - gs.clientWidth);
      const pct = Math.min(1, gs.scrollLeft / max);
      thumb.style.left = `${pct * 68}%`;
    }
    state.gridScrollTop = gs.scrollTop;
    state.gridScrollLeft = gs.scrollLeft;
    if (state.ctxMenu || state.ctxPasteSub || state.filterPop || state.dvPop) {
      closePopups();
      if (typeof ui.syncOverlays === "function") ui.syncOverlays();
      else render();
    }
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
        }
      });
    }
  };
  gs.onscroll = sync;
}

export function bindEvents(opts) {
  const q = (id) => document.getElementById(id);

  if (opts && opts.selectionOnly) {
    // Only rebind lightweight status-bar controls when selection delta updated status bar.
    const statusBar = q("cg-status");
    if (statusBar) {
      statusBar.querySelectorAll("[data-cmd]").forEach((el) => {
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
          await runCmd(cmd, payload);
        };
      });
      const zSlider = q("zoom-slider");
      if (zSlider) {
        const applyZoomPreview = (value) => {
          const z = Math.max(50, Math.min(200, Math.round(Number(value) || 100)));
          if (state.snap) state.snap.zoom = z;
          const lbl = q("zoom-value");
          if (lbl) lbl.textContent = `${z}%`;
          ui.scheduleCanvasDraw();
          return z;
        };
        zSlider.oninput = (e) => applyZoomPreview(e.target.value);
        zSlider.onchange = (e) => {
          const z = applyZoomPreview(e.target.value);
          runCmd("view.zoom", { value: z }, { silent: true });
        };
      }
    }
    return;
  }

  bindMenusAndDialogs(q);
  bindFormulaBarOnce(q);
  bindScrollOnce(q);
  bindCanvasGridHandlers(q);

  const ed = q("inline-editor");
  if (ed && ed.dataset.bound !== "1") {
    ed.dataset.bound = "1";
    const autoGrowEditor = () => {
      if (!ed) return;
      ed.style.height = "auto";
      const minH = Number(ed.dataset.minH) || 20;
      const maxH = Math.max(minH, (window.innerHeight || 720) - 180);
      ed.style.height = `${Math.min(maxH, Math.max(minH, ed.scrollHeight))}px`;
    };
    autoGrowEditor();
    ed.oninput = () => {
      if (state.editing) state.editing.text = ed.value;
      clearPointRef();
      if (state.inputMode === "point") state.inputMode = state.editing && state.editing.entryMode === "edit" ? "edit" : "enter";
      autoGrowEditor();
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
      if (e.key === "F2") {
        e.preventDefault();
        if (state.editing) {
          state.editing.entryMode = state.editing.entryMode === "edit" ? "enter" : "edit";
          state.inputMode = state.editing.entryMode;
        }
        return;
      }
      if (e.key === "Enter" && e.altKey) {
        e.preventDefault();
        const sPos = ed.selectionStart != null ? ed.selectionStart : ed.value.length;
        const ePos = ed.selectionEnd != null ? ed.selectionEnd : sPos;
        ed.value = ed.value.slice(0, sPos) + "\n" + ed.value.slice(ePos);
        ed.setSelectionRange(sPos + 1, sPos + 1);
        if (state.editing) {
          state.editing.text = ed.value;
          state.editing.wrap = true;
        }
        autoGrowEditor();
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
      const mode = edit.entryMode || state.inputMode || "edit";
      if (mode === "enter" && !e.ctrlKey && !e.metaKey && !e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown" || e.key === "ArrowLeft" || e.key === "ArrowRight")) {
        e.preventDefault();
        let nextRow = edit.row, nextCol = edit.col;
        if (e.key === "ArrowDown") nextRow = Math.min(MAX_EXCEL_ROWS - 1, edit.row + 1);
        else if (e.key === "ArrowUp") nextRow = Math.max(0, edit.row - 1);
        else if (e.key === "ArrowRight") nextCol = Math.min(MAX_EXCEL_COLS - 1, edit.col + 1);
        else if (e.key === "ArrowLeft") nextCol = Math.max(0, edit.col - 1);
        state.tabAnchorCol = null;
        scrollCellIntoView(nextRow, nextCol);
        commitInlineEdit({ row: nextRow, col: nextCol }, true);
        return;
      }
      if (e.key === "Enter") {
        e.preventDefault();
        const { row, col } = edit;
        const nextCol = e.shiftKey ? col : (state.tabAnchorCol != null ? state.tabAnchorCol : col);
        const nextRow = Math.min(MAX_EXCEL_ROWS - 1, Math.max(0, e.shiftKey ? row - 1 : row + 1));
        state.tabAnchorCol = null;
        scrollCellIntoView(nextRow, nextCol);
        commitInlineEdit({ row: nextRow, col: nextCol }, true);
      } else if (e.key === "Tab") {
        e.preventDefault();
        const { row, col } = edit;
        if (state.tabAnchorCol == null) state.tabAnchorCol = col;
        const nextCol = Math.min(MAX_EXCEL_COLS - 1, Math.max(0, e.shiftKey ? col - 1 : col + 1));
        scrollCellIntoView(row, nextCol);
        commitInlineEdit({ row, col: nextCol }, true);
      } else if (e.key === "Escape") {
        e.preventDefault();
        cancelInlineEdit();
      }
    };
    ed.onblur = (e) => {
      if (state.suppressFxBlur) return;
      const edit = state.editing;
      if (!edit) return;
      const rt = (e && e.relatedTarget) || document.activeElement;
      if (rt && (rt.id === "formula-input" || rt.id === "inline-editor" || rt.id === "fx-ok" || rt.id === "fx-cancel" || rt.id === "grid-canvas")) return;
      if (state.inputMode === "point" && String(ed.value || "").startsWith("=")) return;
      commitInlineEdit(null, false);
      cancelFnAc();
    };
  }

  // Sheet tabs (preserve point-mode formula when clicking sheet tabs)
  document.querySelectorAll("[data-sheet]").forEach((el) => {
    el.onmousedown = (e) => {
      if (state.editing || state.formulaFocused) {
        const val = (state.editing && document.getElementById("inline-editor")?.value) ||
          (state.formulaFocused && document.getElementById("formula-input")?.value) || "";
        if (String(val).startsWith("=")) {
          e.preventDefault();
          state.suppressFxBlur = true;
          setTimeout(() => { state.suppressFxBlur = false; }, 0);
        }
      }
    };
    el.onclick = () => { state.sheetListOpen = false; runCmd("sheet.select", { name: el.dataset.sheet }, { silent: true }); };
    el.ondblclick = () => {
      openInputModal({
        kind: "sheet_rename",
        title: t("rename_prompt"),
        label: t("rename_prompt"),
        value: el.dataset.sheet,
        sheet: el.dataset.sheet,
      });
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

  // Sync scroll thumb position without tearing down persistent scroll listener
  const gs = q("grid-scroll"), thumb = q("h-scroll-thumb");
  if (gs && thumb) {
    const max = Math.max(1, gs.scrollWidth - gs.clientWidth);
    thumb.style.left = `${Math.min(1, gs.scrollLeft / max) * 68}%`;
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
      line.setAttribute("stroke", safeCssColor(state.snap.drawColor) || "#0F7643");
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
  window.__CG_APP__ = { state, runCmd, openXray, render, openFormatCellsModal, drawCanvasGrid, hitTestCanvas, scrollCellIntoView, drawTraceArrows };
  drawCanvasGrid();
  drawTraceArrows();
}

export function bindGlobalListeners() {
  bindChartGlobalListeners();
  window.addEventListener("resize", () => {
    scheduleCanvasDraw();
    drawTraceArrows();
  });

document.addEventListener("click", (e) => {
  if ((state.filterPop || state.ctxMenu || state.ctxPasteSub || state.colorPop || state.borderPop || state.numFmtPop || state.freezePop || state.mergePop || state.pastePop || state.dvPop || state.sheetListOpen) &&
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

  bindGlobalKeyboard();

window.addEventListener("paste", (e) => {
  const tag = (e.target && e.target.tagName) || "";
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || !!(e.target && e.target.isContentEditable)) return;
  if (state.backstage || state.modal) return;
  const text = e.clipboardData && e.clipboardData.getData("text/plain");
  if (text != null && text !== "") {
    e.preventDefault();
    state.copyRange = null;
    state.cutMode = false;
    runCmd("home.paste", { externalText: text });
  }
});
}
