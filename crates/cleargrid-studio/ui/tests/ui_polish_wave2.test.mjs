// Regression tests for ClearGrid Studio UI audit wave 2 (C10, C11, H5, H7).
import test from "node:test";
import assert from "node:assert/strict";

class ListenerTarget {
  constructor() {
    this.listeners = new Map();
  }
  addEventListener(type, fn) {
    if (!this.listeners.has(type)) this.listeners.set(type, []);
    this.listeners.get(type).push(fn);
  }
  removeEventListener(type, fn) {
    const list = this.listeners.get(type);
    if (!list) return;
    const idx = list.indexOf(fn);
    if (idx >= 0) list.splice(idx, 1);
  }
  dispatch(type, event) {
    for (const fn of (this.listeners.get(type) || []).slice()) fn(event);
  }
}

const windowTarget = new ListenerTarget();
windowTarget.innerWidth = 1280;
windowTarget.innerHeight = 800;
windowTarget.devicePixelRatio = 1;
windowTarget.CG_VIEWS = {
  esc: (v) => String(v == null ? "" : v).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;"),
  ic: () => "",
  brText: () => "",
  renderBackstage: () => "",
  renderPivotPane: () => "",
  renderBottomDrawer: () => "",
  renderChartSvg: () => "",
};
windowTarget.requestAnimationFrame = () => 1;
windowTarget.cancelAnimationFrame = () => {};

let elements = new Map();
let queryAllOverride = null;
let queryOneOverride = null;

const documentMock = {
  title: "",
  documentElement: { classList: { contains: () => false, toggle: () => {} } },
  getElementById(id) {
    return elements.get(id) || null;
  },
  querySelectorAll(sel) {
    if (queryAllOverride) {
      const v = queryAllOverride(sel);
      if (v) return v;
    }
    return [];
  },
  querySelector(sel) {
    if (queryOneOverride) {
      const v = queryOneOverride(sel);
      if (v) return v;
    }
    return null;
  },
};

globalThis.window = windowTarget;
globalThis.document = documentMock;
globalThis.requestAnimationFrame = windowTarget.requestAnimationFrame;
globalThis.cancelAnimationFrame = windowTarget.cancelAnimationFrame;

const { state, ui } = await import("../modules/state.js");
const { cycleRefAbsMode } = await import("../modules/formula.js");
const { runCmd } = await import("../modules/bridge.js");
const { bindFormatCellsEvents } = await import("../modules/format_cells.js");
const { bindMenusAndDialogs, openInputModal } = await import("../modules/events_menus.js");
const { renderModal } = await import("../modules/modals.js");

function makeSnapshot() {
  return {
    fileName: "UiWave2.xlsx",
    activeSheet: "Sheet1",
    sheets: [{ name: "Sheet1" }, { name: "Sheet2" }],
    settings: {
      theme: "light",
      highContrast: false,
      reducedMotion: false,
      a11yHints: false,
      showHeadings: true,
    },
    locale: { code: "en", direction: "ltr" },
    zoom: 100,
    activeRow: 0,
    activeCol: 0,
    selR0: 0,
    selC0: 0,
    selR1: 0,
    selC1: 0,
    activeFormula: "",
    cells: [],
    rowHeights: {},
    colWidths: {},
    hiddenRows: [],
    hiddenCols: [],
    filterColumns: [],
    dataValidations: [],
    freezeRows: 0,
    freezeCols: 0,
    recentFiles: [],
    pivot: { valueFields: [] },
  };
}

function makeEl(id, extra = {}) {
  const node = { id, ...extra };
  elements.set(id, node);
  return node;
}

function makeInput(value, pos) {
  return {
    value,
    selectionStart: pos,
    selectionEnd: pos,
    setSelectionRange(a, b) {
      this.selectionStart = a;
      this.selectionEnd = b;
    },
  };
}

const calls = [];
const fnResults = [
  { name: "SUM", category: "Math", description: "Sum numbers", signature: "SUM(number1, [number2], ...)" },
];
windowTarget.__CG_MOCK_INVOKE__ = async (invokeCmd, args) => {
  if (invokeCmd === "search_functions") return fnResults;
  if (invokeCmd !== "dispatch_command") return {};
  const { cmd, payload } = args;
  calls.push({ cmd, payload: { ...payload } });
  if (cmd === "sheet.select") {
    state.snap.activeSheet = payload.name;
    state.snap.optimisticActive = null;
  }
  return { snapshot: state.snap, message: "" };
};

test("C10 cycleRefAbsMode ignores function names and string literals", () => {
  state.editing = null;
  const log = makeInput("=LOG10(A1)", 9);
  assert.equal(cycleRefAbsMode(log), true);
  assert.equal(log.value, "=LOG10($A$1)");

  const insideFn = makeInput("=LOG10(A1)", 4);
  assert.equal(cycleRefAbsMode(insideFn), false);
  assert.equal(insideFn.value, "=LOG10(A1)");

  const literal = makeInput('="A1"', 4);
  assert.equal(cycleRefAbsMode(literal), false);
  assert.equal(literal.value, '="A1"');

  const quotedSheet = makeInput("='Log 10'!A1", 12);
  assert.equal(cycleRefAbsMode(quotedSheet), true);
  assert.equal(quotedSheet.value, "='Log 10'!$A$1");
});

test("C11 sheet switch commits active inline edit synchronously before sheet.select", async () => {
  elements = new Map();
  makeEl("inline-editor", { value: "42", remove() {} });
  state.snap = makeSnapshot();
  state.optimisticActive = null;
  state.editing = { sheet: "Sheet1", row: 2, col: 1, text: "42" };
  calls.length = 0;

  const p = runCmd("sheet.select", { name: "Sheet2" }, { silent: true });
  assert.equal(state.editing, null, "editing must be cleared synchronously before IPC");
  await p;

  assert.equal(calls.length, 2);
  assert.equal(calls[0].cmd, "cell.set");
  assert.deepEqual(
    { row: calls[0].payload.row, col: calls[0].payload.col, value: calls[0].payload.value },
    { row: 2, col: 1, value: "42" },
  );
  assert.equal(calls[1].cmd, "sheet.select");
  assert.equal(state.snap.activeSheet, "Sheet2");
});

test("H7 pattern color input updates preview in place without render()", () => {
  elements = new Map();
  const colorInp = makeEl("fmt-pattern-color", { value: "#94A3B8" });
  const colorLbl = makeEl("fmt-pattern-color-val", { textContent: "#94A3B8" });
  const svg = makeEl("fmt-pattern-svg", { innerHTML: "" });
  state.fmtDraft = { patternType: "stripe_h", patternColor: "#94A3B8", bgColor: "#FFFFFF" };

  let renders = 0;
  const prevRender = ui.render;
  ui.render = () => { renders += 1; };
  try {
    bindFormatCellsEvents((id) => documentMock.getElementById(id));
    colorInp.value = "#12ab34";
    colorInp.oninput({ target: colorInp });
    assert.equal(state.fmtDraft.patternColor, "#12AB34");
    assert.equal(colorLbl.textContent, "#12AB34");
    assert.match(svg.innerHTML, /#12AB34/i);
    assert.equal(renders, 0);
  } finally {
    ui.render = prevRender;
    state.fmtDraft = null;
  }
});

test("H5/H7 menus: input modal replaces window.prompt; live inputs never render or blur", async () => {
  elements = new Map();
  queryAllOverride = null;
  queryOneOverride = null;
  const zoomSlider = makeEl("zoom-slider", { value: "100" });
  const zoomValue = makeEl("zoom-value", { textContent: "100%" });
  const bsSearch = makeEl("bs-search", { value: "" });
  const palInp = makeEl("pal-inp", { value: "" });
  const palList = makeEl("pal-list", { innerHTML: "", querySelectorAll: () => [] });
  const fnSearch = makeEl("fn-search-inp", { value: "" });
  const fnList = makeEl("fn-list", { innerHTML: "", querySelectorAll: () => [] });
  const fnDoc = makeEl("fn-doc", { innerHTML: "", style: {} });
  const btnInsert = makeEl("btn-insert-fn", { disabled: false });
  const ctxRow = { dataset: { ctxRowHeight: "2" }, onclick: null };
  const recentA = { dataset: { recentText: "budget.xlsx documents" }, style: {} };
  const recentB = { dataset: { recentText: "sales.xlsx documents" }, style: {} };
  const recentEmpty = { style: {} };
  queryAllOverride = (sel) => {
    if (sel === "[data-ctx-row-height]") return [ctxRow];
    if (sel === "[data-recent-row]") return [recentA, recentB];
    return null;
  };
  queryOneOverride = (sel) => (sel === "[data-recent-empty]" ? recentEmpty : null);

  state.snap = makeSnapshot();
  state.snap.rowHeights = { 2: 30 };
  state.modal = null;
  state.backstage = false;
  state.commands = [{ id: "file.save", label: "Save", tab: "File", shortcut: "Ctrl+S" }];
  state.paletteQuery = "";
  state.fnCat = "All";
  state.fnSelected = "SUM";

  let renders = 0;
  const prevRender = ui.render;
  ui.render = () => { renders += 1; };
  windowTarget.prompt = () => { throw new Error("window.prompt must not be used"); };
  try {
    bindMenusAndDialogs((id) => documentMock.getElementById(id) || null);

    // Zoom slider updates snapshot + label only.
    renders = 0;
    zoomSlider.value = "120";
    zoomSlider.oninput({ target: zoomSlider });
    assert.equal(state.snap.zoom, 120);
    assert.equal(zoomValue.textContent, "120%");
    assert.equal(renders, 0);

    // Command palette filters list in place.
    renders = 0;
    palInp.value = "sav";
    palInp.oninput({ target: palInp });
    assert.equal(state.paletteQuery, "sav");
    assert.match(palList.innerHTML, /file\.save/);
    assert.equal(renders, 0);

    // Function search updates list/doc in place.
    renders = 0;
    fnSearch.value = "SUM";
    await fnSearch.oninput({ target: fnSearch });
    assert.equal(state.fnQuery, "SUM");
    assert.match(fnList.innerHTML, /SUM/);
    assert.match(fnDoc.innerHTML, /SUM\(number1/);
    assert.equal(btnInsert.disabled, false);
    assert.equal(renders, 0);

    // Backstage search filters CSS visibility instead of re-rendering.
    renders = 0;
    bsSearch.value = "bud";
    bsSearch.oninput({ target: bsSearch });
    assert.equal(recentA.style.display, "");
    assert.equal(recentB.style.display, "none");
    assert.equal(recentEmpty.style.display, "none");
    assert.equal(renders, 0);
    bsSearch.value = "zzz";
    bsSearch.oninput({ target: bsSearch });
    assert.equal(recentA.style.display, "none");
    assert.equal(recentEmpty.style.display, "");
    assert.equal(renders, 0);

    // Row height opens the in-app modal instead of window.prompt.
    renders = 0;
    ctxRow.onclick({ stopPropagation() {} });
    assert.equal(renders, 1);
    assert.equal(state.modal, "input");
    assert.equal(state.inputPrompt.kind, "row_height");
    assert.equal(state.inputPrompt.row, 2);
    assert.equal(state.inputPrompt.value, "30");
    assert.match(renderModal(), /id="input-modal-inp"/);

    state.modal = null;
    state.inputPrompt = null;
    openInputModal({ kind: "sheet_rename", title: "Rename", label: "Rename", value: "Sheet1", sheet: "Sheet1" });
    assert.equal(state.inputPrompt.kind, "sheet_rename");
    assert.equal(state.inputPrompt.sheet, "Sheet1");
    assert.match(renderModal(), /value="Sheet1"/);
  } finally {
    ui.render = prevRender;
    state.modal = null;
    state.inputPrompt = null;
    queryAllOverride = null;
    queryOneOverride = null;
  }
});
