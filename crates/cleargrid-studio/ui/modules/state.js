// ClearGrid Studio — Shared state, IPC wrapper, view/i18n helpers, and cell utilities
export const { esc, ic, brText, renderBackstage, renderPivotPane, renderBottomDrawer, renderChartSvg } = window.CG_VIEWS;
export const t = (key, vars) => (window.CG_I18N ? window.CG_I18N.makeT(state.snap)(key, vars) : key);
export const invoke = (cmd, args) => {
  const tauriInvoke =
    (window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke) ||
    (window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke);
  if (tauriInvoke) {
    return tauriInvoke(cmd, args || {});
  }
  // Headless DOM verification bridge (only populated by automated browser test harness)
  if (window.__CG_MOCK_INVOKE__) return window.__CG_MOCK_INVOKE__(cmd, args || {});
  return Promise.reject(new Error("Tauri IPC unavailable"));
};

// Registered by app.js entrypoint to keep the module dependency graph strictly acyclic.
export const ui = {
  render: () => {},
  syncOverlays: () => {},
  drawTraceArrows: () => {},
  scheduleCanvasDraw: () => {},
  flushPendingEdit: () => {},
};

export const state = {
  snap: null,
  i18n: null, // { locale, locales, uiStrings } fetched once via get_i18n()
  tab: "Home",
  backstage: false,
  backstagePage: "home",
  optionsCat: 0,
  recentTab: "recent",
  recentQuery: "",
  drawer: null, // "pr" | "xray" | "sql"
  xray: null,
  xrayTab: "trace",
  modal: null, // "format" | "fn" | "palette" | "find" | "comment" | "link" | "symbol" | "condfmt" | "names" | "goalseek" | "textcols" | "help" | "paste_special" | "input"
  inputPrompt: null, // { kind, title, label, value, sheet, row, col }
  unsavedConfirm: null, // { cmd, payload, message }
  selAnchor: null, // { sheet, row, col } fixed anchor for Shift+Arrow range selection
  selFocus: null, // { sheet, row, col } moving extent for Shift+Arrow range selection
  inputMode: "ready", // "ready" | "enter" | "edit" | "point"
  pointRefRange: null, // { inputId, start, end, value, sheet, r0, c0 } active ref token in point mode
  editing: null, // { sheet, row, col, text, entryMode: "enter"|"edit", wrap?: boolean }
  pendingCommit: null, // promise for an in-flight edit commit
  optimisticActive: null, // local { row, col, rowEnd, colEnd, activeRow?, activeCol? } selection until cell.select IPC resolves
  optimisticSeq: 0,
  suppressGridClick: false, // ignore the synthetic click fired after a drag-selection mouseup
  suppressGridClickTimer: null,
  suppressNextClick: false, // canvas click consumed by a drag/resize/handle gesture
  suppressFxBlur: false, // transient guard while interacting with canvas/fx buttons/sheet tabs
  lastColResizeClick: { col: -1, ts: 0 },
  lastRowResizeClick: { row: -1, ts: 0 },
  formulaCell: null, // { sheet, row, col } target captured when formula bar gains focus
  fxOriginal: null,
  formulaPending: null, // { sheet, row, col, value, original } synchronous formula-bar commit
  fnAcSeq: 0, // invalidates stale async autocomplete lookups
  fnSearchSeq: 0, // invalidates stale function-search responses
  tabAnchorCol: null,
  draggingSel: null, // { r0, c0, r1, c1 }
  copyRange: null, // { sheet, r0, c0, r1, c1 }
  cutMode: false, // true when copyRange originated from home.cut (deferred delete on paste)
  formulaFocused: false,
  fnAc: null, // { items, idx, sig, x, y }
  ctxMenu: null, // { x, y }
  ctxPasteSub: false,
  pastePop: null, // { x, y }
  dvPop: null, // { row, col, x, y, items }
  dvError: null, // { row, col, addr, attempted, previous, rule, message }
  dvHelpOpen: false,
  colorPop: null, // { kind: "bg"|"fg"|"border", x, y }
  filterPop: null, // { col, x, y }
  fltSearch: "",
  fltDraftHidden: null, // Set of hidden values for open filter popover
  fltSubmenu: false,
  fltCondDraft: null, // { op, value, value2 }
  borderPop: null, // { x, y }
  borderSubmenu: null, // "color" | "style" | null
  borderLineStyle: "thin",
  borderLineColor: "#1E293B",
  borderDrawMode: null, // null | "pencil" | "grid" | "eraser"
  borderDrawDrag: null, // { r0, c0, r1, c1 }
  lastBorderStyle: "all",
  lastBgColor: "#FEF08A",
  lastFgColor: "#DC2626",
  lastMergeMode: "merge_center",
  numFmtPop: null, // { x, y }
  freezePop: null, // { x, y }
  mergePop: null, // { x, y }
  psDraft: { mode: "all", operation: "none", skipBlanks: false, transpose: false },
  fmtDraft: null,
  palHexOpen: false,
  palHexValue: "#0F7643",
  sheetListOpen: false,
  gridScrollTop: 0,
  gridScrollLeft: 0,
  selectedChart: null, // chart id with selection frame / resize handles
  lastRStart: -1,
  lastREnd: -1,
  lastCStart: -1,
  lastCEnd: -1,
  lastCopyTsv: "",
  virtualMeta: null,
  colResizePreview: null, // { col, width }
  rowResizePreview: null, // { row, height }
  fillPreviewRange: null, // { r0, c0, r1, c1 }
  commands: [],
  fnResults: [],
  fnQuery: "SUM",
  fnCat: "All",
  fnSelected: "SUMIFS",
  paletteQuery: "",
  findQuery: "",
  findReplace: "",
  findCaseSensitive: false,
  findSearchIn: "both",
  findIndex: -1,
  findMatches: [],
  fmtTab: "Number",
  fmtCat: "Custom",
  fmtCustom: "#,##0;[Red]-#,##0",
  sqlDraft: { name: "", targetSheet: "SQL", query: "SELECT * FROM Budget LIMIT 10" },
  toastTimer: null,
};

export function colLetters(col) {
  let s = "", c = col + 1;
  while (c > 0) { const rem = (c - 1) % 26; s = String.fromCharCode(65 + rem) + s; c = Math.floor((c - 1) / 26); }
  return s;
}

export function parseRefToken(tok) {
  const clean = tok.replace(/\$/g, "");
  const parts = clean.split(":");
  const p1 = parts[0].match(/^([A-Za-z]+)(\d+)$/);
  if (!p1) return null;
  const toCol = (s) => { let c = 0; for (const ch of s.toUpperCase()) c = c * 26 + (ch.charCodeAt(0) - 64); return c - 1; };
  const r0 = Number(p1[2]) - 1, c0 = toCol(p1[1]);
  if (parts[1]) {
    const p2 = parts[1].match(/^([A-Za-z]+)(\d+)$/);
    if (p2) return { r0: Math.min(r0, Number(p2[2]) - 1), c0: Math.min(c0, toCol(p2[1])), r1: Math.max(r0, Number(p2[2]) - 1), c1: Math.max(c0, toCol(p2[1])) };
  }
  return { r0, c0, r1: r0, c1: c0 };
}

export function showToast(msg) {
  const el = document.getElementById("toast");
  if (!el || !msg) return;
  el.textContent = msg;
  el.classList.add("show");
  clearTimeout(state.toastTimer);
  state.toastTimer = setTimeout(() => el.classList.remove("show"), 2000);
}

export function applyThemeAndLocale() {
  if (!state.snap) return;
  const html = document.documentElement;
  const t = state.snap.settings.theme;
  const isDark = t === "dark" || (t === "system" && window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches);
  html.classList.toggle("dark", isDark);
  html.classList.toggle("high-contrast", !!state.snap.settings.highContrast);
  html.classList.toggle("reduced-motion", !!state.snap.settings.reducedMotion);
  html.classList.toggle("a11y-hints", !!state.snap.settings.a11yHints);
  html.dir = state.snap.locale.direction === "rtl" ? "rtl" : "ltr";
  html.lang = state.snap.locale.code || "en";
  const winTitle = `ClearGrid Studio — ${state.snap.fileName}`;
  document.title = winTitle;
  if (window.__TAURI__?.core?.invoke || window.__TAURI_INTERNALS__?.invoke) {
    invoke("set_window_title", { title: winTitle }).catch(() => {});
  }
}

export function localizedStatus(msg) {
  if (!msg) return "";
  const code = (state.snap && state.snap.locale && state.snap.locale.code) || "en";
  if (msg === "Ready") return t("status_ready");
  if (msg === "Options saved") return t("opt_saved");
  if (msg.startsWith("Language set to ") && state.snap && state.snap.locale) {
    return t("lang_set_toast", { name: state.snap.locale.nativeName });
  }
  if (code === "ru") {
    if (msg === "Options reset to defaults") return "Параметры сброшены по умолчанию";
    if (msg === "AutoSave ON") return "Автосохранение ВКЛ";
    if (msg === "AutoSave OFF") return "Автосохранение ВЫКЛ";
    if (msg === "Removed trace arrows") return "Стрелки трассировки удалены";
    if (msg.startsWith("Switched to ")) return "Лист: " + msg.slice(12);
    if (msg.startsWith("Tracing ")) return "Трассировка: " + msg.slice(8);
    if (msg.startsWith("Inserted ")) return "Добавлено: " + msg.slice(9);
    if (msg.startsWith("Built Pivot Summary")) return "Сводная таблица построена";
    if (msg.startsWith("PivotTable Fields opened")) return "Поля сводной открыты";
    if (msg.startsWith("PivotTable Fields closed")) return "Поля сводной закрыты";
    if (msg.startsWith("Saved ")) return "Сохранено: " + msg.slice(6);
    if (msg.startsWith("Opened ")) return "Открыто: " + msg.slice(7);
    if (msg.startsWith("Created ")) return "Создано: " + msg.slice(8);
    if (msg.startsWith("Unknown command: ")) return "Неизвестная команда: " + msg.slice(17);
    if (msg.startsWith("Error: ")) return "Ошибка: " + msg.slice(7);
  } else if (code === "uk") {
    if (msg === "Options reset to defaults") return "Параметри скинуто за замовчуванням";
    if (msg === "AutoSave ON") return "Автозбереження УВІМК";
    if (msg === "AutoSave OFF") return "Автозбереження ВИМК";
    if (msg === "Removed trace arrows") return "Стрілки трасування прибрано";
    if (msg.startsWith("Switched to ")) return "Аркуш: " + msg.slice(12);
    if (msg.startsWith("Tracing ")) return "Трасування: " + msg.slice(8);
    if (msg.startsWith("Inserted ")) return "Додано: " + msg.slice(9);
    if (msg.startsWith("Built Pivot Summary")) return "Зведену таблицю побудовано";
    if (msg.startsWith("PivotTable Fields opened")) return "Поля зведеної відкрито";
    if (msg.startsWith("PivotTable Fields closed")) return "Поля зведеної закрито";
    if (msg.startsWith("Saved ")) return "Збережено: " + msg.slice(6);
    if (msg.startsWith("Opened ")) return "Відкрито: " + msg.slice(7);
    if (msg.startsWith("Created ")) return "Створено: " + msg.slice(8);
    if (msg.startsWith("Unknown command: ")) return "Невідома команда: " + msg.slice(17);
    if (msg.startsWith("Error: ")) return "Помилка: " + msg.slice(7);
  }
  return msg;
}

export function closePopups() {
  state.filterPop = null;
  state.fltSubmenu = false;
  state.fltCondDraft = null;
  state.fltDraftHidden = null;
  state.ctxMenu = null;
  state.ctxPasteSub = false;
  state.pastePop = null;
  state.dvPop = null;
  state.colorPop = null;
  state.borderPop = null;
  state.borderSubmenu = null;
  state.numFmtPop = null;
  state.freezePop = null;
  state.mergePop = null;
  state.palHexOpen = false;
  state.sheetListOpen = false;
}

export function parseRangeJs(rng) {
  const clean = String(rng || "").trim();
  if (!clean) return null;
  const body = clean.includes("!") ? clean.slice(clean.lastIndexOf("!") + 1) : clean;
  return parseRefToken(body);
}

export function isCellInMerge(snap, r, c) {
  if (!snap || !snap.cells) return false;
  for (const cell of snap.cells) {
    if (cell.mergedSpan) {
      const [rs, cs] = cell.mergedSpan;
      if (r >= cell.row && r < cell.row + rs && c >= cell.col && c < cell.col + cs) return true;
    }
  }
  return false;
}

export function activeNumericValue() {
  const ac = activeCell();
  if (!ac) return { hasNum: false, num: NaN, raw: "" };
  const candidates = [ac.display, ac.raw];
  for (const c of candidates) {
    if (c == null) continue;
    const cleaned = String(c).trim().replace(/^\$\s*/, "").replace(/,/g, "");
    if (!cleaned) continue;
    if (cleaned.endsWith("%")) {
      const n = Number(cleaned.slice(0, -1));
      if (Number.isFinite(n)) return { hasNum: true, num: n / 100, raw: ac.raw || "" };
    }
    const n = Number(cleaned);
    if (Number.isFinite(n)) return { hasNum: true, num: n, raw: ac.raw || "" };
  }
  return { hasNum: false, num: NaN, raw: ac.raw || "" };
}

export function clampPopupPos(x, y, popW, popH) {
  const pad = 8;
  const vw = window.innerWidth || 1280;
  const vh = window.innerHeight || 720;
  const left = Math.max(pad, Math.min(x, vw - popW - pad));
  const top = Math.max(pad, Math.min(y, vh - popH - pad));
  return { left, top };
}

export function cellMap() {
  const map = new Map();
  if (!state.snap) return map;
  for (const c of state.snap.cells) map.set(`${c.row}:${c.col}`, c);
  return map;
}

export function activeCell() {
  if (!state.snap) return null;
  return state.snap.cells.find((c) => c.row === state.snap.activeRow && c.col === state.snap.activeCol) || null;
}

// Strict allow-list for CSS color values interpolated into style attributes.
export function safeCssColor(value) {
  const s = String(value == null ? "" : value).trim();
  if (!s) return "";
  const ok = /^(?:#(?:[0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})|rgba?\(\s*\d{1,3}%?\s*,\s*\d{1,3}%?\s*,\s*\d{1,3}%?\s*(?:,\s*(?:0|1|0?\.\d+)\s*)?\)|hsla?\(\s*\d{1,3}(?:deg)?\s*,\s*\d{1,3}%\s*,\s*\d{1,3}%\s*(?:,\s*(?:0|1|0?\.\d+)\s*)?\)|[a-zA-Z]{3,20})$/.test(s);
  return ok ? s : "";
}

// Font family names are single-quoted in CSS, so reject quote/escape/declaration delimiters.
export function safeCssFontFamily(value) {
  const s = String(value == null ? "" : value).trim();
  if (!s || s.length > 128) return "";
  if (/["'`\\;{}<>()\r\n]/.test(s)) return "";
  return s;
}
