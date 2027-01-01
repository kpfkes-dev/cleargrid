// ClearGrid Studio — Global keyboard shortcuts and grid navigation
import { state, invoke, ui, t, showToast, closePopups, activeCell } from "./state.js";
import { updateRefHighlightsOnGrid, cancelFnAc, updateFnAutocomplete } from "./formula.js";
import { optimisticActive, cancelInlineEdit, buildSelectionTsv, normalizeTsv, writeOsClipboard, runCmd, openXray } from "./bridge.js";
import { openFormatCellsModal } from "./format_cells.js";
import { drawTraceArrows } from "./grid.js";
import { scrollCellIntoView } from "./canvas_grid.js";
import { MAX_EXCEL_ROWS, MAX_EXCEL_COLS } from "./canvas_geometry.js";

const render = () => ui.render();

function getHiddenSet(list) {
  return new Set(Array.isArray(list) ? list : []);
}

function nextVisibleRow(startRow, delta) {
  const hidden = getHiddenSet(state.snap && state.snap.hiddenRows);
  const maxR = MAX_EXCEL_ROWS - 1;
  let r = startRow + delta;
  while (r >= 0 && r <= maxR && hidden.has(r)) r += delta;
  if (r < 0 || r > maxR) return Math.max(0, Math.min(maxR, startRow));
  return r;
}

function nextVisibleCol(startCol, delta) {
  const hidden = getHiddenSet(state.snap && state.snap.hiddenCols);
  const maxC = MAX_EXCEL_COLS - 1;
  let c = startCol + delta;
  while (c >= 0 && c <= maxC && hidden.has(c)) c += delta;
  if (c < 0 || c > maxC) return Math.max(0, Math.min(maxC, startCol));
  return c;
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
      if (state.ctxMenu || state.colorPop || state.borderPop || state.borderSubmenu || state.numFmtPop || state.freezePop || state.mergePop || state.pastePop || state.dvPop || state.filterPop || state.sheetListOpen) { closePopups(); render(); return; }
      if (state.borderDrawMode) { state.borderDrawMode = null; state.borderDrawDrag = null; render(); return; }
      if (state.copyRange) { state.copyRange = null; drawTraceArrows(); return; }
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
    if (mod && keyLower === "z") { e.preventDefault(); runCmd("home.undo", {}); return; }
    if (mod && keyLower === "y") { e.preventDefault(); runCmd("home.redo", {}); return; }
    if (mod && keyLower === "c") {
      e.preventDefault();
      state.copyRange = { sheet: state.snap.activeSheet, r0: state.snap.selR0, c0: state.snap.selC0, r1: state.snap.selR1, c1: state.snap.selC1 };
      const syncTsv = buildSelectionTsv();
      if (syncTsv) { state.lastCopyTsv = normalizeTsv(syncTsv); writeOsClipboard(syncTsv); }
      runCmd("home.copy", {});
      return;
    }
    if (mod && keyLower === "x") {
      e.preventDefault();
      state.copyRange = { sheet: state.snap.activeSheet, r0: state.snap.selR0, c0: state.snap.selC0, r1: state.snap.selR1, c1: state.snap.selC1 };
      const syncTsv = buildSelectionTsv();
      if (syncTsv) { state.lastCopyTsv = normalizeTsv(syncTsv); writeOsClipboard(syncTsv); }
      runCmd("home.cut", {});
      return;
    }
    if (mod && keyLower === "v") {
      e.preventDefault();
      state.copyRange = null;
      runCmd("home.paste", {});
      return;
    }
    if (e.key === "F2") {
      e.preventDefault();
      const ac = activeCell();
      if (ac && ac.spillOrigin) { showToast(t("spill_readonly", { origin: ac.spillOrigin })); return; }
      state.tabAnchorCol = null;
      state.editing = { sheet: state.snap.activeSheet, row: state.snap.activeRow, col: state.snap.activeCol, text: ac ? ac.raw : "" };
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
      const nextRow = e.shiftKey
        ? nextVisibleRow(state.snap.activeRow, -1)
        : nextVisibleRow(state.snap.activeRow, 1);
      const nextCol = e.shiftKey ? state.snap.activeCol : (state.tabAnchorCol != null ? state.tabAnchorCol : state.snap.activeCol);
      state.tabAnchorCol = null;
      optimisticActive(nextRow, nextCol);
      scrollCellIntoView(nextRow, nextCol);
      runCmd("cell.select", { row: nextRow, col: nextCol }, { silent: true });
      return;
    }
    if (e.key === "Tab") {
      e.preventDefault();
      if (state.tabAnchorCol == null) state.tabAnchorCol = state.snap.activeCol;
      const nextCol = e.shiftKey
        ? nextVisibleCol(state.snap.activeCol, -1)
        : nextVisibleCol(state.snap.activeCol, 1);
      optimisticActive(state.snap.activeRow, nextCol);
      scrollCellIntoView(state.snap.activeRow, nextCol);
      runCmd("cell.select", { row: state.snap.activeRow, col: nextCol }, { silent: true });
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
      if (e.key === "ArrowDown") nextR = nextVisibleRow(focus.row, 1);
      else if (e.key === "ArrowUp") nextR = nextVisibleRow(focus.row, -1);
      else if (e.key === "ArrowRight") nextC = nextVisibleCol(focus.col, 1);
      else if (e.key === "ArrowLeft") nextC = nextVisibleCol(focus.col, -1);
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
      state.editing = { sheet: state.snap.activeSheet, row: state.snap.activeRow, col: state.snap.activeCol, text: e.key };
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
