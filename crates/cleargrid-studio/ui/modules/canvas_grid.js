// ClearGrid Studio — HiDPI <canvas> virtualized grid renderer & hit-testing (Stage 1)
import { state, colLetters, parseRangeJs, safeCssColor, safeCssFontFamily } from "./state.js";
import { activeFormulaHighlightText, extractFormulaRefRanges } from "./formula.js";
import { borderEdgeMetrics, pickStrongerEdge, borderSpecForCell } from "./borders.js";
import { findDvRule } from "./data_validation.js";
import { buildRowMetrics } from "./grid.js";

const HEAD_W = 38;
const THEAD_H = 22;
const REF_COLORS = ["#2563EB", "#DC2626", "#7C3AED", "#D97706", "#0D9488", "#DB2777"];

let cachedSnap = null;
let cachedScale = -1;
let cachedHeadW = -1;
let cachedGeo = null;
let cachedTokensKey = "";
let cachedTokens = null;
let rafId = 0;
let lastFrameMs = 0;

function parseCssColorToRgb(color) {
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

function colorWithAlpha(color, alpha, fallback) {
  const rgb = parseCssColorToRgb(color) || parseCssColorToRgb(fallback);
  if (!rgb) return fallback || `rgba(15,118,67,${alpha})`;
  return `rgba(${rgb[0]},${rgb[1]},${rgb[2]},${alpha})`;
}

export function readThemeTokens() {
  const html = document.documentElement;
  const isDark = html.classList.contains("dark");
  const isHc = html.classList.contains("high-contrast");
  const key = `${isDark ? 1 : 0}:${isHc ? 1 : 0}`;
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
  const keyFull = `${key}:${accent}:${v("--grid-bg", "")}:${v("--freeze-line", "")}`;
  if (cachedTokens && cachedTokensKey === keyFull) return cachedTokens;

  cachedTokensKey = keyFull;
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
  cachedSnap = null;
  cachedGeo = null;
  cachedTokens = null;
  cachedTokensKey = "";
}

function buildGeometry(s) {
  const showHeadings = !(s.settings && s.settings.showHeadings === false);
  const headW = showHeadings ? HEAD_W : 0;
  const theadH = showHeadings ? THEAD_H : 0;
  const scale = Math.max(0.05, (s.zoom || 100) / 100);
  const preview = state.colResizePreview;

  if (!preview && cachedGeo && cachedSnap === s && cachedScale === scale && cachedHeadW === headW) {
    return cachedGeo;
  }

  const hiddenRows = new Set(s.hiddenRows || []);
  const hiddenCols = new Set(s.hiddenCols || []);
  let maxDataRow = s.activeRow || 0;
  let maxDataCol = s.activeCol || 0;
  const cells = s.cells || [];
  const map = new Map();
  const rowHasSubtotal = new Set();
  const mergeMap = new Map(); // "r:c" -> { r0, c0, r1, c1, origin }
  const mergeOrigins = new Map(); // "r0:c0" -> { r0, c0, r1, c1, origin }

  for (let i = 0; i < cells.length; i++) {
    const c = cells[i];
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
        const reg = { r0: c.row, c0: c.col, r1: c.row + rs - 1, c1: c.col + cs - 1, origin: c };
        if (reg.r1 > maxDataRow) maxDataRow = reg.r1;
        if (reg.c1 > maxDataCol) maxDataCol = reg.c1;
        mergeOrigins.set(`${c.row}:${c.col}`, reg);
        for (let rr = reg.r0; rr <= reg.r1; rr++) {
          for (let cc = reg.c0; cc <= reg.c1; cc++) {
            mergeMap.set(`${rr}:${cc}`, reg);
          }
        }
      }
    }
  }

  const numRows = Math.max(1000, maxDataRow + 50);
  const numCols = Math.max(50, maxDataCol + 8);
  const freezeRows = Math.max(0, Math.min(s.freezeRows || 0, numRows));
  const freezeCols = Math.max(0, Math.min(s.freezeCols || 0, numCols));

  const colWArr = new Array(numCols);
  const colLeft = new Array(numCols + 1);
  let xAcc = 0;
  for (let c = 0; c < numCols; c++) {
    let baseW = (s.colWidths && s.colWidths[c]) || 92;
    if (preview && preview.col === c) baseW = preview.width;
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

  if (!preview) {
    cachedSnap = s;
    cachedScale = scale;
    cachedHeadW = headW;
    cachedGeo = geo;
  }
  return geo;
}

export function getGridGeometry(snap) {
  const s = snap || state.snap;
  if (!s) return null;
  return buildGeometry(s);
}

// Returns the viewport-relative rect of cell (r, c) inside #grid-scroll (respecting freeze panes & merges).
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

// Returns the scroll-content-space rect of cell (r, c) (for SVG trace arrows & marching ants).
export function getCellScrollRect(r, c) {
  const s = state.snap;
  if (!s) return null;
  const g = buildGeometry(s);
  const reg = g.mergeMap.get(`${r}:${c}`);
  const r0 = reg ? reg.r0 : r;
  const c0 = reg ? reg.c0 : c;
  const r1 = reg ? reg.r1 : r;
  const c1 = reg ? reg.c1 : c;
  if (r0 < 0 || c0 < 0 || r0 >= g.numRows || c0 >= g.numCols) return null;
  const rr1 = Math.min(g.numRows - 1, r1);
  const cc1 = Math.min(g.numCols - 1, c1);
  const x = g.headW + g.colLeft[c0];
  const y = g.theadH + g.rowMetrics.topOf(r0);
  return {
    x,
    y,
    w: Math.max(0, g.colLeft[cc1 + 1] - g.colLeft[c0]),
    h: Math.max(0, g.rowMetrics.topOf(rr1 + 1) - g.rowMetrics.topOf(r0)),
  };
}

function getBorderSpec(g, cache, r, c) {
  const k = `${r}:${c}`;
  if (cache.has(k)) return cache.get(k);
  const rc = g.map.get(k);
  const sp = borderSpecForCell(r, rc, g.rowHasSubtotal.has(r));
  cache.set(k, sp);
  return sp;
}

function resolveBorderColor(edgeColor, strong, tokens) {
  const safe = safeCssColor(edgeColor);
  if (safe) return safe;
  return strong ? tokens.accountingBorderStrong : tokens.accountingBorder;
}

function edgeDashPattern(style) {
  switch (style) {
    case "hair": return [1, 1];
    case "dotted": return [1.5, 2];
    case "dashed": return [4, 2.5];
    case "dashDot": return [5, 2, 1.5, 2];
    case "dashDotDot": return [5, 2, 1.5, 2, 1.5, 2];
    case "mediumDashed": return [6, 3];
    case "mediumDashDot": return [6, 2.5, 1.5, 2.5];
    case "mediumDashDotDot": return [6, 2.5, 1.5, 2.5, 1.5, 2.5];
    case "slantDashDot": return [7, 2.5, 1.5, 2.5];
    default: return [];
  }
}

function drawBorderEdge(ctx, edge, x1, y1, x2, y2, isVertical, tokens) {
  if (!edge || !edge.style || edge.style === "none") return;
  const m = borderEdgeMetrics(edge);
  if (!m) return;
  const isStrong = edge.style === "medium" || edge.style === "thick" || edge.style === "double" ||
    edge.style === "mediumDashed" || edge.style === "mediumDashDot" || edge.style === "mediumDashDotDot" ||
    edge.style === "slantDashDot";
  const color = edge.style === "hair" && !edge.color
    ? (tokens.isDark ? "#64748B" : "#94A3B8")
    : resolveBorderColor(edge.color, isStrong, tokens);

  ctx.save();
  ctx.strokeStyle = color;
  if (edge.style === "double") {
    ctx.lineWidth = 1;
    ctx.setLineDash([]);
    const off = 1.5;
    if (isVertical) {
      const mx = Math.floor(x1) + 0.5;
      ctx.beginPath();
      ctx.moveTo(mx - off, y1);
      ctx.lineTo(mx - off, y2);
      ctx.moveTo(mx + off, y1);
      ctx.lineTo(mx + off, y2);
      ctx.stroke();
    } else {
      const my = Math.floor(y1) + 0.5;
      ctx.beginPath();
      ctx.moveTo(x1, my - off);
      ctx.lineTo(x2, my - off);
      ctx.moveTo(x1, my + off);
      ctx.lineTo(x2, my + off);
      ctx.stroke();
    }
  } else {
    const w = m.w;
    ctx.lineWidth = w;
    ctx.setLineDash(edgeDashPattern(edge.style));
    ctx.beginPath();
    if (isVertical) {
      const ax = w % 2 === 1 ? Math.floor(x1) + 0.5 : Math.round(x1);
      ctx.moveTo(ax, y1);
      ctx.lineTo(ax, y2);
    } else {
      const ay = w % 2 === 1 ? Math.floor(y1) + 0.5 : Math.round(y1);
      ctx.moveTo(x1, ay);
      ctx.lineTo(x2, ay);
    }
    ctx.stroke();
  }
  ctx.restore();
}

function truncateText(ctx, text, maxW) {
  if (!text || maxW <= 0) return "";
  if (ctx.measureText(text).width <= maxW) return text;
  const ell = "…";
  const ellW = ctx.measureText(ell).width;
  if (ellW >= maxW) return "";
  let lo = 0, hi = text.length;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (ctx.measureText(text.slice(0, mid)).width + ellW <= maxW) lo = mid;
    else hi = mid - 1;
  }
  return lo > 0 ? text.slice(0, lo) + ell : "";
}

function drawWrappedText(ctx, text, x, y, w, h, hAlign, vAlign, lineH, underline, strike, color) {
  const words = String(text).split(/\s+/);
  const lines = [];
  let cur = "";
  for (let i = 0; i < words.length; i++) {
    const wd = words[i];
    const next = cur ? cur + " " + wd : wd;
    if (ctx.measureText(next).width <= w || !cur) cur = next;
    else {
      lines.push(cur);
      cur = wd;
    }
  }
  if (cur) lines.push(cur);
  const totalH = lines.length * lineH;
  let startY;
  if (vAlign === "top") startY = y + lineH * 0.5;
  else if (vAlign === "bottom") startY = y + h - totalH + lineH * 0.5;
  else startY = y + (h - totalH) * 0.5 + lineH * 0.5;

  for (let i = 0; i < lines.length; i++) {
    const ly = startY + i * lineH;
    if (ly + lineH < y) continue;
    if (ly - lineH > y + h) break;
    const line = lines[i];
    const lw = ctx.measureText(line).width;
    let lx = x;
    if (hAlign === "center") lx = x + (w - lw) * 0.5;
    else if (hAlign === "right") lx = x + w - lw;
    ctx.fillText(line, lx, ly);
    if (underline || strike) {
      ctx.strokeStyle = color;
      ctx.lineWidth = 1;
      if (underline) {
        const uy = Math.round(ly + lineH * 0.35) + 0.5;
        ctx.beginPath(); ctx.moveTo(lx, uy); ctx.lineTo(lx + lw, uy); ctx.stroke();
      }
      if (strike) {
        const sy = Math.round(ly) + 0.5;
        ctx.beginPath(); ctx.moveTo(lx, sy); ctx.lineTo(lx + lw, sy); ctx.stroke();
      }
    }
  }
}

function drawFilterButton(ctx, rect, active, tokens) {
  const { x, y, w, h } = rect;
  ctx.save();
  ctx.fillStyle = active ? tokens.accentSoft : tokens.chromeElev;
  ctx.strokeStyle = active ? tokens.accent : tokens.inputBorder;
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.roundRect ? ctx.roundRect(x + 0.5, y + 0.5, w - 1, h - 1, 3) : ctx.rect(x + 0.5, y + 0.5, w - 1, h - 1);
  ctx.fill();
  ctx.stroke();

  const cx = x + w * 0.5;
  const cy = y + h * 0.5;
  if (active) {
    // Active filter funnel icon
    ctx.strokeStyle = tokens.accent;
    ctx.fillStyle = tokens.accent;
    ctx.lineWidth = 1.2;
    ctx.beginPath();
    ctx.moveTo(cx - 4, cy - 3.5);
    ctx.lineTo(cx + 4, cy - 3.5);
    ctx.lineTo(cx + 1.2, cy + 0.2);
    ctx.lineTo(cx + 1.2, cy + 3.5);
    ctx.lineTo(cx - 1.2, cy + 2.5);
    ctx.lineTo(cx - 1.2, cy + 0.2);
    ctx.closePath();
    ctx.fill();
  } else {
    ctx.fillStyle = tokens.textMuted;
    ctx.beginPath();
    ctx.moveTo(cx - 3, cy - 1.5);
    ctx.lineTo(cx + 3, cy - 1.5);
    ctx.lineTo(cx, cy + 2.2);
    ctx.closePath();
    ctx.fill();
  }
  ctx.restore();
}

function drawDvButton(ctx, rect, tokens) {
  const { x, y, w, h } = rect;
  ctx.save();
  ctx.fillStyle = tokens.chromeElev;
  ctx.strokeStyle = tokens.inputBorder;
  ctx.lineWidth = 1;
  ctx.fillRect(x + 0.5, y + 0.5, w - 1, h - 1);
  ctx.strokeRect(x + 0.5, y + 0.5, w - 1, h - 1);
  const cx = x + w * 0.5;
  const cy = y + h * 0.5;
  ctx.fillStyle = tokens.text;
  ctx.beginPath();
  ctx.moveTo(cx - 3, cy - 1.5);
  ctx.lineTo(cx + 3, cy - 1.5);
  ctx.lineTo(cx, cy + 2.2);
  ctx.closePath();
  ctx.fill();
  ctx.restore();
}

function getFilterBtnRect(cellX, cellY, cellW, cellH, scale) {
  const sz = Math.max(11, Math.min(16, Math.round(14 * scale)));
  return {
    x: cellX + cellW - sz - 2,
    y: cellY + Math.round((cellH - sz) * 0.5),
    w: sz,
    h: sz,
  };
}

function getDvBtnRect(s, g, scrollLeft, scrollTop) {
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

function getFillHandleRect(s, g, scrollLeft, scrollTop) {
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

export function positionInlineEditor() {
  const ed = document.getElementById("inline-editor");
  const gs = document.getElementById("grid-scroll");
  if (!ed || !gs || !state.editing || !state.snap) return;
  const vr = getCellViewportRect(state.editing.row, state.editing.col, gs.scrollLeft, gs.scrollTop, true);
  if (!vr) return;
  const offX = gs.offsetLeft || 0;
  const offY = gs.offsetTop || 0;
  ed.style.left = `${offX + vr.x}px`;
  ed.style.top = `${offY + vr.y}px`;
  ed.style.width = `${Math.max(40, vr.w)}px`;
  ed.style.height = `${Math.max(18, vr.h)}px`;
}

function drawQuadrant(ctx, s, g, tokens, qClip, rStart, rEnd, cStart, cEnd, offX, offY, ctxInfo) {
  const { clipX, clipY, clipW, clipH } = qClip;
  if (clipW <= 0 || clipH <= 0 || rStart > rEnd || cStart > cEnd) return;

  ctx.save();
  ctx.beginPath();
  ctx.rect(clipX, clipY, clipW, clipH);
  ctx.clip();

  const { borderSpecCache, hlRanges, fillPreview, borderPreview, showGridlines, scale, multiSel, activeFilterCols } = ctxInfo;
  const drawnMerges = new Set();

  const collectCells = [];
  for (let r = rStart; r <= rEnd; r++) {
    const rh = g.rowMetrics.heightOf(r);
    if (rh <= 0) continue;
    const ry = g.rowMetrics.topOf(r) + offY;
    for (let c = cStart; c <= cEnd; c++) {
      const cw = g.colWArr[c];
      if (cw <= 0) continue;
      const cx = g.colLeft[c] + offX;
      const reg = g.mergeMap.get(`${r}:${c}`);
      if (reg) {
        const mk = `${reg.r0}:${reg.c0}`;
        if (drawnMerges.has(mk)) continue;
        drawnMerges.add(mk);
        const mx = g.colLeft[reg.c0] + offX;
        const my = g.rowMetrics.topOf(reg.r0) + offY;
        const mw = g.colLeft[reg.c1 + 1] - g.colLeft[reg.c0];
        const mh = g.rowMetrics.topOf(reg.r1 + 1) - g.rowMetrics.topOf(reg.r0);
        collectCells.push({ r: reg.r0, c: reg.c0, r1: reg.r1, c1: reg.c1, x: mx, y: my, w: mw, h: mh, cell: reg.origin, isMerge: true });
      } else {
        collectCells.push({ r, c, r1: r, c1: c, x: cx, y: ry, w: cw, h: rh, cell: g.map.get(`${r}:${c}`) || null, isMerge: false });
      }
    }
  }

  // 1. Backgrounds & data bars
  for (let i = 0; i < collectCells.length; i++) {
    const it = collectCells[i];
    const { r, c, x, y, w, h, cell } = it;
    const ownSpec = getBorderSpec(g, borderSpecCache, r, c);
    let bg = "";
    if (cell) {
      bg = safeCssColor(cell.bgColor) || safeCssColor(cell.condBg);
    }
    if (ownSpec && ownSpec.bg) {
      bg = ownSpec.bg === "#F8FAFC" && tokens.isDark ? tokens.accountingBg : (safeCssColor(ownSpec.bg) || bg);
    }
    if (bg) {
      ctx.fillStyle = bg;
      ctx.fillRect(x, y, w, h);
    }
    if (cell && cell.spillOrigin) {
      ctx.fillStyle = tokens.spillChildBg;
      ctx.fillRect(x, y, w, h);
    }
    if (cell && cell.prStatus) {
      ctx.fillStyle = tokens.prCellBg;
      ctx.fillRect(x, y, w, h);
    }
    if (cell && cell.dataBarPct != null) {
      const frac = Math.max(0, Math.min(1, Number(cell.dataBarPct) || 0));
      const padX = Math.max(4, Math.round(6 * scale));
      const padY = Math.max(2, Math.round(4 * scale));
      const barW = Math.max(0, (w - padX * 2) * frac);
      const barH = Math.max(2, h - padY * 2);
      if (barW > 0) {
        ctx.save();
        ctx.globalAlpha = tokens.isDark ? 0.35 : 0.55;
        ctx.fillStyle = safeCssColor(cell.dataBarColor) || "#93C5FD";
        ctx.beginPath();
        if (ctx.roundRect) ctx.roundRect(x + padX, y + padY, barW, barH, Math.min(4, barH * 0.4));
        else ctx.rect(x + padX, y + padY, barW, barH);
        ctx.fill();
        ctx.restore();
      }
    }
  }

  // 2. Gridlines (skip interior of merged cells)
  if (showGridlines) {
    ctx.strokeStyle = tokens.gridLine;
    ctx.lineWidth = 1;
    ctx.beginPath();
    // Horizontal lines
    for (let r = rStart; r <= rEnd; r++) {
      const rh = g.rowMetrics.heightOf(r);
      if (rh <= 0) continue;
      const ly = Math.floor(g.rowMetrics.topOf(r) + rh + offY) - 0.5;
      let segStart = -1;
      for (let c = cStart; c <= cEnd; c++) {
        const cw = g.colWArr[c];
        if (cw <= 0) continue;
        const reg = g.mergeMap.get(`${r}:${c}`);
        const skip = reg && r < reg.r1;
        const lx0 = g.colLeft[c] + offX;
        if (!skip) {
          if (segStart < 0) segStart = lx0;
          if (c === cEnd) {
            ctx.moveTo(segStart, ly);
            ctx.lineTo(lx0 + cw, ly);
          }
        } else if (segStart >= 0) {
          ctx.moveTo(segStart, ly);
          ctx.lineTo(lx0, ly);
          segStart = -1;
        }
      }
    }
    // Vertical lines
    for (let c = cStart; c <= cEnd; c++) {
      const cw = g.colWArr[c];
      if (cw <= 0) continue;
      const lx = Math.floor(g.colLeft[c] + cw + offX) - 0.5;
      let segStart = -1;
      for (let r = rStart; r <= rEnd; r++) {
        const rh = g.rowMetrics.heightOf(r);
        if (rh <= 0) continue;
        const reg = g.mergeMap.get(`${r}:${c}`);
        const skip = reg && c < reg.c1;
        const ly0 = g.rowMetrics.topOf(r) + offY;
        if (!skip) {
          if (segStart < 0) segStart = ly0;
          if (r === rEnd) {
            ctx.moveTo(lx, segStart);
            ctx.lineTo(lx, ly0 + rh);
          }
        } else if (segStart >= 0) {
          ctx.moveTo(lx, segStart);
          ctx.lineTo(lx, ly0);
          segStart = -1;
        }
      }
    }
    ctx.stroke();
  }

  // 3. Selection fills, formula ref highlights, trace rings, fill preview
  const drag = state.draggingSel;
  const selR0 = drag ? Math.min(drag.r0, drag.r1) : s.selR0;
  const selR1 = drag ? Math.max(drag.r0, drag.r1) : s.selR1;
  const selC0 = drag ? Math.min(drag.c0, drag.c1) : s.selC0;
  const selC1 = drag ? Math.max(drag.c0, drag.c1) : s.selC1;
  const actR = drag ? drag.r0 : s.activeRow;
  const actC = drag ? drag.c0 : s.activeCol;
  const effMultiSel = multiSel || (drag && (selR1 > selR0 || selC1 > selC0));
  for (let i = 0; i < collectCells.length; i++) {
    const it = collectCells[i];
    const { r, c, r1, c1, x, y, w, h, cell } = it;
    const isAct = actR >= r && actR <= r1 && actC >= c && actC <= c1;
    const inSel = r <= selR1 && r1 >= selR0 && c <= selC1 && c1 >= selC0;
    if (inSel && !isAct) {
      ctx.fillStyle = tokens.selFill;
      ctx.fillRect(x, y, w, h);
    }
    if (fillPreview && r <= fillPreview.r1 && r1 >= fillPreview.r0 && c <= fillPreview.c1 && c1 >= fillPreview.c0) {
      const beyondSel = !(r <= selR1 && r1 >= selR0 && c <= selC1 && c1 >= selC0);
      if (beyondSel) {
        ctx.fillStyle = tokens.fillPreviewBg;
        ctx.fillRect(x, y, w, h);
      }
    }
    if (borderPreview && r <= borderPreview.r1 && r1 >= borderPreview.r0 && c <= borderPreview.c1 && c1 >= borderPreview.c0) {
      ctx.fillStyle = tokens.fillPreviewBg;
      ctx.fillRect(x, y, w, h);
    }
    if (cell && cell.traceRole === "precedent") {
      ctx.strokeStyle = tokens.blue;
      ctx.lineWidth = 2;
      ctx.strokeRect(x + 1, y + 1, Math.max(0, w - 2), Math.max(0, h - 2));
    } else if (cell && cell.traceRole === "dependent") {
      ctx.strokeStyle = tokens.purple;
      ctx.lineWidth = 2;
      ctx.strokeRect(x + 1, y + 1, Math.max(0, w - 2), Math.max(0, h - 2));
    }
  }

  // 3b. Formula reference range highlights (unified outer perimeter per range)
  if (hlRanges.length) {
    for (let hli = 0; hli < hlRanges.length; hli++) {
      const rg = hlRanges[hli];
      if (rg.r1 < rStart || rg.r0 > rEnd || rg.c1 < cStart || rg.c0 > cEnd) continue;
      const rc = REF_COLORS[rg.idx % REF_COLORS.length];
      const rx0 = g.colLeft[Math.max(0, rg.c0)] + offX;
      const rx1 = g.colLeft[Math.min(g.numCols, rg.c1 + 1)] + offX;
      const ry0 = g.rowMetrics.topOf(Math.max(0, rg.r0)) + offY;
      const ry1 = g.rowMetrics.topOf(Math.min(g.numRows, rg.r1 + 1)) + offY;
      ctx.fillStyle = colorWithAlpha(rc, tokens.isDark ? 0.14 : 0.08, rc);
      ctx.fillRect(rx0, ry0, Math.max(0, rx1 - rx0), Math.max(0, ry1 - ry0));
      ctx.strokeStyle = rc;
      ctx.lineWidth = 2;
      ctx.strokeRect(rx0 + 1, ry0 + 1, Math.max(0, rx1 - rx0 - 2), Math.max(0, ry1 - ry0 - 2));
    }
  }

  // 4. Cell borders (all styles + diagonal)
  for (let r = rStart; r <= rEnd; r++) {
    const rh = g.rowMetrics.heightOf(r);
    if (rh <= 0) continue;
    const ry = g.rowMetrics.topOf(r) + offY;
    for (let c = cStart; c <= cEnd; c++) {
      const cw = g.colWArr[c];
      if (cw <= 0) continue;
      const cx = g.colLeft[c] + offX;
      const reg = g.mergeMap.get(`${r}:${c}`);
      const sp = getBorderSpec(g, borderSpecCache, r, c);
      // Skip internal edges inside merged cells
      const skipRight = reg && c < reg.c1;
      const skipBot = reg && r < reg.r1;

      if (!skipRight) {
        const rSp = getBorderSpec(g, borderSpecCache, r, c + 1);
        const rightEdge = pickStrongerEdge(sp && sp.r, rSp && rSp.l);
        if (rightEdge) drawBorderEdge(ctx, rightEdge, cx + cw, ry, cx + cw, ry + rh, true, tokens);
      }
      if (!skipBot) {
        const bSp = getBorderSpec(g, borderSpecCache, r + 1, c);
        const botEdge = pickStrongerEdge(sp && sp.b, bSp && bSp.t);
        if (botEdge) drawBorderEdge(ctx, botEdge, cx, ry + rh, cx + cw, ry + rh, false, tokens);
      }
      // Top edge for first visible row / freeze boundary / after hidden row
      if (sp && sp.t && (r === 0 || r === rStart || (g.freezeRows > 0 && r === g.freezeRows) || g.hiddenRows.has(r - 1))) {
        drawBorderEdge(ctx, sp.t, cx, ry, cx + cw, ry, false, tokens);
      }
      // Left edge for first visible col / freeze boundary / after hidden col
      if (sp && sp.l && (c === 0 || c === cStart || (g.freezeCols > 0 && c === g.freezeCols) || g.hiddenCols.has(c - 1))) {
        drawBorderEdge(ctx, sp.l, cx, ry, cx, ry + rh, true, tokens);
      }
      // Diagonal borders on origin cell
      if (sp && (sp.dd || sp.du)) {
        const dx = reg ? g.colLeft[reg.c0] + offX : cx;
        const dy = reg ? g.rowMetrics.topOf(reg.r0) + offY : ry;
        const dw = reg ? g.colLeft[reg.c1 + 1] - g.colLeft[reg.c0] : cw;
        const dh = reg ? g.rowMetrics.topOf(reg.r1 + 1) - g.rowMetrics.topOf(reg.r0) : rh;
        if (!reg || (r === reg.r0 && c === reg.c0)) {
          if (sp.dd) {
            ctx.save();
            ctx.strokeStyle = resolveBorderColor(sp.dd.color, false, tokens);
            ctx.lineWidth = 1.2;
            ctx.setLineDash(edgeDashPattern(sp.dd.style));
            ctx.beginPath(); ctx.moveTo(dx, dy); ctx.lineTo(dx + dw, dy + dh); ctx.stroke();
            ctx.restore();
          }
          if (sp.du) {
            ctx.save();
            ctx.strokeStyle = resolveBorderColor(sp.du.color, false, tokens);
            ctx.lineWidth = 1.2;
            ctx.setLineDash(edgeDashPattern(sp.du.style));
            ctx.beginPath(); ctx.moveTo(dx, dy + dh); ctx.lineTo(dx + dw, dy); ctx.stroke();
            ctx.restore();
          }
        }
      }
    }
  }

  // 5. Cell content (text, icon tiers, checkboxes, sparklines, comment tri, AutoFilter button)
  const padXBase = Math.max(3, Math.round(5 * scale));
  for (let i = 0; i < collectCells.length; i++) {
    const it = collectCells[i];
    const { r, c, x, y, w, h, cell } = it;
    if (!cell || w < 2 || h < 2) continue;

    ctx.save();
    ctx.beginPath();
    ctx.rect(x, y, w, h);
    ctx.clip();

    if (cell.checkbox != null) {
      const sz = Math.max(10, Math.min(14, Math.round(13 * scale)));
      const bx = Math.round(x + (w - sz) * 0.5) + 0.5;
      const by = Math.round(y + (h - sz) * 0.5) + 0.5;
      ctx.fillStyle = cell.checkbox ? tokens.accent : tokens.gridBg;
      ctx.strokeStyle = cell.checkbox ? tokens.accent : tokens.inputBorder;
      ctx.lineWidth = 1.2;
      ctx.beginPath();
      if (ctx.roundRect) ctx.roundRect(bx, by, sz, sz, 2.5);
      else ctx.rect(bx, by, sz, sz);
      ctx.fill();
      ctx.stroke();
      if (cell.checkbox) {
        ctx.strokeStyle = "#FFFFFF";
        ctx.lineWidth = 1.6;
        ctx.beginPath();
        ctx.moveTo(bx + sz * 0.22, by + sz * 0.52);
        ctx.lineTo(bx + sz * 0.42, by + sz * 0.74);
        ctx.lineTo(bx + sz * 0.78, by + sz * 0.28);
        ctx.stroke();
      }
    } else if (cell.sparkline && cell.sparkline.length > 1) {
      const pts = cell.sparkline;
      const mn = Math.min(...pts), mx = Math.max(...pts), sp = Math.max(1e-6, mx - mn);
      const sw = Math.max(4, w - padXBase * 2);
      const sh = Math.max(4, h - 4);
      ctx.strokeStyle = tokens.accent;
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      for (let k = 0; k < pts.length; k++) {
        const px = x + padXBase + (k / (pts.length - 1)) * sw;
        const py = y + 2 + sh - ((pts[k] - mn) / sp) * sh;
        if (k === 0) ctx.moveTo(px, py);
        else ctx.lineTo(px, py);
      }
      ctx.stroke();
    } else {
      const disp = cell.display != null ? String(cell.display) : "";
      const hasFilter = !!cell.inFilterRow;
      const extraR = hasFilter ? Math.max(16, Math.round(18 * scale)) : 0;
      const innerX = x + padXBase;
      const innerW = Math.max(0, w - padXBase * 2 - extraR);
      const hAlign = cell.hAlign && cell.hAlign !== "auto"
        ? cell.hAlign
        : (cell.kind === "number" || cell.kind === "array" ? "right" : cell.kind === "bool" ? "center" : "left");
      const vAlign = cell.vAlign === "top" ? "top" : cell.vAlign === "bottom" ? "bottom" : "middle";

      const baseFontSz = cell.fontSize || (s.settings && s.settings.defaultFontSize) || 11;
      const fontPx = Math.max(6, Math.round(baseFontSz * scale * 10) / 10);
      const safeFam = safeCssFontFamily(cell.fontFamily || (s.settings && s.settings.defaultFont) || "");
      const fam = safeFam && safeFam !== "Inter" ? `"${safeFam}", ${tokens.fontUi}` : tokens.fontUi;
      const bold = !!(cell.bold || cell.isError);
      const italic = !!cell.italic;
      ctx.font = `${italic ? "italic " : ""}${bold ? "700 " : "400 "}${fontPx}px ${fam}`;

      let fg = safeCssColor(cell.fgColor) || safeCssColor(cell.condFg);
      if (cell.isError) fg = tokens.coral;
      else if (!fg) fg = cell.spillOrigin ? tokens.textMuted : tokens.text;
      ctx.fillStyle = fg;
      ctx.textBaseline = "middle";

      let iconOffset = 0;
      if (cell.iconTier != null) {
        const iw = 9;
        const ix = innerX + 1;
        const iy = y + h * 0.5;
        ctx.save();
        ctx.beginPath();
        if (cell.iconTier > 0) {
          ctx.fillStyle = "#0F7643";
          ctx.moveTo(ix, iy + 3); ctx.lineTo(ix + 8, iy + 3); ctx.lineTo(ix + 4, iy - 3);
        } else if (cell.iconTier < 0) {
          ctx.fillStyle = "#DC2626";
          ctx.moveTo(ix, iy - 3); ctx.lineTo(ix + 8, iy - 3); ctx.lineTo(ix + 4, iy + 3);
        } else {
          ctx.fillStyle = "#D97706";
          ctx.moveTo(ix + 1, iy - 3.5); ctx.lineTo(ix + 7, iy); ctx.lineTo(ix + 1, iy + 3.5);
        }
        ctx.closePath();
        ctx.fill();
        ctx.restore();
        ctx.fillStyle = fg;
        iconOffset = iw + 3;
      }

      if (disp && innerW > 2) {
        const tx = innerX + (hAlign === "left" ? iconOffset : 0);
        const tw = Math.max(0, innerW - iconOffset);
        if (cell.wrap && disp.includes(" ") && h > fontPx * 1.8) {
          drawWrappedText(ctx, disp, tx, y + 1, tw, h - 2, hAlign, vAlign, fontPx * 1.25, !!cell.underline, !!cell.strikethrough, fg);
        } else {
          const line = truncateText(ctx, disp, tw);
          if (line) {
            const lw = ctx.measureText(line).width;
            let lx = tx;
            if (hAlign === "center") lx = tx + (tw - lw) * 0.5;
            else if (hAlign === "right") lx = tx + tw - lw;
            let ly = y + h * 0.5;
            if (vAlign === "top") ly = y + fontPx * 0.65;
            else if (vAlign === "bottom") ly = y + h - fontPx * 0.55;
            ctx.fillText(line, lx, ly);
            if (cell.underline || cell.strikethrough) {
              ctx.strokeStyle = fg;
              ctx.lineWidth = 1;
              if (cell.underline) {
                const uy = Math.round(ly + fontPx * 0.48) + 0.5;
                ctx.beginPath(); ctx.moveTo(lx, uy); ctx.lineTo(lx + lw, uy); ctx.stroke();
              }
              if (cell.strikethrough) {
                const sy = Math.round(ly) + 0.5;
                ctx.beginPath(); ctx.moveTo(lx, sy); ctx.lineTo(lx + lw, sy); ctx.stroke();
              }
            }
          }
        }
      }
    }

    if (cell.comment) {
      ctx.fillStyle = tokens.amber;
      ctx.beginPath();
      ctx.moveTo(x + w - 6, y);
      ctx.lineTo(x + w, y);
      ctx.lineTo(x + w, y + 6);
      ctx.closePath();
      ctx.fill();
    }

    if (cell.inFilterRow && w >= 18 && h >= 12) {
      const fRect = getFilterBtnRect(x, y, w, h, scale);
      drawFilterButton(ctx, fRect, activeFilterCols.has(c), tokens);
    }

    ctx.restore();
  }

  // 6. Multi-cell selection border perimeter
  if (effMultiSel && selR0 <= rEnd && selR1 >= rStart && selC0 <= cEnd && selC1 >= cStart) {
    const sx0 = g.colLeft[selC0] + offX;
    const sx1 = g.colLeft[Math.min(g.numCols, selC1 + 1)] + offX;
    const sy0 = g.rowMetrics.topOf(selR0) + offY;
    const sy1 = g.rowMetrics.topOf(Math.min(g.numRows, selR1 + 1)) + offY;
    ctx.strokeStyle = tokens.accent;
    ctx.lineWidth = 2;
    ctx.strokeRect(sx0 + 0.5, sy0 + 0.5, Math.max(0, sx1 - sx0 - 1), Math.max(0, sy1 - sy0 - 1));
  }

  // 7. Fill-preview dashed outline
  if (fillPreview) {
    const fx0 = g.colLeft[fillPreview.c0] + offX;
    const fx1 = g.colLeft[Math.min(g.numCols, fillPreview.c1 + 1)] + offX;
    const fy0 = g.rowMetrics.topOf(fillPreview.r0) + offY;
    const fy1 = g.rowMetrics.topOf(Math.min(g.numRows, fillPreview.r1 + 1)) + offY;
    ctx.save();
    ctx.strokeStyle = tokens.accent;
    ctx.lineWidth = 1.5;
    ctx.setLineDash([4, 2]);
    ctx.strokeRect(fx0 + 0.5, fy0 + 0.5, Math.max(0, fx1 - fx0 - 1), Math.max(0, fy1 - fy0 - 1));
    ctx.restore();
  }

  // 8. Active cell outline
  const actReg = g.mergeMap.get(`${actR}:${actC}`);
  const ar0 = actReg ? actReg.r0 : actR;
  const ac0 = actReg ? actReg.c0 : actC;
  const ar1 = actReg ? actReg.r1 : actR;
  const ac1 = actReg ? actReg.c1 : actC;
  if (!state.editing && ar0 <= rEnd && ar1 >= rStart && ac0 <= cEnd && ac1 >= cStart) {
    const ax0 = g.colLeft[ac0] + offX;
    const ax1 = g.colLeft[Math.min(g.numCols, ac1 + 1)] + offX;
    const ay0 = g.rowMetrics.topOf(ar0) + offY;
    const ay1 = g.rowMetrics.topOf(Math.min(g.numRows, ar1 + 1)) + offY;
    const actCell = g.map.get(`${ar0}:${ac0}`);
    ctx.save();
    ctx.strokeStyle = tokens.activeOutline;
    ctx.lineWidth = tokens.isHc ? 3 : 2;
    if (actCell && actCell.spillOrigin) ctx.setLineDash([4, 2]);
    ctx.strokeRect(ax0 + 0.5, ay0 + 0.5, Math.max(0, ax1 - ax0 - 1), Math.max(0, ay1 - ay0 - 1));
    if (tokens.activeInnerHc) {
      ctx.strokeStyle = tokens.activeInnerHc;
      ctx.lineWidth = 1;
      ctx.strokeRect(ax0 + 2.5, ay0 + 2.5, Math.max(0, ax1 - ax0 - 5), Math.max(0, ay1 - ay0 - 5));
    }
    ctx.restore();
  }

  ctx.restore();
}

export function drawCanvasGrid() {
  const t0 = performance.now();
  const canvas = document.getElementById("grid-canvas");
  const scrollEl = document.getElementById("grid-scroll");
  const s = state.snap;
  if (!canvas || !scrollEl || !s) return;

  const viewW = scrollEl.clientWidth || 1280;
  const viewH = scrollEl.clientHeight || 640;
  const scrollLeft = scrollEl.scrollLeft || 0;
  const scrollTop = scrollEl.scrollTop || 0;
  const dpr = Math.max(1, window.devicePixelRatio || 1);

  const targetW = Math.round(viewW * dpr);
  const targetH = Math.round(viewH * dpr);
  if (canvas.width !== targetW || canvas.height !== targetH) {
    canvas.width = targetW;
    canvas.height = targetH;
    canvas.style.width = `${viewW}px`;
    canvas.style.height = `${viewH}px`;
  }

  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

  const g = buildGeometry(s);
  const tokens = readThemeTokens();

  // Keep sizer synced with live column resize or zoom changes
  const sizer = document.getElementById("grid-sizer");
  if (sizer) {
    const sw = `${g.totalTableW}px`;
    const sh = `${g.theadH + g.rowMetrics.totalH}px`;
    if (sizer.style.width !== sw) sizer.style.width = sw;
    if (sizer.style.height !== sh) sizer.style.height = sh;
  }

  // Clear entire viewport
  ctx.fillStyle = tokens.gridBg;
  ctx.fillRect(0, 0, viewW, viewH);

  // Visible row/col windows for scrollable region
  const brStart = Math.max(g.freezeRows, g.rowAtY(Math.max(g.frozenH, scrollTop + g.frozenH)));
  const brEnd = Math.min(g.numRows - 1, g.rowAtY(Math.max(g.frozenH, scrollTop + viewH - g.theadH)));
  const bcStart = Math.max(g.freezeCols, g.colAtX(Math.max(g.frozenW, scrollLeft + g.frozenW)));
  const bcEnd = Math.min(g.numCols - 1, g.colAtX(Math.max(g.frozenW, scrollLeft + viewW - g.headW)));

  state.lastRStart = brStart;
  state.lastREnd = brEnd;
  state.lastCStart = bcStart;
  state.lastCEnd = bcEnd;
  state.virtualMeta = {
    numRows: g.numRows,
    numCols: g.numCols,
    totalTableW: g.totalTableW,
    rowH: g.rowMetrics.baseH,
    rowMetrics: g.rowMetrics,
    overscanRows: 0,
    overscanCols: 0,
    freezeCols: g.freezeCols,
    hiddenCols: g.hiddenCols,
    colWArr: g.colWArr,
    colLeft: g.colLeft,
    scale: g.scale,
  };

  const activeFilterCols = new Set();
  const fcList = s.filterColumns || [];
  for (let i = 0; i < fcList.length; i++) {
    if (fcList[i] && fcList[i].active) activeFilterCols.add(fcList[i].col);
  }

  const ctxInfo = {
    borderSpecCache: new Map(),
    hlRanges: extractFormulaRefRanges(activeFormulaHighlightText()),
    fillPreview: state.fillPreviewRange || null,
    borderPreview: state.borderDrawDrag
      ? {
          r0: Math.min(state.borderDrawDrag.r0, state.borderDrawDrag.r1),
          c0: Math.min(state.borderDrawDrag.c0, state.borderDrawDrag.c1),
          r1: Math.max(state.borderDrawDrag.r0, state.borderDrawDrag.r1),
          c1: Math.max(state.borderDrawDrag.c0, state.borderDrawDrag.c1),
        }
      : null,
    showGridlines: !(s.settings && s.settings.showGridlines === false),
    scale: g.scale,
    multiSel: s.selR1 > s.selR0 || s.selC1 > s.selC0,
    activeFilterCols,
  };

  // Bottom-Right (scrollable)
  drawQuadrant(ctx, s, g, tokens,
    { clipX: g.headW + g.frozenW, clipY: g.theadH + g.frozenH, clipW: viewW - g.headW - g.frozenW, clipH: viewH - g.theadH - g.frozenH },
    brStart, brEnd, bcStart, bcEnd,
    g.headW - scrollLeft, g.theadH - scrollTop, ctxInfo);

  // Bottom-Left (frozen cols, scrolled rows)
  if (g.freezeCols > 0) {
    drawQuadrant(ctx, s, g, tokens,
      { clipX: g.headW, clipY: g.theadH + g.frozenH, clipW: g.frozenW, clipH: viewH - g.theadH - g.frozenH },
      brStart, brEnd, 0, g.freezeCols - 1,
      g.headW, g.theadH - scrollTop, ctxInfo);
  }

  // Top-Right (frozen rows, scrolled cols)
  if (g.freezeRows > 0) {
    drawQuadrant(ctx, s, g, tokens,
      { clipX: g.headW + g.frozenW, clipY: g.theadH, clipW: viewW - g.headW - g.frozenW, clipH: g.frozenH },
      0, g.freezeRows - 1, bcStart, bcEnd,
      g.headW - scrollLeft, g.theadH, ctxInfo);
  }

  // Top-Left (frozen rows & cols)
  if (g.freezeRows > 0 && g.freezeCols > 0) {
    drawQuadrant(ctx, s, g, tokens,
      { clipX: g.headW, clipY: g.theadH, clipW: g.frozenW, clipH: g.frozenH },
      0, g.freezeRows - 1, 0, g.freezeCols - 1,
      g.headW, g.theadH, ctxInfo);
  }

  // Fill handle drawn over cell quadrant boundary (so it's never clipped on bottom/right edge)
  const fhRect = getFillHandleRect(s, g, scrollLeft, scrollTop);
  if (fhRect && fhRect.x + fhRect.w >= g.headW && fhRect.y + fhRect.h >= g.theadH && fhRect.x <= viewW && fhRect.y <= viewH) {
    ctx.fillStyle = tokens.accent;
    ctx.strokeStyle = tokens.handleBorder;
    ctx.lineWidth = 1;
    ctx.fillRect(fhRect.x + 0.5, fhRect.y + 0.5, fhRect.w - 1, fhRect.h - 1);
    ctx.strokeRect(fhRect.x + 0.5, fhRect.y + 0.5, fhRect.w - 1, fhRect.h - 1);
  }

  // Freeze pane separator lines
  if (g.freezeRows > 0) {
    const fy = Math.floor(g.theadH + g.frozenH);
    ctx.fillStyle = tokens.freezeLine;
    ctx.fillRect(0, fy - 1, viewW, 2);
  }
  if (g.freezeCols > 0) {
    const fx = Math.floor(g.headW + g.frozenW);
    ctx.fillStyle = tokens.freezeLine;
    ctx.fillRect(fx - 1, 0, 2, viewH);
  }

  // Headers (column + row + corner)
  if (g.showHeadings) {
    const anyFilterActive = activeFilterCols.size > 0;
    const fltRangeB = anyFilterActive && s.filterRange ? parseRangeJs(s.filterRange) : null;

    // Column headers helper
    const drawColHeaderRange = (c0, c1, offX, clipX, clipW) => {
      if (c0 > c1 || clipW <= 0) return;
      ctx.save();
      ctx.beginPath();
      ctx.rect(clipX, 0, clipW, g.theadH);
      ctx.clip();
      ctx.font = `600 11px ${tokens.fontUi}`;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      for (let c = c0; c <= c1; c++) {
        const w = g.colWArr[c];
        if (w <= 0) continue;
        const x = g.colLeft[c] + offX;
        const isAct = c >= s.selC0 && c <= s.selC1;
        ctx.fillStyle = isAct ? tokens.headerActiveBg : tokens.headerBg;
        ctx.fillRect(x, 0, w, g.theadH);
        ctx.fillStyle = isAct ? tokens.headerActiveText : tokens.headerText;
        ctx.fillText(colLetters(c), x + w * 0.5, g.theadH * 0.5 + 0.5);
        ctx.strokeStyle = tokens.gridLine;
        ctx.lineWidth = 1;
        const rx = Math.floor(x + w) - 0.5;
        ctx.beginPath();
        ctx.moveTo(rx, 0);
        ctx.lineTo(rx, g.theadH);
        ctx.stroke();
        if (isAct) {
          ctx.fillStyle = tokens.accent;
          ctx.fillRect(x, g.theadH - 2, w, 2);
        } else {
          ctx.beginPath();
          ctx.moveTo(x, g.theadH - 0.5);
          ctx.lineTo(x + w, g.theadH - 0.5);
          ctx.stroke();
        }
      }
      ctx.restore();
    };

    // Row headers helper
    const drawRowHeaderRange = (r0, r1, offY, clipY, clipH) => {
      if (r0 > r1 || clipH <= 0) return;
      ctx.save();
      ctx.beginPath();
      ctx.rect(0, clipY, g.headW, clipH);
      ctx.clip();
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      for (let r = r0; r <= r1; r++) {
        const h = g.rowMetrics.heightOf(r);
        if (h <= 0) continue;
        const y = g.rowMetrics.topOf(r) + offY;
        const isAct = r >= s.selR0 && r <= s.selR1;
        const isFiltered = fltRangeB && r > fltRangeB.r0 && r <= fltRangeB.r1;
        ctx.fillStyle = isAct ? tokens.headerActiveBg : (isFiltered ? tokens.filterRowActiveBg : tokens.headerBg);
        ctx.fillRect(0, y, g.headW, h);
        ctx.font = `${(isAct || isFiltered) ? "700" : "500"} 10.5px ${tokens.fontUi}`;
        ctx.fillStyle = (isAct || isFiltered) ? tokens.headerActiveText : tokens.headerText;
        ctx.fillText(String(r + 1), g.headW * 0.5, y + h * 0.5 + 0.5);
        ctx.strokeStyle = tokens.gridLine;
        ctx.lineWidth = 1;
        const by = Math.floor(y + h) - 0.5;
        ctx.beginPath();
        ctx.moveTo(0, by);
        ctx.lineTo(g.headW, by);
        ctx.stroke();
        if (isAct) {
          ctx.fillStyle = tokens.accent;
          ctx.fillRect(g.headW - 2, y, 2, h);
        } else {
          ctx.beginPath();
          ctx.moveTo(g.headW - 0.5, y);
          ctx.lineTo(g.headW - 0.5, y + h);
          ctx.stroke();
        }
      }
      ctx.restore();
    };

    // Draw scrolled header backgrounds first so empty tail isn't transparent
    ctx.fillStyle = tokens.headerBg;
    ctx.fillRect(0, 0, viewW, g.theadH);
    ctx.fillRect(0, 0, g.headW, viewH);

    drawColHeaderRange(bcStart, bcEnd, g.headW - scrollLeft, g.headW + g.frozenW, viewW - g.headW - g.frozenW);
    if (g.freezeCols > 0) {
      drawColHeaderRange(0, g.freezeCols - 1, g.headW, g.headW, g.frozenW);
      ctx.fillStyle = tokens.freezeLine;
      ctx.fillRect(Math.floor(g.headW + g.frozenW) - 1, 0, 2, g.theadH);
    }

    drawRowHeaderRange(brStart, brEnd, g.theadH - scrollTop, g.theadH + g.frozenH, viewH - g.theadH - g.frozenH);
    if (g.freezeRows > 0) {
      drawRowHeaderRange(0, g.freezeRows - 1, g.theadH, g.theadH, g.frozenH);
      ctx.fillStyle = tokens.freezeLine;
      ctx.fillRect(0, Math.floor(g.theadH + g.frozenH) - 1, g.headW, 2);
    }

    // Header bottom & right outer borders
    ctx.strokeStyle = tokens.gridLine;
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(0, g.theadH - 0.5); ctx.lineTo(viewW, g.theadH - 0.5);
    ctx.moveTo(g.headW - 0.5, 0); ctx.lineTo(g.headW - 0.5, viewH);
    ctx.stroke();

    // Corner cell
    ctx.fillStyle = tokens.headerBg;
    ctx.fillRect(0, 0, g.headW, g.theadH);
    ctx.strokeStyle = tokens.gridLine;
    ctx.beginPath();
    ctx.moveTo(g.headW - 0.5, 0); ctx.lineTo(g.headW - 0.5, g.theadH);
    ctx.moveTo(0, g.theadH - 0.5); ctx.lineTo(g.headW, g.theadH - 0.5);
    ctx.stroke();
  }

  // Data Validation dropdown button drawn last so it overlaps adjacent cell edge cleanly
  const dvRect = getDvBtnRect(s, g, scrollLeft, scrollTop);
  if (dvRect && dvRect.x >= g.headW && dvRect.y >= g.theadH && dvRect.x < viewW && dvRect.y < viewH) {
    drawDvButton(ctx, dvRect, tokens);
  }

  // Keep inline editor aligned over its cell when scrolling/resizing
  if (state.editing) positionInlineEditor();

  lastFrameMs = performance.now() - t0;
  window.__CG_CANVAS_STATS__ = {
    lastFrameMs,
    viewW,
    viewH,
    dpr,
    rStart: brStart,
    rEnd: brEnd,
    cStart: bcStart,
    cEnd: bcEnd,
  };
}

export function scheduleCanvasDraw() {
  if (rafId) return;
  rafId = requestAnimationFrame(() => {
    rafId = 0;
    drawCanvasGrid();
  });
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

  // 4. Row header
  if (g.showHeadings && x < g.headW) {
    const docY = y < g.theadH + g.frozenH ? (y - g.theadH) : (y - g.theadH + scrollTop);
    const row = g.rowAtY(docY);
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
