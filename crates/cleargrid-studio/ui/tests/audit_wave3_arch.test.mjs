// Regression tests for ClearGrid Studio Wave 3 (Architecture & Performance).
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

let computedStyleCalls = 0;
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

const classSet = new Set();
const documentMock = {
  title: "",
  documentElement: {
    style: { cssText: "" },
    classList: {
      contains: (c) => classSet.has(c),
      toggle: (c, force) => (force ? classSet.add(c) : classSet.delete(c)),
    },
  },
  getElementById(id) {
    if (id === "grid-canvas") return canvas;
    if (id === "grid-scroll") return scrollEl;
    return elements.get(id) || null;
  },
  querySelectorAll: () => [],
  querySelector: () => null,
  addEventListener: () => {},
};

globalThis.window = windowTarget;
globalThis.document = documentMock;
globalThis.getComputedStyle = () => {
  computedStyleCalls += 1;
  return { getPropertyValue: () => "" };
};
globalThis.requestAnimationFrame = windowTarget.requestAnimationFrame;
globalThis.cancelAnimationFrame = windowTarget.cancelAnimationFrame;

const { state, ui } = await import("../modules/state.js");
const { getGridGeometry, readThemeTokens, invalidateCanvasCache } = await import("../modules/canvas_geometry.js");
const { executeCmd } = await import("../modules/bridge.js");
const { bindGlobalListeners } = await import("../modules/events.js");

bindGlobalListeners();

function makeSnapshot(overrides = {}) {
  return Object.assign({
    fileName: "Wave3.xlsx",
    activeSheet: "Sheet1",
    sheets: [{ name: "Sheet1" }],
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
    contentGeneration: 1,
    activeRow: 0,
    activeCol: 0,
    activeAddr: "A1",
    selR0: 0,
    selC0: 0,
    selR1: 0,
    selC1: 0,
    selRange: "A1",
    activeFormula: "",
    activeDisplay: "",
    activeEvalMs: 0,
    cells: [{ row: 0, col: 0, raw: "Hello", display: "Hello", kind: "text" }],
    rowHeights: {},
    colWidths: {},
    hiddenRows: [],
    hiddenCols: [],
    filterColumns: [],
    dataValidations: [],
    freezeRows: 0,
    freezeCols: 0,
    stats: { count: 1, numCount: 0, sum: 0, average: 0, min: 0, max: 0, truncated: false },
    statusMessage: "Ready",
  }, overrides);
}

test("buildGeometry cache survives selection/active changes", () => {
  invalidateCanvasCache();
  const s = makeSnapshot();
  state.snap = s;
  const g1 = getGridGeometry(s);
  const s2 = Object.assign({}, s, { activeRow: 5, activeCol: 3, selR0: 5, selC0: 3, selR1: 7, selC1: 4 });
  const g2 = getGridGeometry(s2);
  assert.equal(g1, g2, "geometry cache must be reused when only selection/active changed");
});

test("readThemeTokens caches getComputedStyle per theme key", () => {
  invalidateCanvasCache();
  computedStyleCalls = 0;
  const t1 = readThemeTokens();
  const t2 = readThemeTokens();
  assert.equal(t1, t2);
  assert.equal(computedStyleCalls, 1, "getComputedStyle must only be called once while theme unchanged");
  classSet.add("dark");
  const t3 = readThemeTokens();
  assert.notEqual(t3, t1);
  assert.equal(computedStyleCalls, 2, "getComputedStyle must re-run when theme flips");
  classSet.delete("dark");
});

test("select_cell delta IPC updates selection/stats without replacing cells array", async () => {
  const cells = [{ row: 0, col: 0, raw: "10", display: "10", kind: "number" }];
  state.snap = makeSnapshot({ cells });
  let selCalls = 0;
  windowTarget.__CG_MOCK_INVOKE__ = async (invokeCmd, args) => {
    if (invokeCmd === "select_cell") {
      selCalls += 1;
      return {
        activeSheet: "Sheet1",
        activeRow: args.payload.row,
        activeCol: args.payload.col,
        activeAddr: "B3",
        selR0: args.payload.row,
        selC0: args.payload.col,
        selR1: args.payload.row,
        selC1: args.payload.col,
        selRange: "B3",
        activeFormula: "=1+2",
        activeDisplay: "3",
        activeEvalMs: 0.05,
        stats: { count: 1, numCount: 1, sum: 3, average: 3, min: 3, max: 3, truncated: false },
        statusMessage: "Selected B3",
      };
    }
    throw new Error(`unexpected IPC: ${invokeCmd}`);
  };
  let fastCalled = 0;
  ui.renderSelection = () => { fastCalled += 1; };
  await executeCmd("cell.select", { row: 2, col: 1 }, { silent: true }, state.optimisticSeq);
  assert.equal(selCalls, 1);
  assert.equal(fastCalled, 1);
  assert.equal(state.snap.cells, cells, "cells array identity must stay unchanged on select_cell");
  assert.equal(state.snap.activeAddr, "B3");
  assert.equal(state.snap.stats.min, 3);
  assert.equal(state.snap.stats.max, 3);
  // Language switch fetches get_i18n once and updates state.i18n bundle
  let i18nCalls = 0;
  windowTarget.__CG_MOCK_INVOKE__ = async (invokeCmd) => {
    if (invokeCmd === "dispatch_command") {
      return {
        ok: true,
        message: "Language set to ru",
        snapshot: makeSnapshot({ locale: { code: "ru", direction: "ltr" } }),
      };
    }
    if (invokeCmd === "get_i18n") {
      i18nCalls += 1;
      return {
        locale: { code: "ru", direction: "ltr" },
        locales: [{ code: "en" }, { code: "ru" }],
        uiStrings: { tab_file: "Файл" },
      };
    }
    throw new Error(`unexpected IPC: ${invokeCmd}`);
  };
  await executeCmd("settings.language", { code: "ru" }, { silent: true }, state.optimisticSeq);
  assert.equal(i18nCalls, 1, "settings.language must call get_i18n exactly once");
  assert.equal(state.i18n.locale.code, "ru");
  assert.equal(state.i18n.uiStrings.tab_file, "Файл");
});

test("global paste listener ignores contentEditable targets", () => {
  let called = 0;
  windowTarget.__CG_MOCK_INVOKE__ = async () => { called += 1; return {}; };
  state.backstage = false;
  state.modal = null;
  let prevented = false;
  windowTarget.dispatch("paste", {
    target: { tagName: "DIV", isContentEditable: true },
    clipboardData: { getData: () => "foo\tbar" },
    preventDefault() { prevented = true; },
  });
  assert.equal(prevented, false);
  assert.equal(called, 0);
});

test("Ctrl+H opens Find & Replace modal", () => {
  state.modal = null;
  state.backstage = false;
  ui.render = () => {};
  let prevented = false;
  windowTarget.dispatch("keydown", {
    key: "h",
    ctrlKey: true,
    metaKey: false,
    shiftKey: false,
    altKey: false,
    isComposing: false,
    keyCode: 0,
    target: { tagName: "DIV", isContentEditable: false },
    preventDefault() { prevented = true; },
  });
  assert.equal(prevented, true);
  assert.equal(state.modal, "find");
});

test("left click on canvas closes context menu & paste submenu and syncs overlays", async () => {
  const { bindCanvasGridHandlers } = await import("../modules/events_canvas.js");
  bindCanvasGridHandlers((id) => documentMock.getElementById(id));
  state.snap = makeSnapshot();
  state.ctxMenu = { x: 100, y: 100 };
  state.ctxPasteSub = true;
  let synced = 0;
  ui.syncOverlays = () => { synced += 1; };
  canvas.dispatch("mousedown", {
    button: 0,
    clientX: 120,
    clientY: 60,
    preventDefault() {},
    stopPropagation() {},
  });
  assert.equal(state.ctxMenu, null, "ctxMenu must close on left-click on canvas");
  assert.equal(state.ctxPasteSub, false, "ctxPasteSub must close on left-click on canvas");
  assert.equal(synced, 1, "syncOverlays must be called to remove menu from DOM");
  windowTarget.dispatch("mouseup", {});
});
