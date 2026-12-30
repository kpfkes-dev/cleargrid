// ClearGrid Studio — HiDPI <canvas> virtualized grid controller (Stage 2)
import { state } from "./state.js";
import { activeFormulaHighlightText, extractFormulaRefRanges } from "./formula.js";
import {
  MAX_SIZER_PX,
  readThemeTokens,
  invalidateCanvasCache,
  buildGeometry,
  getGridGeometry,
  getCellViewportRect,
  scrollCellIntoView,
  getDvBtnRect,
  getFillHandleRect,
  hitTestCanvas,
} from "./canvas_geometry.js";
import { drawQuadrant, drawHeaders, drawDvButton } from "./canvas_paint.js";

export {
  readThemeTokens,
  invalidateCanvasCache,
  getGridGeometry,
  getCellViewportRect,
  scrollCellIntoView,
  hitTestCanvas,
};

let rafId = 0;
let lastFrameMs = 0;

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
