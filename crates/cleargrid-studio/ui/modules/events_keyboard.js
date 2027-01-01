// ClearGrid Studio — Global keyboard shortcuts and grid navigation
import { state, invoke, ui, t, showToast, closePopups, activeCell } from "./state.js";
import { updateRefHighlightsOnGrid, cancelFnAc, updateFnAutocomplete } from "./formula.js";
import { optimisticActive, cancelInlineEdit, buildSelectionTsv, normalizeTsv, writeOsClipboard, runCmd, openXray } from "./bridge.js";
import { openFormatCellsModal } from "./format_cells.js";
import { drawTraceArrows } from "./grid.js";
import { scrollCellIntoView, getGridGeometry } from "./canvas_grid.js";
import { MAX_EXCEL_ROWS, MAX_EXCEL_COLS } from "./canvas_geometry.js";

const render = () => ui.render();

function getHiddenSet(list) {
  return new Set(Array.isArray(list) ? list : []);
}

function getMergeAt(row, col) {
  const g = state.snap ? getGridGeometry(state.snap) : null;
  return g ? g.mergeMap.get(`${row}:${col}`) || null : null;
}

function nextVisibleRow(startRow, delta, colHint) {
  const hidden = getHiddenSet(state.snap && state.snap.hiddenRows);
  const maxR = MAX_EXCEL_ROWS - 1;
  const c = colHint != null ? colHint : (state.snap ? state.snap.activeCol : 0);
  let r = startRow;
  const startMerge = getMergeAt(startRow, c);
  if (startMerge) {
    r = delta > 0 ? startMerge.r1 + delta : startMerge.r0 + delta;
  } else {
    r = startRow + delta;
  }
  while (r >= 0 && r <= maxR && hidden.has(r)) r += delta;
  if (r < 0 || r > maxR) return Math.max(0, Math.min(maxR, startRow));
  const destMerge = getMergeAt(r, c);
  if (destMerge) return destMerge.r0;
  return r;
}

function nextVisibleCol(startCol, delta, rowHint) {
  const hidden = getHiddenSet(state.snap && state.snap.hiddenCols);
  const maxC = MAX_EXCEL_COLS - 1;
  const r = rowHint != null ? rowHint : (state.snap ? state.snap.activeRow : 0);
  let c = startCol;
  const startMerge = getMergeAt(r, startCol);
  if (startMerge) {
    c = delta > 0 ? startMerge.c1 + delta : startMerge.c0 + delta;
  } else {
    c = startCol + delta;
  }
  while (c >= 0 && c <= maxC && hidden.has(c)) c += delta;
  if (c < 0 || c > maxC) return Math.max(0, Math.min(maxC, startCol));
  const destMerge = getMergeAt(r, c);
  if (destMerge) return destMerge.c0;
  return c;
}

function isPopulatedAt(r, c) {
  const cells = (state.snap && state.snap.cells) || [];
  for (let i = 0; i < cells.length; i++) {
    const cell = cells[i];
    if (cell.row === r && cell.col === c) {
      return String(cell.raw == null ? "" : cell.raw) !== "" || String(cell.display == null ? "" : cell.display) !== "";
    }
  }
  return false;
}

function jumpEdge(startR, startC, dr, dc) {
  const maxR = MAX_EXCEL_ROWS - 1;
  const maxC = MAX_EXCEL_COLS - 1;
  const bounds = usedSheetBounds();
  const limitR = dr > 0 ? Math.max(bounds.maxR, startR) : 0;
  const limitC = dc > 0 ? Math.max(bounds.maxC, startC) : 0;
  const step = (r, c) => dr !== 0
    ? { r: nextVisibleRow(r, dr, c), c }
    : { r, c: nextVisibleCol(c, dc, r) };
  const first = step(startR, startC);
  if (first.r === startR && first.c === startC) return first;
  const curFilled = isPopulatedAt(startR, startC);
  const nextFilled = isPopulatedAt(first.r, first.c);
  if (curFilled && nextFilled) {
    let cur = first;
    while (true) {
      const nxt = step(cur.r, cur.c);
      if (nxt.r === cur.r && nxt.c === cur.c) return cur;
      if (!isPopulatedAt(nxt.r, nxt.c)) return cur;
      cur = nxt;
    }
  }
  let cur = first;
  while (!isPopulatedAt(cur.r, cur.c)) {
    if (dr > 0 && cur.r >= limitR) return { r: limitR === maxR ? maxR : Math.min(maxR, bounds.maxR), c: cur.c };
    if (dr < 0 && cur.r <= 0) return { r: 0, c: cur.c };
    if (dc > 0 && cur.c >= limitC) return { r: cur.r, c: limitC === maxC ? maxC : Math.min(maxC, bounds.maxC) };
    if (dc < 0 && cur.c <= 0) return { r: cur.r, c: 0 };
    const nxt = step(cur.r, cur.c);
    if (nxt.r === cur.r && nxt.c === cur.c) return cur;
    cur = nxt;
  }
  return cur;
}

function pageRowDelta(dir) {
  const gs = document.getElementById("grid-scroll");
  const g = state.snap ? getGridGeometry(state.snap) : null;
  if (!gs || !g) return dir * 20;
  const visH = Math.max(40, (gs.clientHeight || 640) - g.theadH - g.frozenH);
  const step = Math.max(1, Math.floor(visH / Math.max(12, g.rowMetrics.baseH)));
  return dir * step;
}

function formatNowDate() {
  const d = new Date();
  const p = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

function formatNowTime() {
  const d = new Date();
  const p = (n) => String(n).padStart(2, "0");
  return `${p(d.getHours())}:${p(d.getMinutes())}`;
}

function usedSheetBounds() {
  const cells = (state.snap && state.snap.cells) || [];
  let maxR = state.snap ? (state.snap.activeRow || 0) : 0;
  let maxC = state.snap ? (state.snap.activeCol || 0) : 0;
  for (let i = 0; i < cells.length; i++) {
    const cell = cells[i];
    if (cell.row > maxR) maxR = cell.row;
    if (cell.col > maxC) maxC = cell.col;
  }
  return {
    maxR: Math.min(MAX_EXCEL_ROWS - 1, Math.max(0, maxR)),
    maxC: Math.min(MAX_EXCEL_COLS - 1, Math.max(0, maxC)),
  };
}

export function bindGlobalKeyboard() {
  // Global keyboard shortcuts
  window.addEventListener("keydown", async (e) => {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === "Escape") {
      if (state.editing) { cancelInlineEdit(); return; }
      if (state.fnAc) { cancelFnAc(); return; }
      if (state.ctxMenu || state.ctxPasteSub || state.colorPop || state.borderPop || state.borderSubmenu || state.numFmtPop || state.freezePop || state.mergePop || state.pastePop || state.dvPop || state.filterPop || state.sheetListOpen) { closePopups(); render(); return; }
      if (state.borderDrawMode) { state.borderDrawMode = null; state.borderDrawDrag = null; render(); return; }
      if (state.copyRange || state.cutMode) {
        const wasCut = !!state.cutMode;
        state.copyRange = null;
        state.cutMode = false;
        if (wasCut) runCmd("home.cancel_cut", {}, { silent: true });
        drawTraceArrows();
        return;
      }
      if (state.modal) { state.modal = null; state.unsavedConfirm = null; state.inputPrompt = null; render(); return; }
      if (state.backstage) { state.backstage = false; render(); return; }
    }
    const tag = (e.target && e.target.tagName) || "";
    const inField = tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || !!(e.target && e.target.isContentEditable);
    if (!inField && (state.backstage || state.modal)) return;
    const mod = e.ctrlKey || e.metaKey;
    const keyLower = String(e.key || "").toLowerCase();
    // Command palette shortcut stays global.
    if (mod && keyLower === "k") { e.preventDefault(); state.modal = "palette"; state.commands = await invoke("list_commands"); render(); return; }
    // Never intercept app/grid shortcuts while a modal or Backstage is open.
    if (state.backstage || state.modal) return;
    if (mod && keyLower === "f") { e.preventDefault(); state.modal = "find"; render(); return; }
    if (mod && keyLower === "h") { e.preventDefault(); state.modal = "find"; render(); const ri = document.getElementById("repl-inp"); if (ri) ri.focus(); return; }
    if (mod && e.key === "1") { e.preventDefault(); openFormatCellsModal("Number"); return; }
    if (mod && keyLower === "s") { e.preventDefault(); runCmd("file.save", {}); return; }
    if (mod && keyLower === "o") { e.preventDefault(); runCmd("file.open", {}); return; }
    // Leave native text editing shortcuts (Ctrl+A/Z/Y/X/C/V/B/I/U) inside inputs.
    if (inField) return;
    if (mod && keyLower === "b") { e.preventDefault(); runCmd("home.bold", {}); return; }
    if (mod && keyLower === "i") { e.preventDefault(); runCmd("home.italic", {}); return; }
    if (mod && keyLower === "u") { e.preventDefault(); runCmd("home.underline", {}); return; }
    if (mod && keyLower === "a") {
      e.preventDefault();
      const { maxR, maxC } = usedSheetBounds();
      optimisticActive(0, 0, maxR, maxC);
      runCmd("cell.select", { row: 0, col: 0, rowEnd: maxR, colEnd: maxC }, { silent: true });
      return;
    }
    if (mod && keyLower === "z") {
      e.preventDefault();
      runCmd(e.shiftKey ? "home.redo" : "home.undo", {});
      return;
    }
    if (mod && keyLower === "y") { e.preventDefault(); runCmd("home.redo", {}); return; }
    if (mod && keyLower === "d") { e.preventDefault(); runCmd("home.fill_down", {}); return; }
    if (mod && keyLower === "r") { e.preventDefault(); runCmd("home.fill_right", {}); return; }
    if (e.altKey && !mod && (e.key === "=" || e.code === "Equal")) { e.preventDefault(); runCmd("home.autosum", { func: "SUM" }); return; }
    if (mod && (e.code === "Backquote" || e.key === "~" || e.key === "`")) { e.preventDefault(); runCmd("formulas.show_formulas", {}); return; }
    if (mod && (e.code === "Semicolon" || e.key === ";" || e.key === ":")) {
      e.preventDefault();
      const s = state.snap;
      const val = e.shiftKey ? formatNowTime() : formatNowDate();
      runCmd("cell.set", { sheet: s.activeSheet, row: s.activeRow, col: s.activeCol, value: val });
      return;
    }
    if (e.key === " " && mod && !e.shiftKey) {
      e.preventDefault();
      const s = state.snap;
      const { maxR } = usedSheetBounds();
      optimisticActive(0, s.selC0, maxR, s.selC1, s.activeRow, s.activeCol);
      runCmd("cell.select", { row: 0, col: s.selC0, rowEnd: maxR, colEnd: s.selC1, activeRow: s.activeRow, activeCol: s.activeCol }, { silent: true });
      return;
    }
    if (e.key === " " && e.shiftKey && !mod) {
      e.preventDefault();
      const s = state.snap;
      const { maxC } = usedSheetBounds();
      optimisticActive(s.selR0, 0, s.selR1, maxC, s.activeRow, s.activeCol);
      runCmd("cell.select", { row: s.selR0, col: 0, rowEnd: s.selR1, colEnd: maxC, activeRow: s.activeRow, activeCol: s.activeCol }, { silent: true });
      return;
    }
    if (mod && keyLower === "c") {
      e.preventDefault();
      state.cutMode = false;
      state.copyRange = { sheet: state.snap.activeSheet, r0: state.snap.selR0, c0: state.snap.selC0, r1: state.snap.selR1, c1: state.snap.selC1 };
      const syncTsv = buildSelectionTsv();
      if (syncTsv) { state.lastCopyTsv = normalizeTsv(syncTsv); writeOsClipboard(syncTsv); }
      runCmd("home.copy", {});
      return;
    }
    if (mod && keyLower === "x") {
      e.preventDefault();
      state.cutMode = true;
      state.copyRange = { sheet: state.snap.activeSheet, r0: state.snap.selR0, c0: state.snap.selC0, r1: state.snap.selR1, c1: state.snap.selC1 };
      const syncTsv = buildSelectionTsv();
      if (syncTsv) { state.lastCopyTsv = normalizeTsv(syncTsv); writeOsClipboard(syncTsv); }
      runCmd("home.cut", {});
      return;
    }
    if (mod && keyLower === "v") {
      e.preventDefault();
      state.copyRange = null;
      state.cutMode = false;
      runCmd("home.paste", {});
      return;
    }
    if (e.key === "F2") {
      e.preventDefault();
      const ac = activeCell();
      if (ac && ac.spillOrigin) { showToast(t("spill_readonly", { origin: ac.spillOrigin })); return; }
      state.tabAnchorCol = null;
      state.inputMode = "edit";
      state.editing = { sheet: state.snap.activeSheet, row: state.snap.activeRow, col: state.snap.activeCol, text: ac ? ac.raw : "", entryMode: "edit" };
      cancelFnAc();
      render();
      const ed = document.getElementById("inline-editor");
      if (ed) { ed.focus(); ed.setSelectionRange(ed.value.length, ed.value.length); updateRefHighlightsOnGrid(ed.value); }
      return;
    }
    if (e.key === "F9") { e.preventDefault(); openXray("trace"); return; }
    if (e.key === "Delete") { e.preventDefault(); runCmd("home.clear_contents", {}); return; }
    if (e.key === "PageDown" || e.key === "PageUp") {
      e.preventDefault();
      const s = state.snap;
      const dir = e.key === "PageDown" ? 1 : -1;
      const delta = pageRowDelta(dir);
      const hidden = getHiddenSet(s && s.hiddenRows);
      if (e.shiftKey) {
        const sh = s.activeSheet;
        const anchor = (state.selAnchor && state.selAnchor.sheet === sh)
          ? state.selAnchor
          : { sheet: sh, row: s.activeRow, col: s.activeCol };
        const focus = (state.selFocus && state.selFocus.sheet === sh)
          ? state.selFocus
          : { sheet: sh, row: anchor.row === s.selR0 ? s.selR1 : s.selR0, col: anchor.col === s.selC0 ? s.selC1 : s.selC0 };
        let nextR = Math.max(0, Math.min(MAX_EXCEL_ROWS - 1, focus.row + delta));
        if (hidden.has(nextR)) nextR = nextVisibleRow(nextR, dir, focus.col);
        optimisticActive(anchor.row, anchor.col, nextR, focus.col);
        scrollCellIntoView(nextR, focus.col);
        runCmd("cell.select", { row: anchor.row, col: anchor.col, rowEnd: nextR, colEnd: focus.col }, { silent: true });
      } else {
        state.tabAnchorCol = null;
        let nextR = Math.max(0, Math.min(MAX_EXCEL_ROWS - 1, s.activeRow + delta));
        if (hidden.has(nextR)) nextR = nextVisibleRow(nextR, dir, s.activeCol);
        optimisticActive(nextR, s.activeCol);
        scrollCellIntoView(nextR, s.activeCol);
        runCmd("cell.select", { row: nextR, col: s.activeCol }, { silent: true });
      }
      return;
    }
    if (e.key === "Enter") {
      e.preventDefault();
      const s = state.snap;
      if (s.selR1 > s.selR0 || s.selC1 > s.selC0) {
        let nr = s.activeRow, nc = s.activeCol;
        if (!e.shiftKey) {
          nr = nextVisibleRow(nr, 1, nc);
          if (nr > s.selR1 || nr === s.activeRow) { nr = s.selR0; nc = nc + 1 > s.selC1 ? s.selC0 : nc + 1; }
        } else {
          nr = nextVisibleRow(nr, -1, nc);
          if (nr < s.selR0 || nr === s.activeRow) { nr = s.selR1; nc = nc - 1 < s.selC0 ? s.selC1 : nc - 1; }
        }
        optimisticActive(s.selR0, s.selC0, s.selR1, s.selC1, nr, nc);
        scrollCellIntoView(nr, nc);
        runCmd("cell.select", { row: s.selR0, col: s.selC0, rowEnd: s.selR1, colEnd: s.selC1, activeRow: nr, activeCol: nc }, { silent: true });
        return;
      }
      const nextRow = e.shiftKey
        ? nextVisibleRow(s.activeRow, -1)
        : nextVisibleRow(s.activeRow, 1);
      const nextCol = e.shiftKey ? s.activeCol : (state.tabAnchorCol != null ? state.tabAnchorCol : s.activeCol);
      state.tabAnchorCol = null;
      optimisticActive(nextRow, nextCol);
      scrollCellIntoView(nextRow, nextCol);
      runCmd("cell.select", { row: nextRow, col: nextCol }, { silent: true });
      return;
    }
    if (e.key === "Tab") {
      e.preventDefault();
      const s = state.snap;
      if (s.selR1 > s.selR0 || s.selC1 > s.selC0) {
        let nr = s.activeRow, nc = s.activeCol;
        if (!e.shiftKey) {
          nc = nextVisibleCol(nc, 1, nr);
          if (nc > s.selC1 || nc === s.activeCol) { nc = s.selC0; nr = nr + 1 > s.selR1 ? s.selR0 : nr + 1; }
        } else {
          nc = nextVisibleCol(nc, -1, nr);
          if (nc < s.selC0 || nc === s.activeCol) { nc = s.selC1; nr = nr - 1 < s.selR0 ? s.selR1 : nr - 1; }
        }
        optimisticActive(s.selR0, s.selC0, s.selR1, s.selC1, nr, nc);
        scrollCellIntoView(nr, nc);
        runCmd("cell.select", { row: s.selR0, col: s.selC0, rowEnd: s.selR1, colEnd: s.selC1, activeRow: nr, activeCol: nc }, { silent: true });
        return;
      }
      if (state.tabAnchorCol == null) state.tabAnchorCol = s.activeCol;
      const nextCol = e.shiftKey
        ? nextVisibleCol(s.activeCol, -1)
        : nextVisibleCol(s.activeCol, 1);
      optimisticActive(s.activeRow, nextCol);
      scrollCellIntoView(s.activeRow, nextCol);
      runCmd("cell.select", { row: s.activeRow, col: nextCol }, { silent: true });
      return;
    }
    if (e.key === "Home") {
      e.preventDefault();
      state.tabAnchorCol = null;
      const r = e.ctrlKey ? nextVisibleRow(-1, 1) : state.snap.activeRow;
      const c = nextVisibleCol(-1, 1);
      optimisticActive(r, c);
      scrollCellIntoView(r, c);
      runCmd("cell.select", { row: r, col: c }, { silent: true });
      return;
    }
    if (e.key === "End") {
      e.preventDefault();
      state.tabAnchorCol = null;
      const { maxC } = usedSheetBounds();
      const targetC = getHiddenSet(state.snap && state.snap.hiddenCols).has(maxC) ? nextVisibleCol(maxC, -1) : maxC;
      optimisticActive(state.snap.activeRow, targetC);
      scrollCellIntoView(state.snap.activeRow, targetC);
      runCmd("cell.select", { row: state.snap.activeRow, col: targetC }, { silent: true });
      return;
    }
    if (mod && (e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "ArrowRight" || e.key === "ArrowLeft")) {
      e.preventDefault();
      const s = state.snap;
      const dr = e.key === "ArrowDown" ? 1 : (e.key === "ArrowUp" ? -1 : 0);
      const dc = e.key === "ArrowRight" ? 1 : (e.key === "ArrowLeft" ? -1 : 0);
      if (e.shiftKey) {
        const sh = s.activeSheet;
        const anchor = (state.selAnchor && state.selAnchor.sheet === sh)
          ? state.selAnchor
          : { sheet: sh, row: s.activeRow, col: s.activeCol };
        const focus = (state.selFocus && state.selFocus.sheet === sh)
          ? state.selFocus
          : { sheet: sh, row: anchor.row === s.selR0 ? s.selR1 : s.selR0, col: anchor.col === s.selC0 ? s.selC1 : s.selC0 };
        const dest = jumpEdge(focus.row, focus.col, dr, dc);
        optimisticActive(anchor.row, anchor.col, dest.r, dest.c);
        scrollCellIntoView(dest.r, dest.c);
        runCmd("cell.select", { row: anchor.row, col: anchor.col, rowEnd: dest.r, colEnd: dest.c }, { silent: true });
      } else {
        state.tabAnchorCol = null;
        const dest = jumpEdge(s.activeRow, s.activeCol, dr, dc);
        optimisticActive(dest.r, dest.c);
        scrollCellIntoView(dest.r, dest.c);
        runCmd("cell.select", { row: dest.r, col: dest.c }, { silent: true });
      }
      return;
    }
    if (e.shiftKey && (e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "ArrowRight" || e.key === "ArrowLeft")) {
      e.preventDefault();
      const s = state.snap;
      const sh = s.activeSheet;
      const anchor = (state.selAnchor && state.selAnchor.sheet === sh)
        ? state.selAnchor
        : { sheet: sh, row: s.activeRow, col: s.activeCol };
      const focus = (state.selFocus && state.selFocus.sheet === sh)
        ? state.selFocus
        : {
            sheet: sh,
            row: anchor.row === s.selR0 ? s.selR1 : s.selR0,
            col: anchor.col === s.selC0 ? s.selC1 : s.selC0,
          };
      let nextR = focus.row;
      let nextC = focus.col;
      if (e.key === "ArrowDown") nextR = nextVisibleRow(focus.row, 1, focus.col);
      else if (e.key === "ArrowUp") nextR = nextVisibleRow(focus.row, -1, focus.col);
      else if (e.key === "ArrowRight") nextC = nextVisibleCol(focus.col, 1, focus.row);
      else if (e.key === "ArrowLeft") nextC = nextVisibleCol(focus.col, -1, focus.row);
      optimisticActive(anchor.row, anchor.col, nextR, nextC);
      scrollCellIntoView(nextR, nextC);
      runCmd("cell.select", { row: anchor.row, col: anchor.col, rowEnd: nextR, colEnd: nextC }, { silent: true });
      return;
    }
    if (e.key === "ArrowDown") { e.preventDefault(); state.tabAnchorCol = null; const r = nextVisibleRow(state.snap.activeRow, 1), c = state.snap.activeCol; optimisticActive(r, c); scrollCellIntoView(r, c); runCmd("cell.select", { row: r, col: c }, { silent: true }); return; }
    if (e.key === "ArrowUp") { e.preventDefault(); state.tabAnchorCol = null; const r = nextVisibleRow(state.snap.activeRow, -1), c = state.snap.activeCol; optimisticActive(r, c); scrollCellIntoView(r, c); runCmd("cell.select", { row: r, col: c }, { silent: true }); return; }
    if (e.key === "ArrowRight") { e.preventDefault(); state.tabAnchorCol = null; const r = state.snap.activeRow, c = nextVisibleCol(state.snap.activeCol, 1); optimisticActive(r, c); scrollCellIntoView(r, c); runCmd("cell.select", { row: r, col: c }, { silent: true }); return; }
    if (e.key === "ArrowLeft") { e.preventDefault(); state.tabAnchorCol = null; const r = state.snap.activeRow, c = nextVisibleCol(state.snap.activeCol, -1); optimisticActive(r, c); scrollCellIntoView(r, c); runCmd("cell.select", { row: r, col: c }, { silent: true }); return; }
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
      state.inputMode = "enter";
      state.editing = { sheet: state.snap.activeSheet, row: state.snap.activeRow, col: state.snap.activeCol, text: e.key, entryMode: "enter" };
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
}
