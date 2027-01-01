// Regression tests for ClearGrid Studio audit wave 2 UX fixes.
import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";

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

const canvas = new ListenerTarget();
canvas.dataset = {};
canvas.style = {};
canvas.width = 0;
canvas.height = 0;
canvas.getBoundingClientRect = () => ({ left: 0, top: 0, width: 1000, height: 700, right: 1000, bottom: 700 });

const scrollEl = { scrollLeft: 0, scrollTop: 0, clientWidth: 1000, clientHeight: 700 };
const elements = new Map();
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

const documentMock = {
  title: "",
  documentElement: { classList: { contains: () => false, toggle: () => {} } },
  getElementById(id) {
    if (id === "grid-canvas") return canvas;
    if (id === "grid-scroll") return scrollEl;
    return elements.get(id) || null;
  },
  querySelectorAll: () => [],
  querySelector: () => null,
};

globalThis.window = windowTarget;
globalThis.document = documentMock;
globalThis.requestAnimationFrame = windowTarget.requestAnimationFrame;
globalThis.cancelAnimationFrame = windowTarget.cancelAnimationFrame;

const { state, ui } = await import("../modules/state.js");
const { canEnterPointMode, insertOrReplacePointRef, clearPointRef } = await import("../modules/formula.js");
const { bindGlobalKeyboard } = await import("../modules/events_keyboard.js");
const { bindCanvasGridHandlers } = await import("../modules/events_canvas.js");
const { getGridGeometry } = await import("../modules/canvas_geometry.js");
const { renderContextMenu } = await import("../modules/popovers.js");

function makeSnapshot(overrides = {}) {
  return Object.assign({
    fileName: "Wave2.xlsx",
    activeSheet: "Sheet1",
    sheets: [{ name: "Sheet1" }, { name: "Sheet2" }],
    settings: {
      theme: "light",
      highContrast: false,
      reducedMotion: false,
      a11yHints: false,
      showHeadings: true,
      showMiniToolbar: true,
    },
    locale: { code: "en", direction: "ltr" },
    zoom: 100,
    dirty: false,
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
  }, overrides);
}

bindGlobalKeyboard();
bindCanvasGridHandlers((id) => documentMock.getElementById(id));

function fireKey(event) {
  let prevented = false;
  windowTarget.dispatch("keydown", Object.assign({
    isComposing: false,
    keyCode: 0,
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    altKey: false,
    target: { tagName: "DIV", isContentEditable: false },
    preventDefault() { prevented = true; },
    stopPropagation() {},
  }, event));
  return prevented;
}

async function flush() {
  await new Promise((r) => setTimeout(r, 10));
}

test("point mode inserts and replaces A1, ranges, and cross-sheet refs", () => {
  const ed = {
    id: "inline-editor",
    value: "=SUM(",
    selectionStart: 5,
    selectionEnd: 5,
    focus() {},
    setSelectionRange(a, b) {
      this.selectionStart = a;
      this.selectionEnd = b;
    },
  };
  elements.set("inline-editor", ed);
  state.snap = makeSnapshot({ activeSheet: "Sheet1" });
  state.editing = { sheet: "Sheet1", row: 0, col: 0, text: "=SUM(", entryMode: "enter" };
  state.inputMode = "enter";
  clearPointRef();

  assert.equal(canEnterPointMode(ed), true);
  assert.equal(insertOrReplacePointRef(1, 0, 1, 0, "Sheet1"), true);
  assert.equal(ed.value, "=SUM(A2");
  assert.equal(state.inputMode, "point");

  // Dragging updates the active ref token instead of appending.
  assert.equal(insertOrReplacePointRef(1, 0, 4, 1, "Sheet1"), true);
  assert.equal(ed.value, "=SUM(A2:B5");

  // Cross-sheet reference prefixes Sheet2!.
  assert.equal(insertOrReplacePointRef(0, 0, 0, 0, "Sheet2"), true);
  assert.equal(ed.value, "=SUM(Sheet2!A1");

  state.editing = null;
  state.inputMode = "ready";
  clearPointRef();
  elements.delete("inline-editor");
});

test("corner header click selects used sheet bounds", async () => {
  const calls = [];
  windowTarget.__CG_MOCK_INVOKE__ = async (invokeCmd, args) => {
    calls.push({ invokeCmd, args });
    return { ok: true, message: "", snapshot: state.snap };
  };
  state.snap = makeSnapshot({
    cells: [
      { row: 4, col: 3, raw: "ok", display: "ok" },
    ],
  });
  state.suppressNextClick = false;
  const g = getGridGeometry(state.snap);
  canvas.dispatch("mousedown", {
    button: 0,
    clientX: g.headW / 2,
    clientY: g.theadH / 2,
    preventDefault() {},
    stopPropagation() {},
  });
  await flush();
  const sel = calls.find((c) => c.invokeCmd === "select_cell" || c.args.cmd === "cell.select");
  assert.ok(sel);
  assert.deepEqual(sel.args.payload, { row: 0, col: 0, rowEnd: 4, colEnd: 3 });
});

test("keyboard navigation jumps merged cells and handles Wave 2 shortcuts", async () => {
  const calls = [];
  windowTarget.__CG_MOCK_INVOKE__ = async (invokeCmd, args) => {
    calls.push(args);
    const p = args.payload || {};
    if (args.cmd === "cell.select") {
      state.snap.selR0 = Math.min(p.row, p.rowEnd ?? p.row);
      state.snap.selR1 = Math.max(p.row, p.rowEnd ?? p.row);
      state.snap.selC0 = Math.min(p.col, p.colEnd ?? p.col);
      state.snap.selC1 = Math.max(p.col, p.colEnd ?? p.col);
      state.snap.activeRow = p.activeRow ?? p.row;
      state.snap.activeCol = p.activeCol ?? p.col;
    }
    return { ok: true, message: "", snapshot: state.snap };
  };
  ui.render = () => {};
  state.modal = null;
  state.backstage = false;
  state.editing = null;
  state.snap = makeSnapshot({
    activeRow: 0,
    activeCol: 0,
    selR0: 0,
    selC0: 0,
    selR1: 0,
    selC1: 0,
    cells: [{ row: 0, col: 0, raw: "Merged", display: "Merged", mergedSpan: [3, 2] }],
  });

  // Down from merged A1:B3 must land on row 3 (outside merge).
  fireKey({ key: "ArrowDown" });
  await flush();
  assert.equal(state.snap.activeRow, 3);

  // Right from merged A1:B3 must land on col 2 (outside merge).
  state.snap.activeRow = 0;
  state.snap.activeCol = 0;
  state.snap.selR0 = 0;
  state.snap.selC0 = 0;
  state.snap.selR1 = 0;
  state.snap.selC1 = 0;
  fireKey({ key: "ArrowRight" });
  await flush();
  assert.equal(state.snap.activeCol, 2);

  // Ctrl+Shift+Z -> redo, Ctrl+D -> fill_down, Ctrl+R -> fill_right, Alt+= -> autosum, Ctrl+~ -> show_formulas.
  calls.length = 0;
  fireKey({ key: "z", ctrlKey: true, shiftKey: true });
  fireKey({ key: "d", ctrlKey: true });
  fireKey({ key: "r", ctrlKey: true });
  fireKey({ key: "=", altKey: true });
  fireKey({ key: "~", ctrlKey: true, code: "Backquote" });
  fireKey({ key: ";", ctrlKey: true, code: "Semicolon" });
  fireKey({ key: ":", ctrlKey: true, shiftKey: true, code: "Semicolon" });
  await flush();
  const cmds = calls.map((c) => c.cmd);
  assert.ok(cmds.includes("home.redo"));
  assert.ok(cmds.includes("home.fill_down"));
  assert.ok(cmds.includes("home.fill_right"));
  assert.ok(cmds.includes("home.autosum"));
  assert.ok(cmds.includes("formulas.show_formulas"));
  const cellSets = calls.filter((c) => c.cmd === "cell.set");
  assert.equal(cellSets.length, 2);
  assert.match(cellSets[0].payload.value, /^\d{4}-\d{2}-\d{2}$/);
  assert.match(cellSets[1].payload.value, /^\d{2}:\d{2}$/);
  assert.equal(cellSets[0].payload.sheet, "Sheet1");

  // Tab/Enter cycling inside multi-cell selection.
  state.snap.selR0 = 1;
  state.snap.selC0 = 1;
  state.snap.selR1 = 2;
  state.snap.selC1 = 2;
  state.snap.activeRow = 1;
  state.snap.activeCol = 1;
  fireKey({ key: "Tab" });
  await flush();
  assert.deepEqual([state.snap.activeRow, state.snap.activeCol], [1, 2]);
  fireKey({ key: "Tab" });
  await flush();
  assert.deepEqual([state.snap.activeRow, state.snap.activeCol], [2, 1]);
  fireKey({ key: "Enter" });
  await flush();
  assert.deepEqual([state.snap.activeRow, state.snap.activeCol], [1, 2]);
});

test("row/col context menu includes Unhide when hidden rows/cols exist", () => {
  state.snap = makeSnapshot({ hiddenRows: [2], hiddenCols: [1] });
  state.ctxMenu = { x: 40, y: 80, kind: "row", index: 1 };
  assert.match(renderContextMenu(), /home\.unhide_row/);
  state.ctxMenu = { x: 80, y: 40, kind: "col", index: 0 };
  assert.match(renderContextMenu(), /home\.unhide_col/);
  state.ctxMenu = null;
});

test("overlay z-index keeps trace and draw overlays above selected chart", () => {
  const css = fs.readFileSync("crates/cleargrid-studio/ui/styles.css", "utf8");
  const getZ = (sel) => {
    const m = css.match(new RegExp(`${sel.replace(/\./g, "\\.")}\\s*\\{[^}]*z-index:\\s*(\\d+)`));
    assert.ok(m, `z-index not found for ${sel}`);
    return Number(m[1]);
  };
  const chartSelZ = getZ(".chart-card.selected");
  const traceZ = getZ(".trace-sticky-layer");
  const drawZ = getZ(".draw-overlay");
  assert.ok(traceZ > chartSelZ, `trace (${traceZ}) must be above selected chart (${chartSelZ})`);
  assert.ok(drawZ > chartSelZ, `draw (${drawZ}) must be above selected chart (${chartSelZ})`);
});
