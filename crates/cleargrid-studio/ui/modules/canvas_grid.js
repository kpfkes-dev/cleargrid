// ClearGrid Studio — HiDPI <canvas> virtualized grid controller (Stage 2)
import { state } from "./state.js";
import { activeFormulaHighlightText, extractFormulaRefRanges } from "./formula.js";
import {
  MAX_SIZER_PX,
  readThemeTokens,
  invalidateCanvasCache as invalidateGeometryCache,
  buildGeometry,
  getGridGeometry,
  getCellViewportRect,
  scrollCellIntoView,
  getDvBtnRect,
  getFillHandleRect,
  hitTestCanvas,
} from "./canvas_geometry.js";
import { drawQuadrant, drawHeaders, drawDvButton, setTextWidthCacheScale, clearTextWidthCache } from "./canvas_paint.js";

export {
  readThemeTokens,
  getGridGeometry,
  getCellViewportRect,
  scrollCellIntoView,
  hitTestCanvas,
};

let cachedBorderSpecCache = new Map();
let cachedBorderGeo = null;

export function invalidateCanvasCache() {
  cachedBorderSpecCache.clear();
  cachedBorderGeo = null;
  clearTextWidthCache();
  invalidateGeometryCache();
}

let rafId = 0;
let lastFrameMs = 0;

export function positionInlineEditor() {
  const ed = document.getElementById("inline-editor");
  const gs = document.getElementById("grid-scroll");
  if (!ed || !gs || !state.editing || !state.snap) return;
  const g = buildGeometry(state.snap);
  const vr = getCellViewportRect(state.editing.row, state.editing.col, gs.scrollLeft, gs.scrollTop, true);
  if (!vr) return;
  const offX = gs.offsetLeft || 0;
  const offY = gs.offsetTop || 0;
  const left = offX + vr.x;
  const top = offY + vr.y;
  const width = Math.max(40, vr.w);
  const minH = Math.max(18, vr.h);
  ed.dataset.minH = String(minH);
  ed.style.left = `${left}px`;
  ed.style.top = `${top}px`;
  ed.style.width = `${width}px`;
  const curH = Math.max(minH, ed.scrollHeight || minH);
  ed.style.height = `${curH}px`;

  // Clip inline editor cleanly to freeze panes and scroll viewport bounds.
  const viewW = gs.clientWidth || 1280;
  const viewH = gs.clientHeight || 640;
  const clipLeft = offX + g.headW + (state.editing.col < g.freezeCols ? 0 : g.frozenW);
  const clipTop = offY + g.theadH + (state.editing.row < g.freezeRows ? 0 : g.frozenH);
  const clipRight = offX + viewW;
  const clipBottom = offY + viewH;
  const ct = Math.max(0, clipTop - top);
  const cl = Math.max(0, clipLeft - left);
  const cr = Math.max(0, (left + width) - clipRight);
  const cb = Math.max(0, (top + curH) - clipBottom);
  if (ct + cb >= curH || cl + cr >= width) {
    ed.style.visibility = "hidden";
  } else {
    ed.style.visibility = "visible";
    ed.style.clipPath = (ct > 0 || cl > 0 || cr > 0 || cb > 0)
      ? `inset(${ct}px ${cr}px ${cb}px ${cl}px)`
      : "";
  }
}

export function updateChartLayerClip(g, scrollLeft, scrollTop, viewW, viewH) {
  const layer = document.getElementById("chart-layer");
  if (!layer || !g) return;
  const sizerW = Math.min(MAX_SIZER_PX, g.totalTableW);
  const sizerH = Math.min(MAX_SIZER_PX, g.theadH + g.rowMetrics.totalH);
  const layerW = Math.max(sizerW, viewW);
  const layerH = Math.max(sizerH, viewH);
  layer.style.width = `${layerW}px`;
  layer.style.height = `${layerH}px`;
  const top = Math.max(0, scrollTop + g.theadH + g.frozenH);
  const left = Math.max(0, scrollLeft + g.headW + g.frozenW);
  const right = Math.max(0, layerW - (scrollLeft + viewW));
  const bottom = Math.max(0, layerH - (scrollTop + viewH));
  layer.style.clipPath = `inset(${top}px ${right}px ${bottom}px ${left}px)`;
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
  const cssW = `${viewW}px`;
  const cssH = `${viewH}px`;
  if (canvas.width !== targetW || canvas.height !== targetH) {
    canvas.width = targetW;
    canvas.height = targetH;
  }
  if (canvas.style.width !== cssW) canvas.style.width = cssW;
  if (canvas.style.height !== cssH) canvas.style.height = cssH;

  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

  const g = buildGeometry(s);
  const tokens = readThemeTokens();
  setTextWidthCacheScale(g.scale);
  if (cachedBorderGeo !== g) {
    cachedBorderSpecCache.clear();
    cachedBorderGeo = g;
  }

  const sizer = document.getElementById("grid-sizer");
  if (sizer) {
    const sw = `${Math.min(MAX_SIZER_PX, g.totalTableW)}px`;
    const sh = `${Math.min(MAX_SIZER_PX, g.theadH + g.rowMetrics.totalH)}px`;
    if (sizer.style.width !== sw) sizer.style.width = sw;
    if (sizer.style.height !== sh) sizer.style.height = sh;
  }

  ctx.fillStyle = tokens.gridBg;
  ctx.fillRect(0, 0, viewW, viewH);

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
    borderSpecCache: cachedBorderSpecCache,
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
    dpr,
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

  // Fill handle drawn over quadrant boundary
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
  drawHeaders(ctx, s, g, tokens, viewW, viewH, scrollLeft, scrollTop, brStart, brEnd, bcStart, bcEnd, activeFilterCols);

  // Data Validation dropdown button drawn last so it overlaps adjacent cell edge cleanly
  const dvRect = getDvBtnRect(s, g, scrollLeft, scrollTop);
  if (dvRect && dvRect.x >= g.headW && dvRect.y >= g.theadH && dvRect.x < viewW && dvRect.y < viewH) {
    drawDvButton(ctx, dvRect, tokens);
  }

  if (state.editing) positionInlineEditor();
  updateChartLayerClip(g, scrollLeft, scrollTop, viewW, viewH);

  lastFrameMs = performance.now() - t0;
  window.__CG_CANVAS_STATS__ = {
    lastFrameMs,
    drawMs: lastFrameMs,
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
