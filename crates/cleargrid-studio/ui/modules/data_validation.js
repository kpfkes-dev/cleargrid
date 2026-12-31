// ClearGrid Studio — Data validation rule lookup, dropdown rendering, and modal/error bindings
import { state, ui, esc, parseRangeJs, clampPopupPos } from "./state.js";
import { runCmd } from "./bridge.js";

const render = () => ui.render();

export function findDvRule(snap, r, c) {
  if (!snap || !snap.dataValidations || !snap.dataValidations.length) return null;
  for (const dv of snap.dataValidations) {
    const b = parseRangeJs(dv.range);
    if (b && r >= b.r0 && r <= b.r1 && c >= b.c0 && c <= b.c1) return dv;
  }
  return null;
}

export function resolveDvItems(snap, dv) {
  if (!dv || dv.kind !== "list") return [];
  const raw = String(dv.formula1 || "").trim().replace(/^"|"$/g, "");
  if (!raw) return [];
  const b = parseRangeJs(raw);
  if (b && snap && snap.cells) {
    const out = [];
    for (let r = b.r0; r <= b.r1; r++) {
      for (let c = b.c0; c <= b.c1; c++) {
        const cell = snap.cells.find((x) => x.row === r && x.col === c);
        if (cell && cell.display) out.push(cell.display);
      }
    }
    if (out.length) return out;
  }
  return raw.split(",").map((s) => s.trim()).filter(Boolean);
}

export function renderDvDropdown() {
  if (!state.dvPop || !state.snap) return "";
  const { row, col, x, y, items } = state.dvPop;
  const ac = state.snap.cells.find((c) => c.row === row && c.col === col);
  const curVal = ac ? ac.raw : "";
  const pos = clampPopupPos(x, y, 160, Math.min(210, (items.length || 1) * 26 + 12));
  return `<div class="dv-dropdown" style="left:${pos.left}px;top:${pos.top}px">
    ${items.map((item) => `<button class="dv-opt ${curVal === item ? "active" : ""}" data-dv-pick="${esc(item)}" data-dv-r="${row}" data-dv-c="${col}">${esc(item)}</button>`).join("")}
  </div>`;
}

export function bindDataValidationEvents(q) {
  // Data Validation config & error dialogs
  if (q("dv-kind")) {
    const syncDvFields = () => {
      const isList = q("dv-kind").value === "list";
      if (q("dv-op-wrap")) q("dv-op-wrap").style.display = isList ? "none" : "";
      if (q("dv-f2-wrap")) q("dv-f2-wrap").style.display = isList ? "none" : "";
    };
    q("dv-kind").onchange = syncDvFields;
    syncDvFields();
  }
  if (q("btn-save-dv")) q("btn-save-dv").onclick = () => {
    const kind = q("dv-kind").value;
    const p = {
      kind,
      operator: kind === "list" ? "" : q("dv-op").value,
      formula1: q("dv-f1").value,
      formula2: kind === "list" ? "" : q("dv-f2").value,
      showDropdown: q("dv-dropdown").checked,
      errorMessage: q("dv-err-msg").value,
    };
    state.modal = null;
    runCmd("data.validation_set", p);
  };
  if (q("btn-dv-retry")) q("btn-dv-retry").onclick = () => {
    const ev = state.dvError;
    state.modal = null;
    state.dvError = null;
    if (ev) {
      state.editing = { sheet: state.snap.activeSheet, row: ev.row, col: ev.col, text: ev.attempted };
      render();
      const ed = q("inline-editor");
      if (ed) { ed.focus(); ed.select(); }
    } else {
      render();
    }
  };
  const cancelDvErr = () => {
    state.modal = null;
    state.dvError = null;
    state.dvHelpOpen = false;
    render();
  };
  if (q("btn-dv-cancel")) q("btn-dv-cancel").onclick = cancelDvErr;
  if (q("btn-dv-cancel-x")) q("btn-dv-cancel-x").onclick = cancelDvErr;
  if (q("btn-dv-help")) q("btn-dv-help").onclick = () => { state.dvHelpOpen = !state.dvHelpOpen; render(); };
}
