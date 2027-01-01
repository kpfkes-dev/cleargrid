// ClearGrid Studio — Optimistic selection, inline edit commit/cancel, OS clipboard, IPC command queue
import { state, invoke, ui, showToast, applyThemeAndLocale, localizedStatus, closePopups, cellMap } from "./state.js";
import { cancelFnAc, isPointModeReady, clearPointRef } from "./formula.js";

const render = () => ui.render();

// Optimistically update the active cell/range so input arriving before the
// async cell.select IPC resolves still targets the cell the user selected.
export function optimisticActive(row, col, rowEnd, colEnd, activeRow, activeCol) {
  const s = state.snap;
  if (!s) return;
  const rEnd = rowEnd == null ? row : rowEnd;
  const cEnd = colEnd == null ? col : colEnd;
  const actR = activeRow == null ? row : activeRow;
  const actC = activeCol == null ? col : activeCol;
  state.optimisticActive = { row, col, rowEnd: rEnd, colEnd: cEnd, activeRow: actR, activeCol: actC };
  state.selAnchor = { sheet: s.activeSheet, row: activeRow == null ? row : actR, col: activeCol == null ? col : actC };
  state.selFocus = { sheet: s.activeSheet, row: rEnd, col: cEnd };
  state.optimisticSeq += 1;
  s.activeRow = actR;
  s.activeCol = actC;
  s.selR0 = Math.min(row, rEnd);
  s.selR1 = Math.max(row, rEnd);
  s.selC0 = Math.min(col, cEnd);
  s.selC1 = Math.max(col, cEnd);
}

export function applyOptimisticSnapshot(opt) {
  const s = state.snap;
  if (!s || !opt) return;
  const rEnd = opt.rowEnd == null ? opt.row : opt.rowEnd;
  const cEnd = opt.colEnd == null ? opt.col : opt.colEnd;
  const actR = opt.activeRow == null ? opt.row : opt.activeRow;
  const actC = opt.activeCol == null ? opt.col : opt.activeCol;
  s.activeRow = actR;
  s.activeCol = actC;
  s.selR0 = Math.min(opt.row, rEnd);
  s.selR1 = Math.max(opt.row, rEnd);
  s.selC0 = Math.min(opt.col, cEnd);
  s.selC1 = Math.max(opt.col, cEnd);
  const oc = (s.cells || []).find((c) => c.row === actR && c.col === actC);
  s.activeFormula = oc ? oc.raw : "";
}

window.addEventListener("mouseup", () => {
  if (state.borderDrawDrag) {
    const d = state.borderDrawDrag;
    state.borderDrawDrag = null;
    const r0 = Math.min(d.r0, d.r1), r1 = Math.max(d.r0, d.r1);
    const c0 = Math.min(d.c0, d.c1), c1 = Math.max(d.c0, d.c1);
    const mode = state.borderDrawMode === "grid" ? "all" : "outside";
    if (state.borderDrawMode === "eraser") {
      runCmd("home.border_draw_range", { r0, c0, r1, c1, mode: "none" });
    } else {
      runCmd("home.border_draw_range", { r0, c0, r1, c1, mode, lineStyle: state.borderLineStyle, color: state.borderLineColor });
    }
    return;
  }
  if (state.draggingSel) {
    const d = state.draggingSel;
    state.draggingSel = null;
    if (d.r0 !== d.r1 || d.c0 !== d.c1) {
      optimisticActive(d.r0, d.c0, d.r1, d.c1);
      runCmd("cell.select", { row: d.r0, col: d.c0, rowEnd: d.r1, colEnd: d.c1 }, { silent: true });
      // Swallow the click that the browser synthesizes right after drag release,
      // so it cannot collapse the freshly selected range back to one cell.
      state.suppressGridClick = true;
      clearTimeout(state.suppressGridClickTimer);
      state.suppressGridClickTimer = setTimeout(() => {
        state.suppressGridClick = false;
        state.suppressGridClickTimer = null;
      }, 0);
    }
  }
});

export function trackPendingCommit(p) {
  state.pendingCommit = p;
  const done = () => { if (state.pendingCommit === p) state.pendingCommit = null; };
  p.then(done, done);
  return p;
}

// Commit the inline editor value (optionally navigating afterwards).
// Clears state.editing immediately so blur handlers cannot double-commit.
export function commitInlineEdit(nav, renderNow) {
  const edit = state.editing;
  if (!edit) return Promise.resolve();
  const ed = document.getElementById("inline-editor");
  const value = ed ? ed.value : String(edit.text == null ? "" : edit.text);
  const sheet = edit.sheet || (state.snap && state.snap.activeSheet);
  const wantsWrap = !!(edit.wrap || String(value).includes("\n"));
  state.editing = null;
  state.inputMode = "ready";
  clearPointRef();
  cancelFnAc();
  if (nav) {
    if (nav.keepRange && state.snap) {
      optimisticActive(state.snap.selR0, state.snap.selC0, state.snap.selR1, state.snap.selC1, nav.row, nav.col);
    } else {
      optimisticActive(nav.row, nav.col);
    }
  }
  if (renderNow) render();
  const setPayload = { sheet, row: edit.row, col: edit.col, value };
  if (wantsWrap) setPayload.wrap = true;
  const p = (async () => {
    await runCmd("cell.set", setPayload);
    if (nav) {
      const selPayload = nav.keepRange && state.snap
        ? { row: state.snap.selR0, col: state.snap.selC0, rowEnd: state.snap.selR1, colEnd: state.snap.selC1, activeRow: nav.row, activeCol: nav.col }
        : { row: nav.row, col: nav.col };
      await runCmd("cell.select", selPayload, { silent: true });
    }
  })();
  return trackPendingCommit(p);
}

// Synchronously enqueue the active inline/formula edit before any command
// (sheet switch, selection change, save, etc.) so edits are never lost or
// applied to the wrong sheet.
export function flushActiveEdits() {
  if (state.editing) {
    const edit = state.editing;
    const ed = document.getElementById("inline-editor");
    const value = ed ? ed.value : String(edit.text == null ? "" : edit.text);
    const sheet = edit.sheet || (state.snap && state.snap.activeSheet);
    const wantsWrap = !!(edit.wrap || String(value).includes("\n"));
    state.editing = null;
    state.inputMode = "ready";
    clearPointRef();
    cancelFnAc();
    const setPayload = { sheet, row: edit.row, col: edit.col, value };
    if (wantsWrap) setPayload.wrap = true;
    trackPendingCommit((async () => {
      await runCmd("cell.set", setPayload);
    })());
  }
  ui.flushPendingEdit();
}

export function cancelInlineEdit() {
  if (!state.editing) return;
  state.editing = null;
  state.inputMode = "ready";
  clearPointRef();
  state.tabAnchorCol = null;
  cancelFnAc();
  render();
}

export function normalizeTsv(text) {
  return String(text || "").replace(/\r\n/g, "\n").replace(/\r/g, "\n").replace(/\n$/, "");
}

export function buildSelectionTsv() {
  const s = state.snap;
  if (!s) return "";
  const map = cellMap();
  const lines = [];
  for (let r = s.selR0; r <= s.selR1; r++) {
    const cols = [];
    for (let c = s.selC0; c <= s.selC1; c++) {
      const cell = map.get(`${r}:${c}`);
      cols.push(cell ? String(cell.display || "").replace(/[\t\r\n]/g, " ") : "");
    }
    lines.push(cols.join("\t"));
  }
  return lines.join("\n");
}

export async function writeOsClipboard(text) {
  if (text == null) return false;
  try {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch (_) { /* fallback below */ }
  try {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.setAttribute("readonly", "");
    ta.style.cssText = "position:fixed;left:-9999px;top:0;opacity:0";
    document.body.appendChild(ta);
    ta.select();
    const ok = document.execCommand("copy");
    document.body.removeChild(ta);
    return ok;
  } catch (_) {
    return false;
  }
}

export async function readOsClipboard() {
  try {
    if (navigator.clipboard && typeof navigator.clipboard.readText === "function") {
      return await navigator.clipboard.readText();
    }
  } catch (_) { /* permission denied or unavailable */ }
  return null;
}

let cmdQueue = Promise.resolve();
export function runCmd(cmd, payload, opts) {
  const keepForPoint = cmd === "sheet.select" && isPointModeReady();
  if (keepForPoint) {
    // Switching sheets while picking a cross-sheet formula reference:
    // promote inline edit to formula bar so the original sheet/cell stays bound.
    if (state.editing) {
      const edit = state.editing;
      const edEl = document.getElementById("inline-editor");
      const txt = edEl ? edEl.value : String(edit.text == null ? "" : edit.text);
      const origCell = state.snap && state.snap.cells.find((x) => x.row === edit.row && x.col === edit.col);
      state.editing = null;
      state.formulaFocused = true;
      state.formulaCell = { sheet: edit.sheet || state.snap.activeSheet, row: edit.row, col: edit.col };
      state.fxOriginal = origCell ? origCell.raw : "";
      state.inputMode = "point";
      const fInp = document.getElementById("formula-input");
      if (fInp) {
        fInp.value = txt;
        if (state.pointRefRange && state.pointRefRange.inputId === "inline-editor") {
          state.pointRefRange.inputId = "formula-input";
        }
      }
      if (edEl && edEl.remove) edEl.remove();
    }
  } else {
    flushActiveEdits();
  }
  const callToken = state.optimisticSeq;
  const exec = async () => {
    let nextPayload = payload || {};
    if (cmd === "home.paste" && nextPayload.externalText == null) {
      const ext = await readOsClipboard();
      if (ext != null && ext !== "") {
        const norm = normalizeTsv(ext);
        if (norm !== "" && norm !== state.lastCopyTsv) {
          nextPayload = Object.assign({}, nextPayload, { externalText: ext });
        }
      }
    }
    return executeCmd(cmd, nextPayload, opts, callToken);
  };
  const p = cmdQueue.then(exec, exec);
  cmdQueue = p.then(() => {}, () => {});
  return p;
}

export async function fetchI18n() {
  try {
    const bundle = await invoke("get_i18n");
    if (bundle && bundle.uiStrings) {
      state.i18n = bundle;
      window.__CG_UI_STRINGS__ = bundle.uiStrings;
      if (state.snap) {
        if (bundle.locale) state.snap.locale = bundle.locale;
        if (bundle.locales) state.snap.locales = bundle.locales;
      }
    }
    return bundle;
  } catch (_) {
    return null;
  }
}

export async function fetchViewport(r0, c0, r1, c1) {
  return invoke("get_viewport", { r0, c0, r1, c1 });
}

function applySelectionDelta(delta) {
  const s = state.snap;
  if (!s || !delta) return;
  s.activeSheet = delta.activeSheet ?? s.activeSheet;
  s.activeRow = delta.activeRow;
  s.activeCol = delta.activeCol;
  s.activeAddr = delta.activeAddr;
  s.selR0 = delta.selR0;
  s.selC0 = delta.selC0;
  s.selR1 = delta.selR1;
  s.selC1 = delta.selC1;
  s.selRange = delta.selRange;
  s.activeFormula = delta.activeFormula;
  s.activeDisplay = delta.activeDisplay;
  s.activeEvalMs = delta.activeEvalMs;
  if (delta.stats) s.stats = delta.stats;
  if (delta.statusMessage != null) s.statusMessage = delta.statusMessage;
}

export async function executeCmd(cmd, payload, opts, callToken) {
  try {
    const pld = payload || {};
    const useSelectDelta =
      cmd === "cell.select" &&
      state.snap &&
      (!pld.sheet || pld.sheet === state.snap.activeSheet);

    if (useSelectDelta) {
      const delta = await invoke("select_cell", { payload: pld });
      if (delta && delta.snapshot) {
        // Legacy mock fallback
        state.snap = delta.snapshot;
      } else if (delta && delta.activeRow != null) {
        if (state.optimisticActive) {
          if (callToken === state.optimisticSeq) {
            state.optimisticActive = null;
            applySelectionDelta(delta);
          } else {
            applyOptimisticSnapshot(state.optimisticActive);
            if (delta.stats) state.snap.stats = delta.stats;
          }
        } else {
          applySelectionDelta(delta);
        }
      }
      if (typeof ui.renderSelection === "function") ui.renderSelection();
      else render();
      return { ok: true, message: (delta && delta.statusMessage) || "", data: delta };
    }

    const prevLang = state.snap && state.snap.locale && state.snap.locale.code;
    const res = await invoke("dispatch_command", { cmd, payload: pld });
    state.snap = res.snapshot;
    if (cmd === "settings.language" || (cmd === "settings.save" && state.snap?.locale?.code !== prevLang)) {
      await fetchI18n();
    }
    if (state.optimisticActive) {
      const opt = state.optimisticActive;
      const authoritative = cmd === "sheet.select" || cmd.startsWith("file.") ||
        cmd === "home.undo" || cmd === "home.redo" ||
        cmd === "review.pr_accept_cell" || cmd === "review.pr_reject_cell" ||
        cmd === "formulas.insert_fn";
      if (cmd === "cell.select") {
        if (callToken === state.optimisticSeq) {
          state.optimisticActive = null;
        } else {
          // Older selection response: keep the newer local selection.
          applyOptimisticSnapshot(opt);
        }
      } else if (authoritative) {
        state.optimisticActive = null;
      } else {
        // Non-navigation command (cell.set etc.): keep local selection.
        applyOptimisticSnapshot(opt);
      }
    }
    if (cmd.startsWith("file.new_") || cmd === "file.open") {
      state.xray = null;
      if (state.drawer === "xray") state.drawer = null;
      if (state.drawer === "pr" && !state.snap.prBranch) state.drawer = null;
      closePopups();
    }
    if (cmd === "sheet.select" || cmd.startsWith("file.new_") || cmd === "file.open" || cmd === "home.undo" || cmd === "home.redo") {
      state.selAnchor = null;
      state.selFocus = null;
    }
    if (cmd === "sheet.select") {
      closePopups();
    }
    applyThemeAndLocale();
    if (res.data && res.data.needsConfirmation) {
      state.unsavedConfirm = {
        cmd,
        payload: payload || {},
        message: res.message || "You have unsaved changes. Save before continuing?",
      };
      state.modal = "unsaved_confirm";
      render();
      return res;
    }
    if (res.data && res.data.validationError) {
      state.dvError = res.data.validationError;
      state.dvHelpOpen = false;
      state.modal = "dv_error";
      state.editing = null;
      render();
      return res;
    }
    if (opts && opts.silent !== true && res.message) showToast(localizedStatus(res.message));
    if (cmd === "home.copy" || cmd === "home.cut") {
      state.copyRange = {
        sheet: state.snap.activeSheet,
        r0: state.snap.selR0,
        c0: state.snap.selC0,
        r1: state.snap.selR1,
        c1: state.snap.selC1,
      };
      state.cutMode = cmd === "home.cut";
      const tsv = res.data && typeof res.data.tsv === "string" ? res.data.tsv : "";
      if (tsv) {
        state.lastCopyTsv = normalizeTsv(tsv);
        writeOsClipboard(tsv);
      }
    }
    if (cmd === "home.cancel_cut") {
      state.cutMode = false;
      state.copyRange = null;
    }
    if (cmd === "home.paste" || cmd.startsWith("home.paste_")) {
      state.cutMode = false;
      state.copyRange = null;
    }
    if (cmd === "formulas.xray" || cmd === "formulas.heatmap") {
      state.xray = res.data;
      state.drawer = "xray";
      state.xrayTab = cmd === "formulas.heatmap" ? "heatmap" : "trace";
    }
    if (cmd === "review.risk_audit" && opts && opts.openXray) {
      await openXray("trace");
      return res;
    }
    render();
    return res;
  } catch (err) {
    showToast(String(err));
    console.error("[ClearGrid]", cmd, err);
    return undefined;
  }
}

export async function openXray(tab) {
  try {
    state.xray = await invoke("get_xray_report");
    state.drawer = "xray";
    state.xrayTab = tab || "trace";
    render();
  } catch (err) { showToast(String(err)); }
}

export async function loadFunctions() {
  const seq = (state.fnSearchSeq = (state.fnSearchSeq || 0) + 1);
  try {
    const results = await invoke("search_functions", { query: state.fnQuery, category: state.fnCat, limit: 80 });
    if (seq !== state.fnSearchSeq) return;
    state.fnResults = results;
    if (state.fnResults.length && !state.fnResults.some((f) => f.name === state.fnSelected)) {
      state.fnSelected = state.fnResults[0].name;
    }
    render();
  } catch (err) { console.error(err); }
}
