// ClearGrid Studio — Virtualized grid shell, ruler ticks, floating charts, and freeze-clipped trace/copy overlay
import { state, esc, ic, t, renderChartSvg, safeCssColor } from "./state.js";
import { MAX_SIZER_PX, getGridGeometry, getCellViewportRect } from "./canvas_geometry.js";

export function computeColWindow(scrollLeft, viewW, colLeft, colWArr, numCols, freezeCols, overscanCols) {
  const fCols = Math.max(0, Math.min(freezeCols || 0, numCols));
  if (fCols >= numCols) {
    return { cStart: numCols, cEnd: numCols - 1, leftSpacerW: 0, rightSpacerW: 0, frozenEndX: colLeft[numCols] || 0 };
  }
  const frozenEndX = colLeft[fCols];
  const visLeft = Math.max(frozenEndX, scrollLeft);
  const visRight = scrollLeft + viewW;
  let first = fCols;
  while (first < numCols && colLeft[first] + colWArr[first] < visLeft) first++;
  let last = first;
  while (last < numCols - 1 && colLeft[last] < visRight) last++;
  const cStart = Math.max(fCols, first - overscanCols);
  const cEnd = Math.min(numCols - 1, last + overscanCols);
  const leftSpacerW = Math.max(0, colLeft[cStart] - frozenEndX);
  const totalColsW = colLeft[numCols - 1] + colWArr[numCols - 1];
  const rightSpacerW = Math.max(0, totalColsW - (colLeft[cEnd] + colWArr[cEnd]));
  return { cStart, cEnd, leftSpacerW, rightSpacerW, frozenEndX };
}

export function buildRulerTicksHtml(s, totalTableW, rowMetrics, scale, scrollLeft, scrollTop, viewW, viewH, customHeadW) {
  const headW = s.settings.showHeadings ? (customHeadW != null ? customHeadW : 38) : 0;
  const theadH = s.settings.showHeadings ? 22 : 0;
  const minorStep = 20;
  const majorStep = 100;
  const pad = 240;
  const safeScale = Math.max(0.05, scale || 1);
  const totalBaseW = Math.max(0, (totalTableW - headW) / safeScale);
  const totalBaseH = Math.max(0, (rowMetrics ? rowMetrics.totalH : 0) / safeScale);
  const topParts = [];
  const leftParts = [];
  const startX = Math.ceil(Math.max(0, (scrollLeft - pad - headW) / safeScale) / minorStep) * minorStep;
  const endX = Math.min(totalBaseW, (scrollLeft + viewW + pad - headW) / safeScale);
  for (let bx = startX; bx <= endX + 0.001; bx += minorStep) {
    const v = Math.round(bx);
    const x = headW + v * safeScale;
    if (v % majorStep === 0) {
      topParts.push(`<span class="ruler-tick ruler-col-major" style="left:${x.toFixed(1)}px">${v}</span>`);
    } else {
      topParts.push(`<i class="ruler-tick ruler-col-minor" style="left:${x.toFixed(1)}px"></i>`);
    }
  }
  const startY = Math.ceil(Math.max(0, (scrollTop - pad - theadH) / safeScale) / minorStep) * minorStep;
  const endY = Math.min(totalBaseH, (scrollTop + viewH + pad - theadH) / safeScale);
  for (let by = startY; by <= endY + 0.001; by += minorStep) {
    const v = Math.round(by);
    const y = theadH + v * safeScale;
    if (v % majorStep === 0) {
      leftParts.push(`<span class="ruler-tick ruler-row-major" style="top:${y.toFixed(1)}px">${v}</span>`);
    } else {
      leftParts.push(`<i class="ruler-tick ruler-row-minor" style="top:${y.toFixed(1)}px"></i>`);
    }
  }
  return { top: topParts.join(""), left: leftParts.join("") };
}

export function renderGridParts() {
  const s = state.snap;
  const hiddenCols = new Set(s.hiddenCols || []);
  const scale = (s.zoom || 100) / 100;
  const scrollEl = document.getElementById("grid-scroll");
  const viewH = (scrollEl && scrollEl.clientHeight) || 640;
  const viewW = (scrollEl && scrollEl.clientWidth) || 1280;
  const scrollTop = scrollEl ? scrollEl.scrollTop : state.gridScrollTop || 0;
  const scrollLeft = scrollEl ? scrollEl.scrollLeft : state.gridScrollLeft || 0;
  state.gridScrollTop = scrollTop;
  state.gridScrollLeft = scrollLeft;

  const g = getGridGeometry(s);
  const showHeadings = !(s.settings && s.settings.showHeadings === false);
  const theadH = showHeadings ? 22 : 0;
  const numRows = g.numRows;
  const numCols = g.numCols;
  const freezeCols = g.freezeCols;
  const totalTableW = g.totalTableW;
  const rowMetrics = g.rowMetrics;
  const { rStart, rEnd } = rowMetrics.rowWindow(scrollTop, viewH, 0);
  const cw = computeColWindow(scrollLeft, viewW, g.colLeft, g.colWArr, numCols, freezeCols, 0);
  state.lastRStart = rStart;
  state.lastREnd = rEnd;
  state.lastCStart = cw.cStart;
  state.lastCEnd = cw.cEnd;
  state.virtualMeta = { numRows, numCols, totalTableW, rowH: rowMetrics.baseH, rowMetrics, overscanRows: 0, overscanCols: 0, freezeCols, hiddenCols, colWArr: g.colWArr, colLeft: g.colLeft, scale };

  const rulerTicks = buildRulerTicksHtml(s, totalTableW, rowMetrics, scale, scrollLeft, scrollTop, viewW, viewH, g.headW);
  const showRuler = !!s.settings.showRuler;
  const rulerHtml = showRuler ? `<div class="ruler-corner" aria-hidden="true"><span>px</span></div>
    <div class="ruler-top" id="ruler-top"><div class="ruler-inner" id="ruler-top-inner" style="width:${totalTableW}px;transform:translateX(-${scrollLeft}px)">${rulerTicks.top}</div></div>
    <div class="ruler-left" id="ruler-left"><div class="ruler-inner" id="ruler-left-inner" style="height:${theadH + rowMetrics.totalH}px;transform:translateY(-${scrollTop}px)">${rulerTicks.left}</div></div>` : "";
  const inlineEditorHtml = state.editing
    ? `<textarea id="inline-editor" class="inline-editor" rows="1" autocomplete="off" autocorrect="off" autocapitalize="off" spellcheck="false">${esc(state.editing.text)}</textarea>`
    : "";

  const dark = document.documentElement.classList.contains("dark");
  const CHART_TYPES = [
    ["bar", t("chart_type_column")], ["stacked_bar", t("chart_type_stacked")], ["hbar", t("chart_type_bar_h")],
    ["line", t("chart_type_line")], ["area", t("chart_type_area")], ["pie", t("chart_type_pie")],
    ["doughnut", t("chart_type_doughnut")], ["scatter", t("chart_type_scatter")],
  ];
  const CHART_HANDLES = [["n", "ns-resize"], ["s", "ns-resize"], ["e", "ew-resize"], ["w", "ew-resize"], ["nw", "nwse-resize"], ["ne", "nesw-resize"], ["sw", "nwse-resize"], ["se", "nwse-resize"]];
  const chartsHtml = (s.charts || []).map((ch) => `
    <div class="chart-card ${state.selectedChart === ch.id ? "selected" : ""}" data-chart-id="${ch.id}" data-chart-move="${ch.id}" style="left:${ch.x}px;top:${ch.y}px;width:${ch.w}px;height:${ch.h}px">
      <div class="chart-head">
        <div><span class="chart-title" data-chart-title="${ch.id}" title="${esc(t("chart_rename_tip"))}">${esc(ch.title)}</span></div>
        <div style="display:flex;align-items:center;gap:6px">
          <select class="chart-type-sel" data-chart-type="${ch.id}" title="${esc(t("chart_type_tip"))}">${CHART_TYPES.map(([k, lbl]) => `<option value="${k}" ${ch.chartType === k ? "selected" : ""}>${esc(lbl)}</option>`).join("")}</select>
          <button class="qat-btn" style="width:18px;height:18px" title="${esc(t("delete_chart_tip"))}" data-cmd="insert.chart_delete" data-arg-id="${ch.id}">${ic("x")}</button>
        </div>
      </div>
      <div class="chart-body">${renderChartSvg(ch, dark)}
        <div class="chart-legend">${(ch.chartType === "pie" || ch.chartType === "doughnut")
          ? (ch.labels || []).map((lbl, i) => `<span><i class="chart-dot" style="background:${["#0F7643", "#2563EB", "#D97706", "#7C3AED", "#DC2626", "#0D9488"][i % 6]}"></i>${esc(lbl)}</span>`).join("")
          : (ch.series || []).map((sr) => `<span><i class="chart-dot" style="background:${esc(safeCssColor(sr.color) || "#0F7643")}"></i>${esc(sr.name)}</span>`).join("")}</div>
      </div>
      <div class="chart-selection" aria-hidden="true"></div>
      ${CHART_HANDLES.map(([dir, cur]) => `<span class="chart-handle ${dir}" data-chart-resize="${ch.id}" data-resize-dir="${dir}" style="cursor:${cur}" aria-hidden="true"></span>`).join("")}
    </div>`).join("");

  const strokesHtml = (s.strokes || []).map((st) => {
    const pts = (st.points || []).map((p) => `${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(" ");
    return `<polyline points="${pts}" fill="none" stroke="${esc(safeCssColor(st.color) || "#0F7643")}" stroke-width="${st.width}" stroke-linecap="round" stroke-linejoin="round" opacity="${st.tool === "highlighter" ? 0.35 : 0.95}"/>`;
  }).join("");
  const drawActive = state.tab === "Draw" && (s.drawTool === "pen" || s.drawTool === "highlighter");
  const sizerW = Math.min(MAX_SIZER_PX, totalTableW);
  const sizerH = Math.min(MAX_SIZER_PX, theadH + rowMetrics.totalH);

  return { showRuler, rulerHtml, inlineEditorHtml, chartsHtml, strokesHtml, drawActive, sizerW, sizerH };
}

export function renderGrid() {
  const parts = renderGridParts();
  return `<div class="grid-shell ${parts.showRuler ? "rulers-on" : ""}" id="grid-shell">
    <div id="grid-rulers-slot" style="display:contents">${parts.rulerHtml}</div>
    <div class="grid-container ${state.borderDrawMode ? `border-mode-${state.borderDrawMode}` : ""}" id="grid-scroll">
      <div class="grid-sizer" id="grid-sizer" style="width:${parts.sizerW}px;height:${parts.sizerH}px"></div>
      <div class="grid-sticky-layer"><canvas id="grid-canvas" class="grid-canvas"></canvas></div>
      <div class="chart-layer" id="chart-layer">${parts.chartsHtml}</div>
      <div class="trace-sticky-layer"><svg class="trace-overlay" id="trace-overlay"></svg></div>
      <svg class="draw-overlay ${parts.drawActive ? "active" : ""}" id="draw-overlay">${parts.strokesHtml}</svg>
    </div>
    <div id="inline-editor-slot" style="display:contents">${parts.inlineEditorHtml}</div>
  </div>`;
}

export function drawTraceArrows() {
  const svg = document.getElementById("trace-overlay");
  const gs = document.getElementById("grid-scroll");
  if (!svg || !gs || !state.snap) return;
  const precs = state.snap.tracePrecedents || [];
  const deps = state.snap.traceDependents || [];
  const cr = state.copyRange && state.copyRange.sheet === state.snap.activeSheet ? state.copyRange : null;
  if (!precs.length && !deps.length && !cr) {
    svg.innerHTML = "";
    svg.setAttribute("width", "0");
    svg.setAttribute("height", "0");
    return;
  }
  const g = getGridGeometry(state.snap);
  if (!g) return;

  const viewW = gs.clientWidth || 1280;
  const viewH = gs.clientHeight || 640;
  const scrollLeft = gs.scrollLeft || 0;
  const scrollTop = gs.scrollTop || 0;
  svg.setAttribute("width", String(viewW));
  svg.setAttribute("height", String(viewH));
  svg.style.width = `${viewW}px`;
  svg.style.height = `${viewH}px`;

  const bodyW = Math.max(0, viewW - g.headW);
  const bodyH = Math.max(0, viewH - g.theadH);
  const scrollX = g.headW + g.frozenW;
  const scrollY = g.theadH + g.frozenH;
  const scrollW = Math.max(0, viewW - scrollX);
  const scrollH = Math.max(0, viewH - scrollY);

  const qDefs = [
    { id: "cg-clip-tl", x: g.headW, y: g.theadH, w: g.frozenW, h: g.frozenH, isTop: true, isLeft: true },
    { id: "cg-clip-tr", x: scrollX, y: g.theadH, w: scrollW, h: g.frozenH, isTop: true, isLeft: false },
    { id: "cg-clip-bl", x: g.headW, y: scrollY, w: g.frozenW, h: scrollH, isTop: false, isLeft: true },
    { id: "cg-clip-br", x: scrollX, y: scrollY, w: scrollW, h: scrollH, isTop: false, isLeft: false },
  ];

  const quadOf = (r, c) => {
    const isTop = r < g.freezeRows;
    const isLeft = c < g.freezeCols;
    if (isTop && isLeft) return "cg-clip-tl";
    if (isTop) return "cg-clip-tr";
    if (isLeft) return "cg-clip-bl";
    return "cg-clip-br";
  };

  const parseAddr = (addr) => {
    const m = String(addr).match(/^([A-Za-z]+)(\d+)$/);
    if (!m) return null;
    let c = 0;
    for (const ch of m[1].toUpperCase()) c = c * 26 + (ch.charCodeAt(0) - 64);
    return [Number(m[2]) - 1, c - 1];
  };

  const centerInfo = (r, c) => {
    const rect = getCellViewportRect(r, c, scrollLeft, scrollTop, true);
    if (!rect || !(rect.w > 0 && rect.h > 0)) return null;
    const x = rect.x + rect.w * 0.5;
    const y = rect.y + rect.h * 0.5;
    const hiddenByFreeze =
      (r >= g.freezeRows && y < scrollY) ||
      (c >= g.freezeCols && x < scrollX);
    return { x, y, r, c, q: quadOf(r, c), hiddenByFreeze };
  };

  let out = `<defs>
    <marker id="arr-blue" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M 0 0 L 10 5 L 0 10 z" fill="#2563EB"/></marker>
    <marker id="arr-purple" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M 0 0 L 10 5 L 0 10 z" fill="#7C3AED"/></marker>
    <clipPath id="cg-clip-body"><rect x="${g.headW}" y="${g.theadH}" width="${bodyW}" height="${bodyH}"/></clipPath>
    ${qDefs.map((q) => `<clipPath id="${q.id}"><rect x="${q.x}" y="${q.y}" width="${q.w}" height="${q.h}"/></clipPath>`).join("")}
  </defs>`;

  // Marching-ants copy frame clipped cleanly per freeze-pane quadrant
  if (cr) {
    const cr0 = Math.max(0, Math.min(g.numRows - 1, Math.min(cr.r0, cr.r1)));
    const cr1 = Math.max(0, Math.min(g.numRows - 1, Math.max(cr.r0, cr.r1)));
    const cc0 = Math.max(0, Math.min(g.numCols - 1, Math.min(cr.c0, cr.c1)));
    const cc1 = Math.max(0, Math.min(g.numCols - 1, Math.max(cr.c0, cr.c1)));
    const docX0 = g.colLeft[cc0];
    const docX1 = g.colLeft[Math.min(g.numCols, cc1 + 1)];
    const docY0 = g.rowMetrics.topOf(cr0);
    const docY1 = g.rowMetrics.topOf(Math.min(g.numRows, cr1 + 1));

    for (const q of qDefs) {
      if (q.w <= 0 || q.h <= 0) continue;
      if (q.isTop && cr0 >= g.freezeRows) continue;
      if (!q.isTop && cr1 < g.freezeRows) continue;
      if (q.isLeft && cc0 >= g.freezeCols) continue;
      if (!q.isLeft && cc1 < g.freezeCols) continue;
      const offX = q.isLeft ? g.headW : (g.headW - scrollLeft);
      const offY = q.isTop ? g.theadH : (g.theadH - scrollTop);
      const x = docX0 + offX + 1;
      const y = docY0 + offY + 1;
      const w = Math.max(0, docX1 - docX0 - 2);
      const h = Math.max(0, docY1 - docY0 - 2);
      if (w <= 0 || h <= 0) continue;
      out += `<g clip-path="url(#${q.id})"><rect class="marching-ants-rect" x="${x.toFixed(1)}" y="${y.toFixed(1)}" width="${w.toFixed(1)}" height="${h.toFixed(1)}"/></g>`;
    }
  }

  const pickLineClip = (a, b) => {
    if (a.q === b.q) return a.q;
    if (a.hiddenByFreeze && !b.hiddenByFreeze) return a.q;
    if (b.hiddenByFreeze && !a.hiddenByFreeze) return b.q;
    if (a.hiddenByFreeze && b.hiddenByFreeze) return a.q;
    return "cg-clip-body";
  };

  const act = (precs.length || deps.length) ? centerInfo(state.snap.activeRow, state.snap.activeCol) : null;
  if (act) {
    precs.forEach((a) => {
      const rc = parseAddr(a);
      const pt = rc && centerInfo(rc[0], rc[1]);
      if (!pt) return;
      const lineClip = pickLineClip(pt, act);
      out += `<g clip-path="url(#${pt.q})"><circle cx="${pt.x.toFixed(1)}" cy="${pt.y.toFixed(1)}" r="3.5" fill="#2563EB"/></g>`;
      out += `<g clip-path="url(#${lineClip})"><line x1="${pt.x.toFixed(1)}" y1="${pt.y.toFixed(1)}" x2="${act.x.toFixed(1)}" y2="${act.y.toFixed(1)}" stroke="#2563EB" stroke-width="2" marker-end="url(#arr-blue)"/></g>`;
    });
    deps.forEach((a) => {
      const rc = parseAddr(a);
      const pt = rc && centerInfo(rc[0], rc[1]);
      if (!pt) return;
      const lineClip = pickLineClip(act, pt);
      out += `<g clip-path="url(#${act.q})"><circle cx="${act.x.toFixed(1)}" cy="${act.y.toFixed(1)}" r="3.5" fill="#7C3AED"/></g>`;
      out += `<g clip-path="url(#${lineClip})"><line x1="${act.x.toFixed(1)}" y1="${act.y.toFixed(1)}" x2="${pt.x.toFixed(1)}" y2="${pt.y.toFixed(1)}" stroke="#7C3AED" stroke-width="2" marker-end="url(#arr-purple)"/></g>`;
    });
  }
  svg.innerHTML = out;
}
