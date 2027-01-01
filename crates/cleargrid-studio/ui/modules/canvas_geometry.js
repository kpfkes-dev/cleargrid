// ClearGrid Studio — Canvas grid geometry, theme tokens, caching, auto-scroll, and hit-testing
import { state } from "./state.js";
import { findDvRule } from "./data_validation.js";

export const HEAD_W = 38;
export const THEAD_H = 22;
export const MAX_EXCEL_ROWS = 1048576;
export const MAX_EXCEL_COLS = 16384;
export const MAX_SIZER_PX = 30000000;

let cachedGeo = null;
let cachedGeoKey = {
  cells: null,
  colWidths: null,
  rowHeights: null,
  hiddenRows: null,
  hiddenCols: null,
  freezeRows: -1,
  freezeCols: -1,
  scale: -1,
  showHeadings: null,
  generation: -1,
};
let cachedTokensKey = "";
let cachedTokens = null;

export function parseCssColorToRgb(color) {
  const s = String(color || "").trim();
  if (!s) return null;
  if (s.startsWith("#")) {
    let hex = s.slice(1);
    if (hex.length === 3 || hex.length === 4) {
      hex = hex[0] + hex[0] + hex[1] + hex[1] + hex[2] + hex[2];
    }
    if (hex.length >= 6) {
      const n = parseInt(hex.slice(0, 6), 16);
      if (Number.isFinite(n)) return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
    }
  }
  const m = s.match(/rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)/i);
  if (m) return [Number(m[1]), Number(m[2]), Number(m[3])];
  return null;
}

export function colorWithAlpha(color, alpha, fallback) {
  const rgb = parseCssColorToRgb(color) || parseCssColorToRgb(fallback);
  if (!rgb) return fallback || `rgba(15,118,67,${alpha})`;
  return `rgba(${rgb[0]},${rgb[1]},${rgb[2]},${alpha})`;
}

export function readThemeTokens() {
  const html = document.documentElement;
  const isDark = html.classList.contains("dark");
  const isHc = html.classList.contains("high-contrast");
  const key = `${isDark ? 1 : 0}:${isHc ? 1 : 0}:${html.style.cssText || ""}`;
  if (cachedTokens && cachedTokensKey === key) return cachedTokens;

  const cs = getComputedStyle(html);
  const v = (name, fb) => {
    const val = cs.getPropertyValue(name);
    return (val && val.trim()) || fb;
  };
  const accent = v("--accent", isDark ? "#16A34A" : "#0F7643");
  const amber = v("--amber", isDark ? "#F59E0B" : "#B45309");
  const blue = v("--blue", isDark ? "#60A5FA" : "#2563EB");
  const coral = v("--coral", isDark ? "#F87171" : "#DC2626");
  const purple = v("--purple", isDark ? "#A78BFA" : "#7C3AED");

  cachedTokensKey = key;
  cachedTokens = {
    isDark,
    isHc,
    gridBg: v("--grid-bg", isDark ? "#14171A" : "#FFFFFF"),
    gridLine: v("--grid-line", isDark ? "#282C33" : "#E5E7EB"),
    headerBg: v("--header-bg", isDark ? "#202327" : "#F8F9FB"),
    headerText: v("--header-text", isDark ? "#9BA3AF" : "#4B5563"),
    headerActiveBg: v("--header-active-bg", isDark ? "#183629" : "#E6F4EC"),
    headerActiveText: v("--header-active-text", isDark ? "#7ED99C" : "#0F7643"),
    text: v("--text", isDark ? "#E5E7EB" : "#191C1E"),
    textMuted: v("--text-muted", isDark ? "#9BA3AF" : "#5F6872"),
    accountingBorder: v("--accounting-border", isDark ? "#94A3B8" : "#475569"),
    accountingBorderStrong: v("--accounting-border-strong", isDark ? "#CBD5E1" : "#334155"),
    freezeLine: v("--freeze-line", isDark ? "#9CA3AF" : "#666666"),
    accent,
    accentSoft: v("--accent-soft", isDark ? "#163326" : "#E6F4EC"),
    chromeElev: v("--chrome-elev", isDark ? "#26292E" : "#FFFFFF"),
    inputBorder: v("--input-border", isDark ? "#3C414A" : "#D5D9E0"),
    blue,
    amber,
    coral,
    purple,
    fontUi: v("--font-ui", '"Inter", "Segoe UI", Arial, sans-serif'),
    fontMono: v("--font-mono", '"Consolas", monospace'),
    selFill: colorWithAlpha(accent, isDark ? 0.16 : 0.08, "#0F7643"),
    fillPreviewBg: colorWithAlpha(accent, isDark ? 0.18 : 0.12, "#0F7643"),
    filterRowActiveBg: colorWithAlpha(accent, isDark ? 0.22 : 0.08, "#0F7643"),
    prCellBg: colorWithAlpha(amber, 0.12, "#D97706"),
    spillChildBg: colorWithAlpha(blue, 0.05, "#2563EB"),
    accountingBg: isDark ? v("--header-bg", "#202327") : "#F8FAFC",
    activeOutline: isHc ? (isDark ? "#FDE047" : "#000000") : accent,
    activeInnerHc: isHc && !isDark ? "#FFFFFF" : "",
    handleBorder: v("--grid-bg", isDark ? "#14171A" : "#FFFFFF"),
  };
  return cachedTokens;
}

export function invalidateCanvasCache() {
  cachedGeo = null;
  cachedGeoKey = {
    cells: null,
    colWidths: null,
    rowHeights: null,
    hiddenRows: null,
    hiddenCols: null,
    freezeRows: -1,
    freezeCols: -1,
    scale: -1,
    showHeadings: null,
    generation: -1,
  };
  cachedTokens = null;
  cachedTokensKey = "";
}

export function buildRowMetrics(s, hiddenRows, numRows, scale) {
  const baseH = Math.max(1, Math.round(20 * scale));
  const specials = new Map();
  const rh = s.rowHeights || {};
  const rPreview = state.rowResizePreview;
  for (const key of Object.keys(rh)) {
    const r = Number(key);
    if (!Number.isInteger(r) || r < 0 || r >= numRows) continue;
    const custom = Number(rh[key]);
    const h = Math.max(0, Math.round((Number.isFinite(custom) && custom > 0 ? custom : 20) * scale));
    if (h !== baseH) specials.set(r, h);
  }
  if (rPreview && Number.isInteger(rPreview.row) && rPreview.row >= 0 && rPreview.row < numRows) {
    const rowsToPreview = Array.isArray(rPreview.rows) && rPreview.rows.length ? rPreview.rows : [rPreview.row];
    const ph = Math.max(16, Math.round(rPreview.height * scale));
    for (const rr of rowsToPreview) {
      if (Number.isInteger(rr) && rr >= 0 && rr < numRows && !hiddenRows.has(rr)) {
        if (ph !== baseH) specials.set(rr, ph);
        else specials.delete(rr);
      }
    }
  }
  for (const r of hiddenRows) {
    if (Number.isInteger(r) && r >= 0 && r < numRows) specials.set(r, 0);
  }
  const rows = [...specials.keys()].sort((a, b) => a - b);
  const adj = [0];
  for (const r of rows) adj.push(adj[adj.length - 1] + (specials.get(r) - baseH));
  const totalH = Math.max(0, numRows * baseH + adj[adj.length - 1]);
  const prefixAdjust = (r) => {
    const rr = Math.max(0, Math.min(numRows, r));
    let lo = 0, hi = rows.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (rows[mid] < rr) lo = mid + 1;
      else hi = mid;
    }
    return adj[lo];
  };
  const topOf = (r) => Math.max(0, r * baseH + prefixAdjust(r));
  const heightOf = (r) => (specials.has(r) ? specials.get(r) : baseH);
  const rowAtY = (y) => {
    if (numRows <= 0) return 0;
    if (y <= 0) return 0;
    if (y >= totalH) return numRows - 1;
    let lo = 0, hi = numRows - 1;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (topOf(mid + 1) <= y) lo = mid + 1;
      else hi = mid;
    }
    return lo;
  };
  const rowWindow = (scrollTop, viewH, overscanRows) => {
    const first = rowAtY(Math.max(0, scrollTop));
    const last = rowAtY(Math.max(0, scrollTop + Math.max(1, viewH) - 0.001));
    const rStart = Math.max(0, first - overscanRows);
    const rEnd = Math.min(numRows - 1, last + overscanRows);
    return {
      rStart,
      rEnd,
      topSpacerH: topOf(rStart),
      botSpacerH: Math.max(0, totalH - topOf(rEnd + 1)),
    };
  };
  return { baseH, totalH, topOf, heightOf, rowAtY, rowWindow };
}

export function buildGeometry(s) {
  const showHeadings = !(s.settings && s.settings.showHeadings === false);
  const theadH = showHeadings ? THEAD_H : 0;
  const scale = Math.max(0.05, (s.zoom || 100) / 100);
  const preview = state.colResizePreview;
  const rPreview = state.rowResizePreview;
  const hasPreview = !!(preview || rPreview);
  const gen = s.contentGeneration == null ? -1 : s.contentGeneration;

  // Reuse cached geometry when only selection/active cell changed.
  if (
    !hasPreview &&
    cachedGeo &&
    cachedGeoKey.cells === s.cells &&
    cachedGeoKey.colWidths === s.colWidths &&
    cachedGeoKey.rowHeights === s.rowHeights &&
    cachedGeoKey.hiddenRows === s.hiddenRows &&
    cachedGeoKey.hiddenCols === s.hiddenCols &&
    cachedGeoKey.freezeRows === (s.freezeRows || 0) &&
    cachedGeoKey.freezeCols === (s.freezeCols || 0) &&
    cachedGeoKey.scale === scale &&
    cachedGeoKey.showHeadings === showHeadings &&
    cachedGeoKey.generation === gen &&
    (s.activeRow || 0) < cachedGeo.numRows &&
    (s.activeCol || 0) < cachedGeo.numCols
  ) {
    return cachedGeo;
  }

  const hiddenRows = new Set(s.hiddenRows || []);
  const hiddenCols = new Set(s.hiddenCols || []);
  const clampRow = (v) => {
    const n = Number(v);
    return Number.isFinite(n) ? Math.max(0, Math.min(MAX_EXCEL_ROWS - 1, Math.floor(n))) : 0;
  };
  const clampCol = (v) => {
    const n = Number(v);
    return Number.isFinite(n) ? Math.max(0, Math.min(MAX_EXCEL_COLS - 1, Math.floor(n))) : 0;
  };
  let maxDataRow = clampRow(s.activeRow || 0);
  let maxDataCol = clampCol(s.activeCol || 0);
  const cells = s.cells || [];
  const map = new Map();
  const rowHasSubtotal = new Set();
  const MAX_EXPANDED_MERGE_CELLS = 4096;
  const mergeBackingMap = new Map(); // "r:c" -> { r0, c0, r1, c1, origin }
  const largeMerges = [];
  const mergeOrigins = new Map(); // "r0:c0" -> { r0, c0, r1, c1, origin }
  const mergeMap = {
    get(key) {
      const hit = mergeBackingMap.get(key);
      if (hit) return hit;
      if (largeMerges.length === 0) return undefined;
      const sep = key.indexOf(":");
      if (sep < 0) return undefined;
      const rr = Number(key.slice(0, sep));
      const cc = Number(key.slice(sep + 1));
      for (let m = 0; m < largeMerges.length; m++) {
        const reg = largeMerges[m];
        if (rr >= reg.r0 && rr <= reg.r1 && cc >= reg.c0 && cc <= reg.c1) {
          return reg;
        }
      }
      return undefined;
    },
    has(key) {
      return this.get(key) !== undefined;
    },
  };

  for (let i = 0; i < cells.length; i++) {
    const c = cells[i];
    if (!Number.isInteger(c.row) || !Number.isInteger(c.col) || c.row < 0 || c.col < 0 || c.row >= MAX_EXCEL_ROWS || c.col >= MAX_EXCEL_COLS) {
      continue;
    }
    if (c.row > maxDataRow) maxDataRow = c.row;
    if (c.col > maxDataCol) maxDataCol = c.col;
    map.set(`${c.row}:${c.col}`, c);
    if (c.border === "top_bottom" && /subtotal/i.test(String(c.raw || ""))) {
      rowHasSubtotal.add(c.row);
    }
    if (c.mergedSpan) {
      const rs = Math.max(1, Number(c.mergedSpan[0]) || 1);
      const cs = Math.max(1, Number(c.mergedSpan[1]) || 1);
      if (rs > 1 || cs > 1) {
        const r1 = Math.min(MAX_EXCEL_ROWS - 1, c.row + rs - 1);
        const c1 = Math.min(MAX_EXCEL_COLS - 1, c.col + cs - 1);
        const spanCells = (r1 - c.row + 1) * (c1 - c.col + 1);
        const reg = { r0: c.row, c0: c.col, r1, c1, origin: c };
        mergeOrigins.set(`${c.row}:${c.col}`, reg);
        if (spanCells <= MAX_EXPANDED_MERGE_CELLS) {
          if (reg.r1 > maxDataRow) maxDataRow = reg.r1;
          if (reg.c1 > maxDataCol) maxDataCol = reg.c1;
          for (let rr = reg.r0; rr <= reg.r1; rr++) {
            for (let cc = reg.c0; cc <= reg.c1; cc++) {
              mergeBackingMap.set(`${rr}:${cc}`, reg);
            }
          }
        } else {
          largeMerges.push(reg);
        }
      }
    }
  }

  const numRows = Math.min(MAX_EXCEL_ROWS, Math.max(1000, maxDataRow + 50));
  const numCols = Math.min(MAX_EXCEL_COLS, Math.max(50, maxDataCol + 8));
  const rowDigits = String(numRows).length;
  const headW = showHeadings ? Math.max(HEAD_W, Math.round(rowDigits * 7.5 + 14)) : 0;
  const freezeRows = Math.max(0, Math.min(s.freezeRows || 0, numRows));
  const freezeCols = Math.max(0, Math.min(s.freezeCols || 0, numCols));

  const colWArr = new Array(numCols);
  const colLeft = new Array(numCols + 1);
  let xAcc = 0;
  const previewCols = preview
    ? (Array.isArray(preview.cols) && preview.cols.length ? new Set(preview.cols) : new Set([preview.col]))
    : null;
  for (let c = 0; c < numCols; c++) {
    let baseW = (s.colWidths && s.colWidths[c]) || 92;
    if (previewCols && previewCols.has(c)) baseW = preview.width;
    const w = hiddenCols.has(c) ? 0 : Math.round(baseW * scale);
    colWArr[c] = w;
    colLeft[c] = xAcc;
    xAcc += w;
  }
  colLeft[numCols] = xAcc;
  const totalColsW = xAcc;
  const totalTableW = headW + totalColsW;

  const rowMetrics = buildRowMetrics(s, hiddenRows, numRows, scale);
  const frozenW = colLeft[freezeCols] || 0;
  const frozenH = rowMetrics.topOf(freezeRows);

  const colAtX = (docX) => {
    if (numCols <= 0) return 0;
    if (docX <= 0) {
      let c = 0;
      while (c < numCols - 1 && colWArr[c] === 0) c++;
      return c;
    }
    if (docX >= totalColsW) {
      let c = numCols - 1;
      while (c > 0 && colWArr[c] === 0) c--;
      return c;
    }
    let lo = 0, hi = numCols - 1;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (colLeft[mid + 1] <= docX) lo = mid + 1;
      else hi = mid;
    }
    return lo;
  };

  const rowAtYVisible = (docY) => {
    if (numRows <= 0) return 0;
    if (docY <= 0) {
      let r = 0;
      while (r < numRows - 1 && rowMetrics.heightOf(r) === 0) r++;
      return r;
    }
    if (docY >= rowMetrics.totalH) {
      let r = numRows - 1;
      while (r > 0 && rowMetrics.heightOf(r) === 0) r--;
      return r;
    }
    if (rowMetrics.rowAtY) return rowMetrics.rowAtY(docY);
    let lo = 0, hi = numRows - 1;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (rowMetrics.topOf(mid + 1) <= docY) lo = mid + 1;
      else hi = mid;
    }
    return lo;
  };

  const geo = {
    showHeadings,
    headW,
    theadH,
    scale,
    hiddenRows,
    hiddenCols,
    numRows,
    numCols,
    freezeRows,
    freezeCols,
    frozenW,
    frozenH,
    colWArr,
    colLeft,
    totalColsW,
    totalTableW,
    rowMetrics,
    map,
    rowHasSubtotal,
    mergeMap,
    mergeOrigins,
    colAtX,
    rowAtY: rowAtYVisible,
  };

  if (!hasPreview) {
    cachedGeo = geo;
    cachedGeoKey = {
      cells: s.cells,
      colWidths: s.colWidths,
      rowHeights: s.rowHeights,
      hiddenRows: s.hiddenRows,
      hiddenCols: s.hiddenCols,
      freezeRows: s.freezeRows || 0,
      freezeCols: s.freezeCols || 0,
      scale,
      showHeadings,
      generation: gen,
    };
  }
  return geo;
}

export function getGridGeometry(snap) {
  const s = snap || state.snap;
  if (!s) return null;
  return buildGeometry(s);
}

// Viewport-relative rect of cell (r, c) inside #grid-scroll (respecting freeze panes & merges).
export function getCellViewportRect(r, c, scrollLeft, scrollTop, expandMerge = true) {
  const s = state.snap;
  if (!s) return null;
  const g = buildGeometry(s);
  let r0 = r, c0 = c, r1 = r, c1 = c;
  if (expandMerge) {
    const reg = g.mergeMap.get(`${r}:${c}`);
    if (reg) {
      r0 = reg.r0; c0 = reg.c0; r1 = reg.r1; c1 = reg.c1;
    }
  }
  if (r0 < 0 || c0 < 0 || r0 >= g.numRows || c0 >= g.numCols) return null;
  const rr1 = Math.min(g.numRows - 1, r1);
  const cc1 = Math.min(g.numCols - 1, c1);
  const docX0 = g.colLeft[c0];
  const docX1 = g.colLeft[cc1 + 1];
  const docY0 = g.rowMetrics.topOf(r0);
  const docY1 = g.rowMetrics.topOf(rr1 + 1);
  const x = g.headW + docX0 - (c0 < g.freezeCols ? 0 : scrollLeft);
  const y = g.theadH + docY0 - (r0 < g.freezeRows ? 0 : scrollTop);
  return { x, y, w: Math.max(0, docX1 - docX0), h: Math.max(0, docY1 - docY0), r0, c0, r1: rr1, c1: cc1 };
}

// Ensure cell (row, col) is visible inside #grid-scroll, accounting for headers & freeze panes.
export function scrollCellIntoView(row, col) {
  const scrollEl = document.getElementById("grid-scroll");
  const s = state.snap;
  if (!scrollEl || !s) return false;
  const g = buildGeometry(s);
  const r = Math.max(0, Math.min(g.numRows - 1, row));
  const c = Math.max(0, Math.min(g.numCols - 1, col));
  const reg = g.mergeMap.get(`${r}:${c}`);
  const r0 = reg ? reg.r0 : r;
  const r1 = reg ? Math.min(g.numRows - 1, reg.r1) : r;
  const c0 = reg ? reg.c0 : c;
  const c1 = reg ? Math.min(g.numCols - 1, reg.c1) : c;

  const viewW = scrollEl.clientWidth || 1280;
  const viewH = scrollEl.clientHeight || 640;
  let nextLeft = scrollEl.scrollLeft || 0;
  let nextTop = scrollEl.scrollTop || 0;
  const origLeft = nextLeft;
  const origTop = nextTop;

  if (r0 >= g.freezeRows) {
    const y0 = g.rowMetrics.topOf(r0);
    const y1 = g.rowMetrics.topOf(r1 + 1);
    const visTop = nextTop + g.frozenH;
    const visBot = nextTop + Math.max(g.frozenH, viewH - g.theadH);
    if (y0 < visTop) {
      nextTop = Math.max(0, y0 - g.frozenH);
    } else if (y1 > visBot) {
      nextTop = Math.max(0, y1 - Math.max(g.frozenH, viewH - g.theadH));
      if (y0 < nextTop + g.frozenH) nextTop = Math.max(0, y0 - g.frozenH);
    }
  }

  if (c0 >= g.freezeCols) {
    const x0 = g.colLeft[c0];
    const x1 = g.colLeft[c1 + 1];
    const visLeft = nextLeft + g.frozenW;
    const visRight = nextLeft + Math.max(g.frozenW, viewW - g.headW);
    if (x0 < visLeft) {
      nextLeft = Math.max(0, x0 - g.frozenW);
    } else if (x1 > visRight) {
      nextLeft = Math.max(0, x1 - Math.max(g.frozenW, viewW - g.headW));
      if (x0 < nextLeft + g.frozenW) nextLeft = Math.max(0, x0 - g.frozenW);
    }
  }

  const maxTop = Math.max(0, (g.theadH + g.rowMetrics.totalH) - viewH);
  const maxLeft = Math.max(0, g.totalTableW - viewW);
  nextTop = Math.max(0, Math.min(maxTop, nextTop));
  nextLeft = Math.max(0, Math.min(maxLeft, nextLeft));

  if (Math.abs(nextTop - origTop) < 0.5 && Math.abs(nextLeft - origLeft) < 0.5) {
    return false;
  }
  scrollEl.scrollTop = nextTop;
  scrollEl.scrollLeft = nextLeft;
  state.gridScrollTop = nextTop;
  state.gridScrollLeft = nextLeft;
  return true;
}

export function getFilterBtnRect(cellX, cellY, cellW, cellH, scale) {
  const sz = Math.max(11, Math.min(16, Math.round(14 * scale)));
  return {
    x: cellX + cellW - sz - 2,
    y: cellY + Math.round((cellH - sz) * 0.5),
    w: sz,
    h: sz,
  };
}

export function getDvBtnRect(s, g, scrollLeft, scrollTop) {
  if (state.editing) return null;
  const dvRule = findDvRule(s, s.activeRow, s.activeCol);
  if (!dvRule || dvRule.kind !== "list" || dvRule.showDropdown === false) return null;
  const vr = getCellViewportRect(s.activeRow, s.activeCol, scrollLeft, scrollTop, true);
  if (!vr || vr.w <= 0 || vr.h <= 0) return null;
  if (s.activeRow >= g.freezeRows && vr.y + vr.h <= g.theadH + g.frozenH) return null;
  if (s.activeCol >= g.freezeCols && vr.x + vr.w <= g.headW + g.frozenW) return null;
  const w = 17;
  return {
    x: vr.x + vr.w,
    y: vr.y,
    w,
    h: vr.h,
    row: s.activeRow,
    col: s.activeCol,
  };
}

export function getFillHandleRect(s, g, scrollLeft, scrollTop) {
  if (state.editing) return null;
  const sr1 = state.draggingSel ? Math.max(state.draggingSel.r0, state.draggingSel.r1) : s.selR1;
  const sc1 = state.draggingSel ? Math.max(state.draggingSel.c0, state.draggingSel.c1) : s.selC1;
  const br = getCellViewportRect(sr1, sc1, scrollLeft, scrollTop, true);
  if (!br || br.w <= 0 || br.h <= 0) return null;
  if (sr1 >= g.freezeRows && br.y + br.h < g.theadH + g.frozenH) return null;
  if (sc1 >= g.freezeCols && br.x + br.w < g.headW + g.frozenW) return null;
  const sz = 7;
  return {
    x: br.x + br.w - 4,
    y: br.y + br.h - 4,
    w: sz,
    h: sz,
  };
}

// Accurate client-coordinate hit testing accounting for scroll, freeze panes, hidden rows/cols, zoom, merges
export function hitTestCanvas(clientX, clientY) {
  const canvas = document.getElementById("grid-canvas");
  const scrollEl = document.getElementById("grid-scroll");
  const s = state.snap;
  if (!canvas || !scrollEl || !s) return null;

  const rect = canvas.getBoundingClientRect();
  const x = clientX - rect.left;
  const y = clientY - rect.top;
  if (x < 0 || y < 0 || x > rect.width || y > rect.height) return null;

  const scrollLeft = scrollEl.scrollLeft || 0;
  const scrollTop = scrollEl.scrollTop || 0;
  const g = buildGeometry(s);

  // 1. DV dropdown button on active cell
  const dvRect = getDvBtnRect(s, g, scrollLeft, scrollTop);
  if (dvRect && x >= dvRect.x && x <= dvRect.x + dvRect.w && y >= dvRect.y && y <= dvRect.y + dvRect.h) {
    return {
      kind: "dv_arrow",
      row: dvRect.row,
      col: dvRect.col,
      rect: { left: rect.left + dvRect.x, top: rect.top + dvRect.y, right: rect.left + dvRect.x + dvRect.w, bottom: rect.top + dvRect.y + dvRect.h },
    };
  }

  // 2. Fill handle (padded hit target)
  const fhRect = getFillHandleRect(s, g, scrollLeft, scrollTop);
  if (fhRect && x >= fhRect.x - 3 && x <= fhRect.x + fhRect.w + 3 && y >= fhRect.y - 3 && y <= fhRect.y + fhRect.h + 3) {
    return { kind: "fill_handle", row: s.selR1, col: s.selC1 };
  }

  // 3. Column header / corner / resize handle
  if (g.showHeadings && y < g.theadH) {
    if (x < g.headW) return { kind: "corner" };
    const docX = x < g.headW + g.frozenW ? (x - g.headW) : (x - g.headW + scrollLeft);
    const col = g.colAtX(docX);
    const colRightDoc = g.colLeft[col + 1];
    const colLeftDoc = g.colLeft[col];
    if (Math.abs(docX - colRightDoc) <= 5) {
      return { kind: "col_resize", col };
    }
    if (Math.abs(docX - colLeftDoc) <= 5 && col > 0) {
      let prev = col - 1;
      while (prev > 0 && g.colWArr[prev] === 0) prev--;
      if (g.colWArr[prev] > 0) return { kind: "col_resize", col: prev };
    }
    return { kind: "col_hdr", col };
  }

  // 4. Row header / resize handle
  if (g.showHeadings && x < g.headW) {
    const docY = y < g.theadH + g.frozenH ? (y - g.theadH) : (y - g.theadH + scrollTop);
    const row = g.rowAtY(docY);
    const rowTopDoc = g.rowMetrics.topOf(row);
    const rowBotDoc = g.rowMetrics.topOf(row + 1);
    if (Math.abs(docY - rowBotDoc) <= 5) {
      return { kind: "row_resize", row };
    }
    if (Math.abs(docY - rowTopDoc) <= 5 && row > 0) {
      let prev = row - 1;
      while (prev > 0 && g.rowMetrics.heightOf(prev) === 0) prev--;
      if (g.rowMetrics.heightOf(prev) > 0) return { kind: "row_resize", row: prev };
    }
    return { kind: "row_hdr", row };
  }

  // 5. Grid cell
  const inFrozenX = x < g.headW + g.frozenW;
  const inFrozenY = y < g.theadH + g.frozenH;
  const docX = inFrozenX ? (x - g.headW) : (x - g.headW + scrollLeft);
  const docY = inFrozenY ? (y - g.theadH) : (y - g.theadH + scrollTop);
  if (docX < 0 || docY < 0 || docX >= g.totalColsW || docY >= g.rowMetrics.totalH) {
    return null;
  }

  let r = g.rowAtY(docY);
  let c = g.colAtX(docX);
  const reg = g.mergeMap.get(`${r}:${c}`);
  if (reg) {
    r = reg.r0;
    c = reg.c0;
  }
  const vr = getCellViewportRect(r, c, scrollLeft, scrollTop, true);
  if (!vr) return null;

  const clientRect = {
    left: rect.left + vr.x,
    top: rect.top + vr.y,
    right: rect.left + vr.x + vr.w,
    bottom: rect.top + vr.y + vr.h,
    width: vr.w,
    height: vr.h,
  };

  const cell = g.map.get(`${r}:${c}`);
  if (cell && cell.inFilterRow) {
    const fRect = getFilterBtnRect(vr.x, vr.y, vr.w, vr.h, g.scale);
    if (x >= fRect.x - 2 && x <= fRect.x + fRect.w + 2 && y >= fRect.y - 2 && y <= fRect.y + fRect.h + 2) {
      return {
        kind: "filter_arrow",
        row: r,
        col: c,
        rect: {
          left: rect.left + fRect.x,
          top: rect.top + fRect.y,
          right: rect.left + fRect.x + fRect.w,
          bottom: rect.top + fRect.y + fRect.h,
        },
      };
    }
  }

  if (cell && cell.checkbox != null) {
    const sz = Math.max(12, Math.round(16 * g.scale));
    const bx = vr.x + (vr.w - sz) * 0.5;
    const by = vr.y + (vr.h - sz) * 0.5;
    if (x >= bx - 2 && x <= bx + sz + 2 && y >= by - 2 && y <= by + sz + 2) {
      return { kind: "checkbox", row: r, col: c, rect: clientRect };
    }
  }

  const edgeDist = {
    t: Math.abs(y - vr.y),
    b: Math.abs(vr.y + vr.h - y),
    l: Math.abs(x - vr.x),
    r: Math.abs(vr.x + vr.w - x),
  };

  return { kind: "cell", row: r, col: c, rect: clientRect, edgeDist };
}
