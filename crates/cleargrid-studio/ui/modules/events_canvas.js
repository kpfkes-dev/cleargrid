// ClearGrid Studio — Canvas grid pointer, drag-selection, resize, fill-handle, and context-menu handlers
import { state, ui, t, showToast, closePopups } from "./state.js";
import { updateRefHighlightsOnGrid, cancelFnAc, isPointModeReady, insertOrReplacePointRef, clearPointRef } from "./formula.js";
import { optimisticActive, commitInlineEdit, runCmd } from "./bridge.js";
import { findDvRule, resolveDvItems } from "./data_validation.js";
import { scheduleCanvasDraw, hitTestCanvas, getGridGeometry, drawCanvasGrid } from "./canvas_grid.js";
import { MAX_EXCEL_ROWS, MAX_EXCEL_COLS } from "./canvas_geometry.js";

const render = () => ui.render();

function startAutoScroll(getState, onStep) {
  let rafId = 0;
  let lastEv = null;
  const stop = () => {
    if (rafId) {
      cancelAnimationFrame(rafId);
      rafId = 0;
    }
    lastEv = null;
  };
  const tick = () => {
    rafId = 0;
    if (!lastEv || !getState()) return;
    const scrollEl = document.getElementById("grid-scroll");
    const canvas = document.getElementById("grid-canvas");
    if (!scrollEl || !canvas || !state.snap) return;
    const rect = canvas.getBoundingClientRect();
    const g = getGridGeometry(state.snap);
    if (!g) return;
    const minX = rect.left + g.headW + g.frozenW;
    const maxX = rect.right;
    const minY = rect.top + g.theadH + g.frozenH;
    const maxY = rect.bottom;
    const pad = 18;
    let dx = 0, dy = 0;
    if (lastEv.clientX > maxX - pad) dx = Math.min(48, Math.max(8, Math.round((lastEv.clientX - (maxX - pad)) * 0.45)));
    else if (lastEv.clientX < minX + pad) dx = -Math.min(48, Math.max(8, Math.round(((minX + pad) - lastEv.clientX) * 0.45)));
    if (lastEv.clientY > maxY - pad) dy = Math.min(48, Math.max(8, Math.round((lastEv.clientY - (maxY - pad)) * 0.45)));
    else if (lastEv.clientY < minY + pad) dy = -Math.min(48, Math.max(8, Math.round(((minY + pad) - lastEv.clientY) * 0.45)));
    if (dx !== 0 || dy !== 0) {
      const prevL = scrollEl.scrollLeft;
      const prevT = scrollEl.scrollTop;
      scrollEl.scrollLeft = Math.max(0, prevL + dx);
      scrollEl.scrollTop = Math.max(0, prevT + dy);
      state.gridScrollLeft = scrollEl.scrollLeft;
      state.gridScrollTop = scrollEl.scrollTop;
      const cx = Math.max(minX + 2, Math.min(maxX - 2, lastEv.clientX));
      const cy = Math.max(minY + 2, Math.min(maxY - 2, lastEv.clientY));
      const hit = hitTestCanvas(cx, cy);
      if (hit && (hit.kind === "cell" || hit.kind === "filter_arrow" || hit.kind === "checkbox")) {
        onStep(hit);
      } else {
        drawCanvasGrid();
      }
      if (scrollEl.scrollLeft !== prevL || scrollEl.scrollTop !== prevT) {
        rafId = requestAnimationFrame(tick);
      }
    }
  };
  const update = (ev) => {
    lastEv = { clientX: ev.clientX, clientY: ev.clientY };
    if (!rafId && typeof requestAnimationFrame === "function") {
      rafId = requestAnimationFrame(tick);
    }
  };
  return { update, stop };
}

function sheetSelectionBounds() {
  const s = state.snap;
  let maxR = s ? (s.activeRow || 0) : 0;
  let maxC = s ? (s.activeCol || 0) : 0;
  const cells = (s && s.cells) || [];
  for (const cell of cells) {
    if (cell.row > maxR) maxR = cell.row;
    if (cell.col > maxC) maxC = cell.col;
  }
  return { maxR: Math.max(0, maxR), maxC: Math.max(0, maxC) };
}

export function bindCanvasGridHandlers(q) {
    const canvas = q("grid-canvas");
    if (!canvas || canvas.dataset.delegated === "1") return;
    canvas.dataset.delegated = "1";

    // Pointer capture safety: ensures drag/resize/selection never sticks if mouse leaves WebView2.
    let activePointerId = null;
    const releaseActivePointer = () => {
      if (activePointerId != null) {
        try {
          if (typeof canvas.releasePointerCapture === "function") {
            canvas.releasePointerCapture(activePointerId);
          }
        } catch (_) { /* pointer already released */ }
        activePointerId = null;
      }
    };
    const cleanupOnPointerLoss = () => {
      releaseActivePointer();
      if (state.colResizePreview || state.rowResizePreview || state.fillPreviewRange || state.draggingSel || state.borderDrawDrag) {
        window.dispatchEvent(new Event("mouseup"));
      }
    };
    canvas.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return;
      activePointerId = e.pointerId;
      try {
        if (typeof canvas.setPointerCapture === "function" && e.pointerId != null) {
          canvas.setPointerCapture(e.pointerId);
        }
      } catch (_) { /* unsupported or synthetic */ }
    });
    canvas.addEventListener("pointerup", releaseActivePointer);
    canvas.addEventListener("pointercancel", cleanupOnPointerLoss);
    canvas.addEventListener("lostpointercapture", cleanupOnPointerLoss);
    window.addEventListener("blur", cleanupOnPointerLoss);

    canvas.addEventListener("mousemove", (e) => {
      if (state.draggingSel || state.borderDrawDrag || state.fillPreviewRange || state.colResizePreview || state.rowResizePreview) return;
      const hit = hitTestCanvas(e.clientX, e.clientY);
      if (!hit) { canvas.style.cursor = ""; return; }
      if (hit.kind === "col_resize") canvas.style.cursor = "col-resize";
      else if (hit.kind === "row_resize") canvas.style.cursor = "row-resize";
      else if (hit.kind === "fill_handle") canvas.style.cursor = "crosshair";
      else if (hit.kind === "filter_arrow" || hit.kind === "dv_arrow" || hit.kind === "checkbox" || hit.kind === "corner") canvas.style.cursor = "pointer";
      else canvas.style.cursor = "";
    });

    canvas.addEventListener("mousedown", (e) => {
      if (e.button !== 0) return;
      const hadPopup = !!(
        state.ctxMenu || state.ctxPasteSub || state.filterPop || state.dvPop ||
        state.colorPop || state.borderPop || state.numFmtPop || state.freezePop ||
        state.mergePop || state.pastePop || state.sheetListOpen
      );
      if (hadPopup) {
        closePopups();
        if (typeof ui.syncOverlays === "function") ui.syncOverlays();
        else render();
      }
      const hit = hitTestCanvas(e.clientX, e.clientY);
      if (!hit) return;

      if (hit.kind === "corner") {
        e.stopPropagation();
        e.preventDefault();
        closePopups();
        const { maxR, maxC } = sheetSelectionBounds();
        state.suppressNextClick = true;
        optimisticActive(0, 0, maxR, maxC);
        runCmd("cell.select", { row: 0, col: 0, rowEnd: maxR, colEnd: maxC }, { silent: true });
        return;
      }

      if (hit.kind === "col_resize") {
        e.stopPropagation();
        e.preventDefault();
        const col = hit.col;
        const now = Date.now();
        if (state.lastColResizeClick.col === col && now - state.lastColResizeClick.ts < 350) {
          state.lastColResizeClick = { col: -1, ts: 0 };
          state.suppressNextClick = true;
          runCmd("home.autofit_col", { col });
          return;
        }
        state.lastColResizeClick = { col, ts: now };
        const s = state.snap;
        const cols = (s.selC1 > s.selC0 && col >= s.selC0 && col <= s.selC1)
          ? Array.from({ length: s.selC1 - s.selC0 + 1 }, (_, i) => s.selC0 + i)
          : [col];
        const startX = e.clientX;
        const scale = Math.max(0.05, (s.zoom || 100) / 100);
        const startW = (s.colWidths && s.colWidths[col]) || 92;
        let lastW = startW;
        const mv = (ev) => {
          lastW = Math.max(40, Math.min(480, Math.round(startW + (ev.clientX - startX) / scale)));
          state.colResizePreview = { col, cols, width: lastW };
          scheduleCanvasDraw();
        };
        const up = () => {
          window.removeEventListener("mousemove", mv);
          window.removeEventListener("mouseup", up);
          state.colResizePreview = null;
          if (lastW !== startW) {
            const payload = cols.length > 1 ? { col, cols, width: lastW } : { col, width: lastW };
            runCmd("home.set_col_width", payload, { silent: true });
          } else {
            scheduleCanvasDraw();
          }
        };
        window.addEventListener("mousemove", mv);
        window.addEventListener("mouseup", up);
        state.suppressNextClick = true;
        return;
      }

      if (hit.kind === "row_resize") {
        e.stopPropagation();
        e.preventDefault();
        const row = hit.row;
        const now = Date.now();
        if (state.lastRowResizeClick && state.lastRowResizeClick.row === row && now - state.lastRowResizeClick.ts < 350) {
          state.lastRowResizeClick = { row: -1, ts: 0 };
          state.suppressNextClick = true;
          runCmd("home.autofit_row", { row });
          return;
        }
        state.lastRowResizeClick = { row, ts: now };
        const s = state.snap;
        const rows = (s.selR1 > s.selR0 && row >= s.selR0 && row <= s.selR1)
          ? Array.from({ length: s.selR1 - s.selR0 + 1 }, (_, i) => s.selR0 + i)
          : [row];
        const startY = e.clientY;
        const scale = Math.max(0.05, (s.zoom || 100) / 100);
        const startH = (s.rowHeights && s.rowHeights[row]) || 20;
        let lastH = startH;
        const mv = (ev) => {
          lastH = Math.max(16, Math.min(160, Math.round(startH + (ev.clientY - startY) / scale)));
          state.rowResizePreview = { row, rows, height: lastH };
          scheduleCanvasDraw();
        };
        const up = () => {
          window.removeEventListener("mousemove", mv);
          window.removeEventListener("mouseup", up);
          state.rowResizePreview = null;
          if (lastH !== startH) {
            const payload = rows.length > 1 ? { row, rows, height: lastH } : { row, height: lastH };
            runCmd("home.set_row_height", payload, { silent: true });
          } else {
            scheduleCanvasDraw();
          }
        };
        window.addEventListener("mousemove", mv);
        window.addEventListener("mouseup", up);
        state.suppressNextClick = true;
        return;
      }

      if (hit.kind === "fill_handle") {
        e.stopPropagation();
        e.preventDefault();
        const sr0 = state.snap.selR0, sc0 = state.snap.selC0;
        const sr1 = state.snap.selR1, sc1 = state.snap.selC1;
        let tr0 = sr0, tc0 = sc0, tr1 = sr1, tc1 = sc1;
        state.fillPreviewRange = { r0: sr0, c0: sc0, r1: sr1, c1: sc1 };
        const applyFillHit = (ch) => {
          // Allow extending the fill in all four directions from the seed selection.
          tr0 = Math.min(sr0, ch.row);
          tr1 = Math.max(sr1, ch.row);
          tc0 = Math.min(sc0, ch.col);
          tc1 = Math.max(sc1, ch.col);
          state.fillPreviewRange = { r0: tr0, c0: tc0, r1: tr1, c1: tc1 };
          scheduleCanvasDraw();
        };
        const scroller = startAutoScroll(() => !!state.fillPreviewRange, applyFillHit);
        const mv = (ev) => {
          scroller.update(ev);
          const ch = hitTestCanvas(ev.clientX, ev.clientY);
          if (!ch || (ch.kind !== "cell" && ch.kind !== "filter_arrow" && ch.kind !== "checkbox")) return;
          applyFillHit(ch);
        };
        const up = () => {
          scroller.stop();
          window.removeEventListener("mousemove", mv);
          window.removeEventListener("mouseup", up);
          state.fillPreviewRange = null;
          if (tr0 < sr0 || tr1 > sr1 || tc0 < sc0 || tc1 > sc1) {
            runCmd("home.fill_series", { sr0, sc0, sr1, sc1, tr0, tc0, tr1, tc1 });
          } else {
            scheduleCanvasDraw();
          }
        };
        window.addEventListener("mousemove", mv);
        window.addEventListener("mouseup", up);
        state.suppressNextClick = true;
        return;
      }

      if (hit.kind === "filter_arrow") {
        e.stopPropagation();
        state.suppressNextClick = true;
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
        state.suppressNextClick = true;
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
        state.suppressNextClick = true;
        runCmd("cell.toggle_checkbox", { row: hit.row, col: hit.col });
        return;
      }

      if (hit.kind === "col_hdr") {
        const { maxR } = sheetSelectionBounds();
        closePopups();
        state.suppressNextClick = true;
        optimisticActive(0, hit.col, maxR, hit.col);
        runCmd("cell.select", { row: 0, col: hit.col, rowEnd: maxR, colEnd: hit.col }, { silent: true });
        return;
      }

      if (hit.kind === "row_hdr") {
        const { maxC } = sheetSelectionBounds();
        closePopups();
        state.suppressNextClick = true;
        optimisticActive(hit.row, 0, hit.row, maxC);
        runCmd("cell.select", { row: hit.row, col: 0, rowEnd: hit.row, colEnd: maxC }, { silent: true });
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
            state.suppressNextClick = true;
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
        state.suppressNextClick = true;
        return;
      }

      closePopups();
      if (e.shiftKey) {
        const sh = state.snap.activeSheet;
        const anchor = (state.selAnchor && state.selAnchor.sheet === sh)
          ? state.selAnchor
          : { sheet: sh, row: state.snap.activeRow, col: state.snap.activeCol };
        state.suppressNextClick = true;
        optimisticActive(anchor.row, anchor.col, r, c);
        runCmd("cell.select", { row: anchor.row, col: anchor.col, rowEnd: r, colEnd: c }, { silent: true });
        return;
      }

      // Point mode: clicking/dragging grid cells inserts or replaces the active formula ref token.
      if (!state.borderDrawMode && isPointModeReady()) {
        e.preventDefault();
        e.stopPropagation();
        state.suppressFxBlur = true;
        state.suppressNextClick = true;
        const pointSheet = state.snap.activeSheet;
        const anchorR = r, anchorC = c;
        let activePoint = true;
        insertOrReplacePointRef(anchorR, anchorC, anchorR, anchorC, pointSheet);
        const applyPointHit = (h2) => {
          insertOrReplacePointRef(anchorR, anchorC, h2.row, h2.col, pointSheet);
        };
        const scroller = startAutoScroll(() => activePoint, applyPointHit);
        const mvPoint = (ev) => {
          scroller.update(ev);
          const h2 = hitTestCanvas(ev.clientX, ev.clientY);
          if (!h2 || (h2.kind !== "cell" && h2.kind !== "filter_arrow" && h2.kind !== "checkbox")) return;
          applyPointHit(h2);
        };
        const upPoint = () => {
          activePoint = false;
          scroller.stop();
          window.removeEventListener("mousemove", mvPoint);
          window.removeEventListener("mouseup", upPoint);
          setTimeout(() => { state.suppressFxBlur = false; }, 0);
        };
        window.addEventListener("mousemove", mvPoint);
        window.addEventListener("mouseup", upPoint);
        return;
      }

      if (state.editing && (state.editing.row !== r || state.editing.col !== c)) {
        commitInlineEdit(null, false);
      }
      state.tabAnchorCol = null;
      state.draggingSel = { r0: r, c0: c, r1: r, c1: c };
      optimisticActive(r, c);
      scheduleCanvasDraw();
      const applySelHit = (h2) => {
        if (!state.draggingSel) return;
        if (state.draggingSel.r1 === h2.row && state.draggingSel.c1 === h2.col) return;
        state.draggingSel.r1 = h2.row;
        state.draggingSel.c1 = h2.col;
        scheduleCanvasDraw();
      };
      const scroller = startAutoScroll(() => !!state.draggingSel, applySelHit);
      const mvSel = (ev) => {
        if (!state.draggingSel) return;
        scroller.update(ev);
        const h2 = hitTestCanvas(ev.clientX, ev.clientY);
        if (!h2 || (h2.kind !== "cell" && h2.kind !== "filter_arrow" && h2.kind !== "checkbox")) return;
        applySelHit(h2);
      };
      const upSel = () => {
        scroller.stop();
        window.removeEventListener("mousemove", mvSel);
        window.removeEventListener("mouseup", upSel);
      };
      window.addEventListener("mousemove", mvSel);
      window.addEventListener("mouseup", upSel);
    });

    canvas.addEventListener("click", (e) => {
      if (state.suppressGridClick) {
        state.suppressGridClick = false;
        if (state.suppressGridClickTimer) {
          clearTimeout(state.suppressGridClickTimer);
          state.suppressGridClickTimer = null;
        }
        return;
      }
      if (state.suppressNextClick) { state.suppressNextClick = false; return; }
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
      state.inputMode = "edit";
      clearPointRef();
      state.editing = { sheet: state.snap.activeSheet, row: r, col: c, text: cell ? cell.raw : "", entryMode: "edit" };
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
      const selR0 = snap ? Math.min(snap.selR0, snap.selR1) : 0;
      const selR1 = snap ? Math.max(snap.selR0, snap.selR1) : -1;
      const selC0 = snap ? Math.min(snap.selC0, snap.selC1) : 0;
      const selC1 = snap ? Math.max(snap.selC0, snap.selC1) : -1;
      const insideSel = !!snap && r >= selR0 && r <= selR1 && c >= selC0 && c <= selC1;
      if (insideSel) {
        // Keep the current multi-cell selection intact for context-menu actions.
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
