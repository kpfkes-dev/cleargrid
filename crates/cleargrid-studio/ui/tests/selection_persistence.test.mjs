// Regression tests for ClearGrid Studio canvas selection persistence.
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
    const list = (this.listeners.get(type) || []).slice();
    for (const fn of list) fn(event);
  }
}

const canvas = new ListenerTarget();
canvas.dataset = {};
canvas.style = {};
canvas.width = 0;
canvas.height = 0;
canvas.getBoundingClientRect = () => ({ left: 0, top: 0, width: 1000, height: 700, right: 1000, bottom: 700 });

const scrollEl = { scrollLeft: 0, scrollTop: 0, clientWidth: 1000, clientHeight: 700 };
const windowTarget = new ListenerTarget();
windowTarget.innerWidth = 1280;
windowTarget.innerHeight = 800;
windowTarget.devicePixelRatio = 1;
windowTarget.CG_VIEWS = {
  esc: (v) => String(v == null ? "" : v),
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
    return null;
  },
  querySelectorAll: () => [],
};

globalThis.window = windowTarget;
globalThis.document = documentMock;
globalThis.requestAnimationFrame = windowTarget.requestAnimationFrame;
globalThis.cancelAnimationFrame = windowTarget.cancelAnimationFrame;

const { state } = await import("../modules/state.js");
const { bindCanvasGridHandlers } = await import("../modules/events_canvas.js");
const { getGridGeometry, getFillHandleRect } = await import("../modules/canvas_geometry.js");

function makeSnapshot() {
  return {
    fileName: "SelectionTest.xlsx",
    activeSheet: "Sheet1",
    sheets: [{ name: "Sheet1" }],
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
  };
}

const snap = makeSnapshot();
state.snap = snap;
state.draggingSel = null;
state.optimisticActive = null;
state.ctxMenu = null;
state.suppressGridClick = false;
state.suppressGridClickTimer = null;

const commands = [];
windowTarget.__CG_MOCK_INVOKE__ = async (invokeCmd, args) => {
  if (invokeCmd === "select_cell") {
    const payload = args.payload || {};
    commands.push({ cmd: "cell.select", payload: { ...payload } });
    const row = Number.isInteger(payload.row) ? payload.row : snap.activeRow;
    const col = Number.isInteger(payload.col) ? payload.col : snap.activeCol;
    const rowEnd = Number.isInteger(payload.rowEnd) ? payload.rowEnd : row;
    const colEnd = Number.isInteger(payload.colEnd) ? payload.colEnd : col;
    snap.activeRow = row;
    snap.activeCol = col;
    snap.selR0 = Math.min(row, rowEnd);
    snap.selR1 = Math.max(row, rowEnd);
    snap.selC0 = Math.min(col, colEnd);
    snap.selC1 = Math.max(col, colEnd);
    return {
      activeSheet: snap.activeSheet,
      activeRow: snap.activeRow,
      activeCol: snap.activeCol,
      activeAddr: "A1",
      selR0: snap.selR0,
      selC0: snap.selC0,
      selR1: snap.selR1,
      selC1: snap.selC1,
      selRange: "A1",
      activeFormula: "",
      activeDisplay: "",
      activeEvalMs: 0,
      stats: { count: 0, numCount: 0, sum: 0, average: 0, min: 0, max: 0, truncated: false },
      statusMessage: "",
    };
  }
  if (invokeCmd !== "dispatch_command") return {};
  const { cmd, payload } = args;
  commands.push({ cmd, payload: { ...payload } });
  if (cmd === "cell.select") {
    const row = Number.isInteger(payload.row) ? payload.row : snap.activeRow;
    const col = Number.isInteger(payload.col) ? payload.col : snap.activeCol;
    const rowEnd = Number.isInteger(payload.rowEnd) ? payload.rowEnd : row;
    const colEnd = Number.isInteger(payload.colEnd) ? payload.colEnd : col;
    snap.activeRow = row;
    snap.activeCol = col;
    snap.selR0 = Math.min(row, rowEnd);
    snap.selR1 = Math.max(row, rowEnd);
    snap.selC0 = Math.min(col, colEnd);
    snap.selC1 = Math.max(col, colEnd);
  }
  return { snapshot: snap, message: "" };
};

bindCanvasGridHandlers((id) => documentMock.getElementById(id));

function pointForCell(row, col) {
  const g = getGridGeometry(state.snap);
  const x = g.headW + g.colLeft[col] + g.colWArr[col] / 2 - scrollEl.scrollLeft;
  const y = g.theadH + g.rowMetrics.topOf(row) + g.rowMetrics.heightOf(row) / 2 - scrollEl.scrollTop;
  return { clientX: x, clientY: y };
}

function mouseEvent(row, col, extra = {}) {
  return {
    button: 0,
    shiftKey: false,
    detail: 1,
    preventDefault() {},
    stopPropagation() {},
    ...pointForCell(row, col),
    ...extra,
  };
}

async function flush() {
  await new Promise((resolve) => setTimeout(resolve, 0));
  await new Promise((resolve) => setTimeout(resolve, 0));
}

test("drag selection survives mouseup and the following synthetic click", async () => {
  commands.length = 0;
  state.draggingSel = null;
  state.optimisticActive = null;

  canvas.dispatch("mousedown", mouseEvent(1, 1));
  windowTarget.dispatch("mousemove", mouseEvent(2, 2));
  assert.deepEqual(state.draggingSel, { r0: 1, c0: 1, r1: 2, c1: 2 });

  windowTarget.dispatch("mouseup", {});
  // The optimistic UI selection must already be the full range after release.
  assert.equal(state.draggingSel, null);
  assert.equal(state.snap.selR0, 1);
  assert.equal(state.snap.selR1, 2);
  assert.equal(state.snap.selC0, 1);
  assert.equal(state.snap.selC1, 2);

  // Browsers emit a click right after the drag's mouseup; it must not collapse the range.
  canvas.dispatch("click", mouseEvent(2, 2));
  await flush();

  const selects = commands.filter((c) => c.cmd === "cell.select");
  assert.equal(selects.length, 1);
  assert.deepEqual(selects[0].payload, { row: 1, col: 1, rowEnd: 2, colEnd: 2 });
  assert.equal(state.snap.activeRow, 1);
  assert.equal(state.snap.activeCol, 1);
  assert.equal(state.snap.selR0, 1);
  assert.equal(state.snap.selR1, 2);
  assert.equal(state.snap.selC0, 1);
  assert.equal(state.snap.selC1, 2);
});

test("contextmenu inside the selected range preserves the range", async () => {
  commands.length = 0;
  state.ctxMenu = null;
  state.optimisticActive = null;
  state.snap.activeRow = 1;
  state.snap.activeCol = 1;
  state.snap.selR0 = 1;
  state.snap.selC0 = 1;
  state.snap.selR1 = 3;
  state.snap.selC1 = 3;

  let prevented = false;
  const ev = mouseEvent(2, 2, { preventDefault: () => { prevented = true; } });
  canvas.dispatch("contextmenu", ev);
  await flush();

  assert.equal(prevented, true);
  assert.ok(state.ctxMenu, "context menu should open");
  assert.equal(state.optimisticActive, null);
  assert.equal(commands.length, 0, "contextmenu inside selection must not dispatch cell.select");
  assert.equal(state.snap.selR0, 1);
  assert.equal(state.snap.selR1, 3);
  assert.equal(state.snap.selC0, 1);
  assert.equal(state.snap.selC1, 3);
});

test("contextmenu outside the selected range collapses selection to the clicked cell", async () => {
  commands.length = 0;
  state.ctxMenu = null;
  state.optimisticActive = null;
  state.snap.selR0 = 1;
  state.snap.selC0 = 1;
  state.snap.selR1 = 3;
  state.snap.selC1 = 3;

  canvas.dispatch("contextmenu", mouseEvent(5, 5));
  await flush();

  const selects = commands.filter((c) => c.cmd === "cell.select");
  assert.equal(selects.length, 1);
  assert.deepEqual(selects[0].payload, { row: 5, col: 5 });
  assert.equal(state.snap.selR0, 5);
  assert.equal(state.snap.selR1, 5);
  assert.equal(state.snap.selC0, 5);
  assert.equal(state.snap.selC1, 5);
  assert.ok(state.ctxMenu, "context menu should open outside the range");
});

test("H8 header click selects to actual sheet bounds", async () => {
  commands.length = 0;
  state.suppressNextClick = false;
  state.draggingSel = null;
  state.optimisticActive = null;
  state.ctxMenu = null;
  state.snap.cells = [
    { row: 5, col: 2, raw: "x", display: "x" },
    { row: 1, col: 6, raw: "y", display: "y" },
  ];
  state.snap.activeRow = 0;
  state.snap.activeCol = 0;
  state.snap.selR0 = 0;
  state.snap.selC0 = 0;
  state.snap.selR1 = 0;
  state.snap.selC1 = 0;

  const g = getGridGeometry(state.snap);
  canvas.dispatch("mousedown", mouseEvent(0, 0, {
    clientX: g.headW + g.colLeft[1] + g.colWArr[1] / 2,
    clientY: g.theadH / 2,
  }));
  await flush();
  let selects = commands.filter((c) => c.cmd === "cell.select");
  assert.equal(selects.length, 1);
  assert.deepEqual(selects[0].payload, { row: 0, col: 1, rowEnd: 5, colEnd: 1 });

  commands.length = 0;
  state.suppressNextClick = false;
  const g2 = getGridGeometry(state.snap);
  canvas.dispatch("mousedown", mouseEvent(0, 0, {
    clientX: g2.headW / 2,
    clientY: g2.theadH + g2.rowMetrics.topOf(2) + g2.rowMetrics.heightOf(2) / 2,
  }));
  await flush();
  selects = commands.filter((c) => c.cmd === "cell.select");
  assert.equal(selects.length, 1);
  assert.deepEqual(selects[0].payload, { row: 2, col: 0, rowEnd: 2, colEnd: 6 });
});

test("H8 fill handle drags upward and leftward", async () => {
  commands.length = 0;
  state.suppressNextClick = false;
  state.draggingSel = null;
  state.optimisticActive = null;
  state.editing = null;
  state.fillPreviewRange = null;
  state.snap.cells = [];
  state.snap.activeRow = 3;
  state.snap.activeCol = 3;
  state.snap.selR0 = 3;
  state.snap.selC0 = 3;
  state.snap.selR1 = 3;
  state.snap.selC1 = 3;

  const g = getGridGeometry(state.snap);
  const fh = getFillHandleRect(state.snap, g, scrollEl.scrollLeft, scrollEl.scrollTop);
  assert.ok(fh, "fill handle must be visible");
  canvas.dispatch("mousedown", {
    button: 0,
    clientX: fh.x + 3,
    clientY: fh.y + 3,
    preventDefault() {},
    stopPropagation() {},
  });
  windowTarget.dispatch("mousemove", mouseEvent(1, 1));
  assert.deepEqual(state.fillPreviewRange, { r0: 1, c0: 1, r1: 3, c1: 3 });
  windowTarget.dispatch("mouseup", {});
  await flush();

  const fills = commands.filter((c) => c.cmd === "home.fill_series");
  assert.equal(fills.length, 1);
  assert.deepEqual(fills[0].payload, { sr0: 3, sc0: 3, sr1: 3, sc1: 3, tr0: 1, tc0: 1, tr1: 3, tc1: 3 });
  assert.equal(state.fillPreviewRange, null);
});
