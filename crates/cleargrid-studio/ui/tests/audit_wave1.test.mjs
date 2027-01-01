// Regression tests for ClearGrid Studio audit wave 1 fixes.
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

const elements = new Map();
const documentMock = {
  title: "",
  documentElement: { classList: { contains: () => false, toggle: () => {} } },
  getElementById(id) {
    if (id === "grid-scroll") return { scrollLeft: 0, scrollTop: 0, clientWidth: 1000, clientHeight: 700 };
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
const { bindGlobalKeyboard } = await import("../modules/events_keyboard.js");
const { renderContextMenu, renderCtxPasteSubmenu } = await import("../modules/popovers.js");
const { renderModal } = await import("../modules/modals.js");
const { bindMenusAndDialogs } = await import("../modules/events_menus.js");
const { runCmd } = await import("../modules/bridge.js");

function makeSnapshot(overrides = {}) {
  return Object.assign({
    fileName: "Wave1.xlsx",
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
    activeRow: 2,
    activeCol: 2,
    selR0: 2,
    selC0: 2,
    selR1: 2,
    selC1: 2,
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

test("Shift+ArrowUp and Shift+ArrowLeft preserve anchor and expand range", async () => {
  const calls = [];
  windowTarget.__CG_MOCK_INVOKE__ = async (cmd, args) => {
    calls.push({ cmd, args });
    const p = args.payload || {};
    const r = p.row ?? state.snap.activeRow;
    const c = p.col ?? state.snap.activeCol;
    const r2 = p.rowEnd ?? r;
    const c2 = p.colEnd ?? c;
    return {
      ok: true,
      message: "",
      snapshot: makeSnapshot({
        activeRow: r,
        activeCol: c,
        selR0: Math.min(r, r2),
        selR1: Math.max(r, r2),
        selC0: Math.min(c, c2),
        selC1: Math.max(c, c2),
      }),
    };
  };
  state.snap = makeSnapshot({ activeRow: 2, activeCol: 2, selR0: 2, selR1: 2, selC0: 2, selC1: 2 });
  state.selAnchor = null;
  state.selFocus = null;
  state.modal = null;
  state.backstage = false;
  state.editing = null;
  ui.render = () => {};

  fireKey({ key: "ArrowUp", shiftKey: true });
  await new Promise((r) => setTimeout(r, 10));
  assert.deepEqual([state.snap.selR0, state.snap.selR1, state.snap.selC0, state.snap.selC1], [1, 2, 2, 2]);

  fireKey({ key: "ArrowUp", shiftKey: true });
  await new Promise((r) => setTimeout(r, 10));
  assert.deepEqual([state.snap.selR0, state.snap.selR1, state.snap.selC0, state.snap.selC1], [0, 2, 2, 2]);

  fireKey({ key: "ArrowLeft", shiftKey: true });
  await new Promise((r) => setTimeout(r, 10));
  assert.deepEqual([state.snap.selR0, state.snap.selR1, state.snap.selC0, state.snap.selC1], [0, 2, 1, 2]);
});

test("renderCtxPasteSubmenu renders paste-gallery-pop outside ctx-wrap", () => {
  state.snap = makeSnapshot();
  state.ctxMenu = { x: 200, y: 150 };
  state.ctxPasteSub = true;
  const ctxHtml = renderContextMenu();
  const subHtml = renderCtxPasteSubmenu();
  assert.equal(ctxHtml.includes("paste-gallery-pop"), false);
  assert.equal(subHtml.includes("paste-gallery-pop"), true);
});

test("unsaved confirmation modal retries pending command with force: true on Discard", async () => {
  const calls = [];
  windowTarget.__CG_MOCK_INVOKE__ = async (cmd, args) => {
    calls.push({ cmd, args });
    if (args.cmd === "file.open" && !(args.payload && args.payload.force)) {
      return {
        ok: false,
        message: "Unsaved changes.",
        snapshot: makeSnapshot({ dirty: true }),
        data: { needsConfirmation: true, reason: "unsaved_changes", command: "file.open" },
      };
    }
    return { ok: true, message: "Opened", snapshot: makeSnapshot({ dirty: false, fileName: "Next.xlsx" }) };
  };
  state.snap = makeSnapshot({ dirty: true });
  state.modal = null;
  state.unsavedConfirm = null;
  ui.render = () => {};

  await runCmd("file.open", { path: "Next.xlsx" });
  assert.equal(state.modal, "unsaved_confirm");
  const html = renderModal();
  assert.equal(html.includes("btn-unsaved-save"), true);
  assert.equal(html.includes("btn-unsaved-discard"), true);
  assert.equal(html.includes("btn-unsaved-cancel"), true);

  const discardBtn = {};
  elements.set("btn-unsaved-discard", discardBtn);
  bindMenusAndDialogs((id) => elements.get(id) || null);
  await discardBtn.onclick({ stopPropagation() {} });
  assert.equal(state.modal, null);
  assert.equal(state.unsavedConfirm, null);
  assert.equal(calls.at(-1).args.payload.force, true);
});

test("Ctrl+B/I/U do not fire in inputs; Ctrl+S/O/B/I/U do not fire over modals or Backstage", async () => {
  const calls = [];
  windowTarget.__CG_MOCK_INVOKE__ = async (cmd, args) => {
    calls.push(args.cmd);
    return { ok: true, message: "", snapshot: makeSnapshot() };
  };
  state.snap = makeSnapshot();
  state.modal = null;
  state.backstage = false;
  ui.render = () => {};

  for (const key of ["b", "i", "u"]) {
    const prevented = fireKey({ key, ctrlKey: true, target: { tagName: "INPUT", isContentEditable: false } });
    assert.equal(prevented, false);
  }
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(calls.length, 0);

  state.modal = "find";
  for (const key of ["s", "o", "b", "i", "u"]) {
    const prevented = fireKey({ key, ctrlKey: true, target: { tagName: "INPUT", isContentEditable: false } });
    assert.equal(prevented, false);
  }
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(calls.length, 0);

  state.modal = null;
  state.backstage = true;
  for (const key of ["s", "o", "b", "i", "u"]) {
    const prevented = fireKey({ key, ctrlKey: true, target: { tagName: "DIV", isContentEditable: false } });
    assert.equal(prevented, false);
  }
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(calls.length, 0);
});
