// ClearGrid Studio — Global keyboard shortcuts and grid navigation
import { state, invoke, ui, t, showToast, closePopups, activeCell } from "./state.js";
import { updateRefHighlightsOnGrid, cancelFnAc, updateFnAutocomplete } from "./formula.js";
import { optimisticActive, cancelInlineEdit, buildSelectionTsv, normalizeTsv, writeOsClipboard, runCmd, openXray } from "./bridge.js";
import { openFormatCellsModal } from "./format_cells.js";
import { drawTraceArrows } from "./grid.js";
import { scrollCellIntoView } from "./canvas_grid.js";

const render = () => ui.render();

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
      scrollCellIntoView(nextRow, nextCol);
      runCmd("cell.select", { row: nextRow, col: nextCol }, { silent: true });
      return;
    }
    if (e.key === "Tab") {
      e.preventDefault();
      if (state.tabAnchorCol == null) state.tabAnchorCol = state.snap.activeCol;
      const nextCol = e.shiftKey ? Math.max(0, state.snap.activeCol - 1) : state.snap.activeCol + 1;
      optimisticActive(state.snap.activeRow, nextCol);
      scrollCellIntoView(state.snap.activeRow, nextCol);
      runCmd("cell.select", { row: state.snap.activeRow, col: nextCol }, { silent: true });
      return;
    }
    if (e.key === "Home") { e.preventDefault(); state.tabAnchorCol = null; const r = e.ctrlKey ? 0 : state.snap.activeRow; optimisticActive(r, 0); scrollCellIntoView(r, 0); runCmd("cell.select", { row: r, col: 0 }, { silent: true }); return; }
    if (e.key === "End") { e.preventDefault(); state.tabAnchorCol = null; optimisticActive(state.snap.activeRow, 15); scrollCellIntoView(state.snap.activeRow, 15); runCmd("cell.select", { row: state.snap.activeRow, col: 15 }, { silent: true }); return; }
    if (e.shiftKey && e.key === "ArrowDown") { e.preventDefault(); const re = Math.min(31, state.snap.selR1 + 1); scrollCellIntoView(re, state.snap.selC1); runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol, rowEnd: re, colEnd: state.snap.selC1 }, { silent: true }); return; }
    if (e.shiftKey && e.key === "ArrowUp") { e.preventDefault(); const re = Math.max(0, state.snap.selR1 - 1); scrollCellIntoView(re, state.snap.selC1); runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol, rowEnd: re, colEnd: state.snap.selC1 }, { silent: true }); return; }
    if (e.shiftKey && e.key === "ArrowRight") { e.preventDefault(); const ce = Math.min(15, state.snap.selC1 + 1); scrollCellIntoView(state.snap.selR1, ce); runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol, rowEnd: state.snap.selR1, colEnd: ce }, { silent: true }); return; }
    if (e.shiftKey && e.key === "ArrowLeft") { e.preventDefault(); const ce = Math.max(0, state.snap.selC1 - 1); scrollCellIntoView(state.snap.selR1, ce); runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol, rowEnd: state.snap.selR1, colEnd: ce }, { silent: true }); return; }
    if (e.key === "ArrowDown") { e.preventDefault(); state.tabAnchorCol = null; const r = state.snap.activeRow + 1, c = state.snap.activeCol; optimisticActive(r, c); scrollCellIntoView(r, c); runCmd("cell.select", { row: r, col: c }, { silent: true }); return; }
    if (e.key === "ArrowUp") { e.preventDefault(); state.tabAnchorCol = null; const r = Math.max(0, state.snap.activeRow - 1), c = state.snap.activeCol; optimisticActive(r, c); scrollCellIntoView(r, c); runCmd("cell.select", { row: r, col: c }, { silent: true }); return; }
    if (e.key === "ArrowRight") { e.preventDefault(); state.tabAnchorCol = null; const r = state.snap.activeRow, c = state.snap.activeCol + 1; optimisticActive(r, c); scrollCellIntoView(r, c); runCmd("cell.select", { row: r, col: c }, { silent: true }); return; }
    if (e.key === "ArrowLeft") { e.preventDefault(); state.tabAnchorCol = null; const r = state.snap.activeRow, c = Math.max(0, state.snap.activeCol - 1); optimisticActive(r, c); scrollCellIntoView(r, c); runCmd("cell.select", { row: r, col: c }, { silent: true }); return; }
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
}
