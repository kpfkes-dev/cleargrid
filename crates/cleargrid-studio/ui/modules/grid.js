// ClearGrid Studio — Virtualized grid metrics, HTML builders, canvas/chart layer, and trace arrows
import { state, esc, ic, t, colLetters, parseRangeJs, safeCssColor, safeCssFontFamily, cellMap, renderChartSvg } from "./state.js";
import { activeFormulaHighlightText, extractFormulaRefRanges } from "./formula.js";
import { borderEdgeMetrics, pickStrongerEdge, borderSpecForCell, diagBorderSvgHtml } from "./borders.js";
import { findDvRule } from "./data_validation.js";

export function buildRowMetrics(s, hiddenRows, numRows, scale) {
  const baseH = Math.max(1, Math.round(20 * scale));
  const specials = new Map();
  const rh = s.rowHeights || {};
  for (const key of Object.keys(rh)) {
    const r = Number(key);
    if (!Number.isInteger(r) || r < 0 || r >= numRows) continue;
    const custom = Number(rh[key]);
    const h = Math.max(0, Math.round((Number.isFinite(custom) && custom > 0 ? custom : 20) * scale));
    if (h !== baseH) specials.set(r, h);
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
  return { baseH, totalH, topOf, heightOf, rowWindow };
}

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

export function buildGridColgroupHtml(showHeadings, freezeCols, colWArr, cStart, cEnd, leftSpacerW, rightSpacerW, hiddenCols) {
  const hc = hiddenCols || new Set();
  let html = showHeadings ? `<col style="width:38px">` : "";
  for (let c = 0; c < freezeCols; c++) {
    if (hc.has(c)) continue;
    const w = colWArr[c];
    html += `<col style="width:${w}px;min-width:${w}px">`;
  }
  if (leftSpacerW > 0) html += `<col style="width:${leftSpacerW}px;min-width:${leftSpacerW}px">`;
  for (let c = cStart; c <= cEnd; c++) {
    if (hc.has(c)) continue;
    const w = colWArr[c];
    html += `<col style="width:${w}px;min-width:${w}px">`;
  }
  if (rightSpacerW > 0) html += `<col style="width:${rightSpacerW}px;min-width:${rightSpacerW}px">`;
  return html;
}

export function buildGridTheadHtml(s, freezeCols, colWArr, cStart, cEnd, leftSpacerW, rightSpacerW, hiddenCols) {
  if (!s.settings.showHeadings) return "";
  const hc = hiddenCols || new Set();
  let thead = `<tr><th class="grid-corner"></th>`;
  let leftAcc = 38;
  const renderColHdr = (c, frozen) => {
    const w = colWArr[c];
    const isAct = c >= s.selC0 && c <= s.selC1;
    const freezeColBorder = freezeCols > 0 && c === freezeCols - 1 ? "border-right:2px solid var(--freeze-line,#666666) !important;" : "";
    const st = frozen
      ? `style="position:sticky;left:${leftAcc}px;z-index:26;width:${w}px;min-width:${w}px;${freezeColBorder}"`
      : `style="width:${w}px;min-width:${w}px;${freezeColBorder}"`;
    leftAcc += w;
    return `<th class="col-hdr ${isAct ? "active" : ""}" data-col-hdr="${c}" ${st}>${colLetters(c)}<span class="col-resize" data-resize-col="${c}" title="${esc(t("resize_col_tip"))}"></span></th>`;
  };
  for (let c = 0; c < freezeCols; c++) {
    if (hc.has(c)) continue;
    thead += renderColHdr(c, true);
  }
  if (leftSpacerW > 0) {
    thead += `<th class="col-hdr col-spacer" aria-hidden="true" style="width:${leftSpacerW}px;min-width:${leftSpacerW}px;padding:0;border:none;background:transparent"></th>`;
    leftAcc += leftSpacerW;
  }
  for (let c = cStart; c <= cEnd; c++) {
    if (hc.has(c)) continue;
    thead += renderColHdr(c, false);
  }
  if (rightSpacerW > 0) {
    thead += `<th class="col-hdr col-spacer" aria-hidden="true" style="width:${rightSpacerW}px;min-width:${rightSpacerW}px;padding:0;border:none;background:transparent"></th>`;
  }
  thead += `</tr>`;
  return thead;
}

export function buildRulerTicksHtml(s, totalTableW, rowMetrics, scale, scrollLeft, scrollTop, viewW, viewH) {
  const headW = s.settings.showHeadings ? 38 : 0;
  const theadH = 22;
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

export function buildGridRowsHtml(s, map, hiddenRows, hiddenCols, numRows, numCols, rStart, rEnd, cStart, cEnd, freezeCols, colWArr, leftSpacerW, rightSpacerW, scale, rowMetrics, hlRanges) {
  const hc = hiddenCols || new Set();
  const topSpacerH = rowMetrics ? rowMetrics.topOf(rStart) : 0;
  const botSpacerH = rowMetrics ? Math.max(0, rowMetrics.totalH - rowMetrics.topOf(rEnd + 1)) : 0;
  let visColCount = (s.settings.showHeadings ? 1 : 0) + (leftSpacerW > 0 ? 1 : 0) + (rightSpacerW > 0 ? 1 : 0);
  for (let c = 0; c < freezeCols; c++) if (!hc.has(c)) visColCount++;
  for (let c = cStart; c <= cEnd; c++) if (!hc.has(c)) visColCount++;
  visColCount = Math.max(1, visColCount);
  let tbody = "";
  if (topSpacerH > 0) {
    tbody += `<tr style="height:${topSpacerH}px" aria-hidden="true"><td colspan="${visColCount}" style="padding:0;border:none;background:transparent"></td></tr>`;
  }
  const multiSel = s.selR1 > s.selR0 || s.selC1 > s.selC0;
  const rowHasSubtotal = new Set();
  for (const rc of map.values()) {
    if (rc && rc.border === "top_bottom" && /subtotal/i.test(String(rc.raw || ""))) rowHasSubtotal.add(rc.row);
  }
  const borderSpecCache = new Map();
  const getBorderSpec = (rr, cc) => {
    const k = `${rr}:${cc}`;
    if (borderSpecCache.has(k)) return borderSpecCache.get(k);
    const rc = map.get(k);
    const sp = borderSpecForCell(rr, rc, rowHasSubtotal.has(rr));
    borderSpecCache.set(k, sp);
    return sp;
  };
  const getRightEdge = (rr, cc) => {
    if (rr < 0) return null;
    if (cc < 0) {
      const sp = getBorderSpec(rr, 0);
      return sp && sp.l;
    }
    const sp = getBorderSpec(rr, cc);
    const rSp = getBorderSpec(rr, cc + 1);
    return pickStrongerEdge(sp && sp.r, rSp && rSp.l);
  };
  const getBottomEdge = (rr, cc) => {
    if (cc < 0) return null;
    if (rr < 0) {
      const sp = getBorderSpec(0, cc);
      return sp && sp.t;
    }
    const sp = getBorderSpec(rr, cc);
    const bSp = getBorderSpec(rr + 1, cc);
    return pickStrongerEdge(sp && sp.b, bSp && bSp.t);
  };
  const edgeOverhang = (edge, isStart) => {
    if (!edge || edge.style === "double") return 1;
    const m = borderEdgeMetrics(edge);
    if (!m) return 1;
    return isStart ? Math.max(1, m.w - m.off) : Math.max(1, 1 + m.off);
  };
  const borderEdgeSpanHtml = (orient, edge, anchorPx, startPx, endPx) => {
    const m = borderEdgeMetrics(edge);
    if (!m) return "";
    const posSide = orient === "r" ? "right" : orient === "l" ? "left" : orient === "t" ? "top" : "bottom";
    const isV = orient === "r" || orient === "l";
    const startSide = isV ? "top" : "left";
    const endSide = isV ? "bottom" : "right";
    const dim = isV ? "width" : "height";
    const borderProp = isV ? "border-right" : "border-bottom";
    const bg = m.line === "solid"
      ? `background:${esc(m.color)};`
      : (m.line === "double"
        ? `background:var(--grid-bg,#FFFFFF);${borderProp}:${m.w}px double ${esc(m.color)};`
        : `${borderProp}:${m.w}px ${m.line} ${esc(m.color)};`);
    return `<span class="b-edge" style="${posSide}:-${anchorPx}px;${startSide}:-${startPx}px;${endSide}:-${endPx}px;${dim}:${m.w}px;${bg}"></span>`;
  };
  const renderCellTd = (r, c, frozenLeft) => {
    const cell = map.get(`${r}:${c}`);
    const isAct = r === s.activeRow && c === s.activeCol;
    const inSel = r >= s.selR0 && r <= s.selR1 && c >= s.selC0 && c <= s.selC1;
    const classes = ["cell"];
    if (inSel && !isAct) classes.push("in-sel");
    if (inSel && multiSel) {
      if (r === s.selR0) classes.push("sel-top");
      if (r === s.selR1) classes.push("sel-bot");
      if (c === s.selC0) classes.push("sel-left");
      if (c === s.selC1) classes.push("sel-right");
    }
    if (isAct) classes.push("active-cell");
    for (const rg of hlRanges) {
      if (r >= rg.r0 && r <= rg.r1 && c >= rg.c0 && c <= rg.c1) {
        classes.push(`ref-hl-${rg.idx}`);
      }
    }
    let extraAttrs = "";
    if (cell) {
      if (cell.wrap) classes.push("wrap");
      if (cell.isError) classes.push("is-error");
      if (cell.traceRole === "precedent") classes.push("trace-prec");
      if (cell.traceRole === "dependent") classes.push("trace-dep");
      if (cell.prStatus) classes.push("pr-cell");
      if (cell.spillOrigin) {
        classes.push("spill-child");
        extraAttrs += ` data-spill-origin="${esc(cell.spillOrigin)}" title="${esc(t("spill_readonly", { origin: cell.spillOrigin }))}"`;
      }
    }
    let style = "";
    if (frozenLeft != null) {
      style += `position:sticky;left:${frozenLeft}px;z-index:12;background:var(--grid-bg);`;
    }
    if (cell) {
      const cellBg = safeCssColor(cell.bgColor) || safeCssColor(cell.condBg);
      if (cellBg) style += `background:${esc(cellBg)};`;
      const cellFg = safeCssColor(cell.fgColor) || safeCssColor(cell.condFg);
      if (cellFg) style += `color:${esc(cellFg)};`;
      if (cell.bold) style += `font-weight:700;`;
      if (cell.italic) style += `font-style:italic;`;
      if (cell.underline && cell.strikethrough) style += `text-decoration:underline line-through;`;
      else if (cell.underline) style += `text-decoration:underline;`;
      else if (cell.strikethrough) style += `text-decoration:line-through;`;
      if (cell.fontSize && cell.fontSize !== 11) style += `font-size:${esc(cell.fontSize)}px;`;
      const cellFont = safeCssFontFamily(cell.fontFamily);
      if (cell.fontFamily && cell.fontFamily !== "Inter" && cellFont) style += `font-family:'${esc(cellFont)}',var(--font-ui);`;
    } else {
      if (s.settings.defaultFontSize && s.settings.defaultFontSize !== 11) style += `font-size:${esc(s.settings.defaultFontSize)}px;`;
      const defFont = safeCssFontFamily(s.settings.defaultFont);
      if (s.settings.defaultFont && s.settings.defaultFont !== "Inter" && defFont) style += `font-family:'${esc(defFont)}',var(--font-ui);`;
    }
    const ownSpec = getBorderSpec(r, c);
    if (ownSpec && ownSpec.bg) {
      const specBg = safeCssColor(ownSpec.bg);
      if (specBg) style += `background:${esc(specBg)};`;
    }
    const rightEdge = getRightEdge(r, c);
    const bottomEdge = getBottomEdge(r, c);
    const onFreezeBot = s.freezeRows > 0 && r === s.freezeRows - 1;
    const onFreezeRight = s.freezeCols > 0 && c === s.freezeCols - 1;
    const onSelEdgeR = multiSel && r >= s.selR0 && r <= s.selR1 && (c === s.selC1 || c === s.selC0 - 1);
    const onSelEdgeB = multiSel && c >= s.selC0 && c <= s.selC1 && (r === s.selR1 || r === s.selR0 - 1);
    const onSelEdgeT = multiSel && c >= s.selC0 && c <= s.selC1 && r === s.selR0;
    const onSelEdgeL = multiSel && r >= s.selR0 && r <= s.selR1 && c === s.selC0;
    let borderEdgesHtml = "";
    if (rightEdge && !onFreezeRight && !onSelEdgeR) {
      const mr = borderEdgeMetrics(rightEdge);
      const hTop = pickStrongerEdge(getBottomEdge(r - 1, c), getBottomEdge(r - 1, c + 1));
      const hBot = pickStrongerEdge(getBottomEdge(r, c), getBottomEdge(r, c + 1));
      borderEdgesHtml += borderEdgeSpanHtml("r", rightEdge, 1 + mr.off, edgeOverhang(hTop, true), edgeOverhang(hBot, false));
    }
    if (bottomEdge && !onFreezeBot && !onSelEdgeB) {
      const mb = borderEdgeMetrics(bottomEdge);
      const vLeft = pickStrongerEdge(getRightEdge(r, c - 1), getRightEdge(r + 1, c - 1));
      const vRight = pickStrongerEdge(getRightEdge(r, c), getRightEdge(r + 1, c));
      borderEdgesHtml += borderEdgeSpanHtml("b", bottomEdge, 1 + mb.off, edgeOverhang(vLeft, true), edgeOverhang(vRight, false));
    }
    const prevHidden = r > 0 && hiddenRows.has(r - 1);
    const showTopEdge = (r === 0 || r === rStart || (s.freezeRows > 0 && r === s.freezeRows) || prevHidden) && ownSpec && ownSpec.t;
    if (showTopEdge && !onSelEdgeT) {
      const mt = borderEdgeMetrics(ownSpec.t);
      const vLeft = pickStrongerEdge(getRightEdge(r - 1, c - 1), getRightEdge(r, c - 1));
      const vRight = pickStrongerEdge(getRightEdge(r - 1, c), getRightEdge(r, c));
      const anchorT = (r === 0 || (s.freezeRows > 0 && r === s.freezeRows)) ? 0 : Math.max(1, mt.w - mt.off);
      borderEdgesHtml += borderEdgeSpanHtml("t", ownSpec.t, anchorT, edgeOverhang(vLeft, true), edgeOverhang(vRight, false));
    }
    const showLeftEdge = (c === 0 || c === cStart || (freezeCols > 0 && c === freezeCols)) && ownSpec && ownSpec.l;
    if (showLeftEdge && !onSelEdgeL) {
      const ml = borderEdgeMetrics(ownSpec.l);
      const hTop = pickStrongerEdge(getBottomEdge(r - 1, c - 1), getBottomEdge(r - 1, c));
      const hBot = pickStrongerEdge(getBottomEdge(r, c - 1), getBottomEdge(r, c));
      const anchorL = (c === 0 || (freezeCols > 0 && c === freezeCols)) ? 0 : Math.max(1, ml.w - ml.off);
      borderEdgesHtml += borderEdgeSpanHtml("l", ownSpec.l, anchorL, edgeOverhang(hTop, true), edgeOverhang(hBot, false));
    }
    if (borderEdgesHtml) classes.push("has-b-edge");
    if (onFreezeBot) style += `border-bottom:2px solid var(--freeze-line,#666666) !important;`;
    if (onFreezeRight) style += `border-right:2px solid var(--freeze-line,#666666) !important;`;

    const hAlign = cell && cell.hAlign !== "auto" ? cell.hAlign : (cell && (cell.kind === "number" || cell.kind === "array") ? "right" : cell && cell.kind === "bool" ? "center" : "left");
    let inner = "";
    if (cell && cell.dataBarPct != null) {
      const frac = Math.max(0, Math.min(1, Number(cell.dataBarPct) || 0));
      const barColor = safeCssColor(cell.dataBarColor) || "#93C5FD";
      inner += `<span class="data-bar" style="width:calc((100% - 12px) * ${frac.toFixed(4)});background:${esc(barColor)}"></span>`;
    }
    if (cell && cell.checkbox != null) {
      inner += `<div class="cell-inner center"><input type="checkbox" ${cell.checkbox ? "checked" : ""} data-cb-cell="${r}:${c}"></div>`;
    } else if (cell && cell.sparkline && cell.sparkline.length > 1) {
      const mn = Math.min(...cell.sparkline), mx = Math.max(...cell.sparkline), sp = Math.max(1e-6, mx - mn);
      const pts = cell.sparkline.map((v, i) => `${(i / (cell.sparkline.length - 1)) * 74},${15 - ((v - mn) / sp) * 13}`).join(" ");
      inner += `<div class="cell-inner center"><svg width="78" height="16"><polyline points="${pts}" fill="none" stroke="var(--accent)" stroke-width="1.5"/></svg></div>`;
    } else {
      const iconHtml = cell && cell.iconTier != null
        ? `<span class="cond-arrow ${cell.iconTier > 0 ? "up" : cell.iconTier < 0 ? "down" : "flat"}" aria-hidden="true"></span>`
        : "";
      const disp = cell ? esc(cell.display) : "";
      inner += `<div class="cell-inner ${hAlign}">${iconHtml}<span class="cell-text">${disp}</span></div>`;
    }
    if (cell && cell.comment) inner += `<span class="comment-tri" title="${esc(cell.comment)}"></span>`;
    if (borderEdgesHtml) inner += borderEdgesHtml;
    if (ownSpec && (ownSpec.dd || ownSpec.du)) inner += diagBorderSvgHtml(ownSpec);
    if (cell && cell.inFilterRow) {
      classes.push("has-filter-arrow");
      const fcDef = (s.filterColumns || []).find((f) => f.col === c);
      const fAct = !!(fcDef && fcDef.active);
      inner += `<button class="filter-arrow ${fAct ? "active" : ""}" data-filter-col="${c}" title="${esc(t("filter_col_tip"))}">${fAct ? ic("filterFunnel") : "▾"}</button>`;
    }
    if (isAct && !state.editing) {
      const dvRule = findDvRule(s, r, c);
      if (dvRule && dvRule.kind === "list" && dvRule.showDropdown !== false) {
        inner += `<button class="dv-arrow" data-dv-open="${r}:${c}" title="${esc(t("dv_btn"))}">▾</button>`;
      }
    }
    if (isAct && state.editing && state.editing.row === r && state.editing.col === c) {
      inner += `<input id="inline-editor" class="inline-editor" autocomplete="off" autocorrect="off" autocapitalize="off" spellcheck="false" value="${esc(state.editing.text)}">`;
    }
    if (isAct && !state.editing) inner += `<span class="fill-handle" data-fill-handle="1" title="${esc(t("fill_handle_tip"))}"></span>`;
    return `<td class="${classes.join(" ")}" data-r="${r}" data-c="${c}"${extraAttrs} style="${style}">${inner}</td>`;
  };
  const anyFilterActive = (s.filterColumns || []).some((fc) => fc.active);
  const fltRangeB = anyFilterActive && s.filterRange ? parseRangeJs(s.filterRange) : null;
  for (let r = rStart; r <= rEnd; r++) {
    if (hiddenRows.has(r)) continue;
    const rh = rowMetrics ? rowMetrics.heightOf(r) : Math.round((s.rowHeights[r] || 20) * scale);
    const isRowAct = r >= s.selR0 && r <= s.selR1;
    const isRowFiltered = fltRangeB && r > fltRangeB.r0 && r <= fltRangeB.r1;
    tbody += `<tr style="height:${rh}px">`;
    if (s.settings.showHeadings) {
      const freezeRowStyle = s.freezeRows > 0 && r === s.freezeRows - 1 ? ` style="border-bottom:2px solid var(--freeze-line,#666666) !important"` : "";
      tbody += `<th class="row-hdr ${isRowAct ? "active" : ""} ${isRowFiltered ? "filter-row-active" : ""}" data-row-hdr="${r}"${freezeRowStyle}>${r + 1}</th>`;
    }
    let fLeft = s.settings.showHeadings ? 38 : 0;
    for (let c = 0; c < freezeCols; c++) {
      if (hc.has(c)) continue;
      tbody += renderCellTd(r, c, fLeft);
      fLeft += colWArr[c];
    }
    if (leftSpacerW > 0) {
      tbody += `<td aria-hidden="true" style="padding:0;border:none;background:transparent"></td>`;
    }
    for (let c = cStart; c <= cEnd; c++) {
      if (hc.has(c)) continue;
      tbody += renderCellTd(r, c, null);
    }
    if (rightSpacerW > 0) {
      tbody += `<td aria-hidden="true" style="padding:0;border:none;background:transparent"></td>`;
    }
    tbody += `</tr>`;
  }
  if (botSpacerH > 0) {
    tbody += `<tr style="height:${botSpacerH}px" aria-hidden="true"><td colspan="${visColCount}" style="padding:0;border:none;background:transparent"></td></tr>`;
  }
  return tbody;
}

export function renderGrid() {
  const s = state.snap;
  const map = cellMap();
  const hiddenRows = new Set(s.hiddenRows || []);
  const hiddenCols = new Set(s.hiddenCols || []);
  const scale = (s.zoom || 100) / 100;
  const overscanRows = 6;
  const overscanCols = 3;
  const scrollEl = document.getElementById("grid-scroll");
  const viewH = (scrollEl && scrollEl.clientHeight) || 640;
  const viewW = (scrollEl && scrollEl.clientWidth) || 1280;
  const scrollTop = scrollEl ? scrollEl.scrollTop : state.gridScrollTop || 0;
  const scrollLeft = scrollEl ? scrollEl.scrollLeft : state.gridScrollLeft || 0;
  state.gridScrollTop = scrollTop;
  state.gridScrollLeft = scrollLeft;

  let maxDataRow = s.activeRow || 0;
  let maxDataCol = s.activeCol || 0;
  for (const c of s.cells) {
    if (c.row > maxDataRow) maxDataRow = c.row;
    if (c.col > maxDataCol) maxDataCol = c.col;
  }
  const numRows = Math.max(1000, maxDataRow + 50);
  const numCols = Math.max(50, maxDataCol + 8);
  const freezeCols = Math.max(0, Math.min(s.freezeCols || 0, numCols));

  let totalTableW = s.settings.showHeadings ? 38 : 0;
  const colWArr = new Array(numCols);
  const colLeft = new Array(numCols);
  let xAcc = 0;
  for (let c = 0; c < numCols; c++) {
    const w = hiddenCols.has(c) ? 0 : Math.round((s.colWidths[c] || 92) * scale);
    colWArr[c] = w;
    colLeft[c] = xAcc;
    xAcc += w;
    totalTableW += w;
  }

  const rowMetrics = buildRowMetrics(s, hiddenRows, numRows, scale);
  const { rStart, rEnd } = rowMetrics.rowWindow(scrollTop, viewH, overscanRows);
  const cw = computeColWindow(scrollLeft, viewW, colLeft, colWArr, numCols, freezeCols, overscanCols);
  state.lastRStart = rStart;
  state.lastREnd = rEnd;
  state.lastCStart = cw.cStart;
  state.lastCEnd = cw.cEnd;
  state.virtualMeta = { numRows, numCols, totalTableW, rowH: rowMetrics.baseH, rowMetrics, overscanRows, overscanCols, freezeCols, hiddenCols, colWArr, colLeft, scale };

  const colgroup = buildGridColgroupHtml(s.settings.showHeadings, freezeCols, colWArr, cw.cStart, cw.cEnd, cw.leftSpacerW, cw.rightSpacerW, hiddenCols);
  const thead = buildGridTheadHtml(s, freezeCols, colWArr, cw.cStart, cw.cEnd, cw.leftSpacerW, cw.rightSpacerW, hiddenCols);
  const hlRanges = extractFormulaRefRanges(activeFormulaHighlightText());
  const tbody = buildGridRowsHtml(s, map, hiddenRows, hiddenCols, numRows, numCols, rStart, rEnd, cw.cStart, cw.cEnd, freezeCols, colWArr, cw.leftSpacerW, cw.rightSpacerW, scale, rowMetrics, hlRanges);
  const rulerTicks = buildRulerTicksHtml(s, totalTableW, rowMetrics, scale, scrollLeft, scrollTop, viewW, viewH);
  const showRuler = !!s.settings.showRuler;
  const rulerHtml = showRuler ? `<div class="ruler-corner" aria-hidden="true"><span>px</span></div>
    <div class="ruler-top" id="ruler-top"><div class="ruler-inner" id="ruler-top-inner" style="width:${totalTableW}px;transform:translateX(-${scrollLeft}px)">${rulerTicks.top}</div></div>
    <div class="ruler-left" id="ruler-left"><div class="ruler-inner" id="ruler-left-inner" style="height:${22 + rowMetrics.totalH}px;transform:translateY(-${scrollTop}px)">${rulerTicks.left}</div></div>` : "";

  const dark = document.documentElement.classList.contains("dark");
  const CHART_TYPES = [
    ["bar", t("chart_type_column")], ["stacked_bar", t("chart_type_stacked")], ["hbar", t("chart_type_bar_h")],
    ["line", t("chart_type_line")], ["area", t("chart_type_area")], ["pie", t("chart_type_pie")],
    ["doughnut", t("chart_type_doughnut")], ["scatter", t("chart_type_scatter")],
  ];
  const CHART_HANDLES = [["n", "ns-resize"], ["s", "ns-resize"], ["e", "ew-resize"], ["w", "ew-resize"], ["nw", "nwse-resize"], ["ne", "nesw-resize"], ["sw", "nesw-resize"], ["se", "nwse-resize"]];
  const charts = (s.charts || []).map((ch) => `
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
          : (ch.series || []).map((sr) => `<span><i class="chart-dot" style="background:${sr.color}"></i>${esc(sr.name)}</span>`).join("")}</div>
      </div>
      <div class="chart-selection" aria-hidden="true"></div>
      ${CHART_HANDLES.map(([dir, cur]) => `<span class="chart-handle ${dir}" data-chart-resize="${ch.id}" data-resize-dir="${dir}" style="cursor:${cur}" aria-hidden="true"></span>`).join("")}
    </div>`).join("");

  const strokes = (s.strokes || []).map((st) => {
    const pts = (st.points || []).map((p) => `${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(" ");
    return `<polyline points="${pts}" fill="none" stroke="${esc(st.color)}" stroke-width="${st.width}" stroke-linecap="round" stroke-linejoin="round" opacity="${st.tool === "highlighter" ? 0.35 : 0.95}"/>`;
  }).join("");
  const drawActive = state.tab === "Draw" && (s.drawTool === "pen" || s.drawTool === "highlighter");

  return `<div class="grid-shell ${showRuler ? "rulers-on" : ""}">
    ${rulerHtml}
    <div class="grid-container ${state.borderDrawMode ? `border-mode-${state.borderDrawMode}` : ""}" id="grid-scroll">
      <table class="grid-table ${s.settings.showGridlines ? "" : "no-gridlines"}" style="width:${totalTableW}px;min-width:${totalTableW}px"><colgroup id="grid-colgroup">${colgroup}</colgroup><thead id="grid-thead">${thead}</thead><tbody id="grid-tbody">${tbody}</tbody></table>
      <svg class="trace-overlay" id="trace-overlay"></svg>
      ${charts}
      <svg class="draw-overlay ${drawActive ? "active" : ""}" id="draw-overlay">${strokes}</svg>
    </div>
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
    return;
  }
  const gRect = gs.getBoundingClientRect();
  const sl = gs.scrollLeft, st = gs.scrollTop;
  const table = gs.querySelector(".grid-table");
  if (table) {
    svg.setAttribute("width", String(table.scrollWidth));
    svg.setAttribute("height", String(table.scrollHeight));
  }
  const parseAddr = (addr) => {
    const m = String(addr).match(/^([A-Za-z]+)(\d+)$/);
    if (!m) return null;
    let c = 0;
    for (const ch of m[1].toUpperCase()) c = c * 26 + (ch.charCodeAt(0) - 64);
    return [Number(m[2]) - 1, c - 1];
  };
  const centerOf = (r, c) => {
    const td = gs.querySelector(`td.cell[data-r="${r}"][data-c="${c}"]`);
    if (!td) return null;
    const b = td.getBoundingClientRect();
    if (!(b.width > 0 && b.height > 0)) return null;
    return [b.left - gRect.left + sl + b.width / 2, b.top - gRect.top + st + b.height / 2];
  };
  let out = `<defs>
    <marker id="arr-blue" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M 0 0 L 10 5 L 0 10 z" fill="#2563EB"/></marker>
    <marker id="arr-purple" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M 0 0 L 10 5 L 0 10 z" fill="#7C3AED"/></marker>
  </defs>`;
  if (cr) {
    const tl = gs.querySelector(`td.cell[data-r="${cr.r0}"][data-c="${cr.c0}"]`);
    const br = gs.querySelector(`td.cell[data-r="${cr.r1}"][data-c="${cr.c1}"]`);
    if (tl && br) {
      const b1 = tl.getBoundingClientRect(), b2 = br.getBoundingClientRect();
      if (b1.width > 0 && b1.height > 0 && b2.width > 0 && b2.height > 0) {
        const x = b1.left - gRect.left + sl + 1;
        const y = b1.top - gRect.top + st + 1;
        const w = Math.max(0, b2.right - b1.left - 2);
        const h = Math.max(0, b2.bottom - b1.top - 2);
        out += `<rect class="marching-ants-rect" x="${x.toFixed(1)}" y="${y.toFixed(1)}" width="${w.toFixed(1)}" height="${h.toFixed(1)}"/>`;
      }
    }
  }
  const act = (precs.length || deps.length) ? centerOf(state.snap.activeRow, state.snap.activeCol) : null;
  if (act) {
    precs.forEach((a) => {
      const rc = parseAddr(a);
      const pt = rc && centerOf(rc[0], rc[1]);
      if (!pt) return;
      out += `<circle cx="${pt[0].toFixed(1)}" cy="${pt[1].toFixed(1)}" r="3.5" fill="#2563EB"/>`;
      out += `<line x1="${pt[0].toFixed(1)}" y1="${pt[1].toFixed(1)}" x2="${act[0].toFixed(1)}" y2="${act[1].toFixed(1)}" stroke="#2563EB" stroke-width="2" marker-end="url(#arr-blue)"/>`;
    });
    deps.forEach((a) => {
      const rc = parseAddr(a);
      const pt = rc && centerOf(rc[0], rc[1]);
      if (!pt) return;
      out += `<circle cx="${act[0].toFixed(1)}" cy="${act[1].toFixed(1)}" r="3.5" fill="#7C3AED"/>`;
      out += `<line x1="${act[0].toFixed(1)}" y1="${act[1].toFixed(1)}" x2="${pt[0].toFixed(1)}" y2="${pt[1].toFixed(1)}" stroke="#7C3AED" stroke-width="2" marker-end="url(#arr-purple)"/>`;
    });
  }
  svg.innerHTML = out;
}
