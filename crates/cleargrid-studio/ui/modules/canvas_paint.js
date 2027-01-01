// ClearGrid Studio — Canvas 2D layer painting (patterns, borders, text styles/rotation, controls, headers)
import { state, colLetters, parseRangeJs, safeCssColor, safeCssFontFamily } from "./state.js";
import { borderEdgeMetrics, pickStrongerEdge, borderSpecForCell } from "./borders.js";
import { colorWithAlpha, getFilterBtnRect, parseCssColorToRgb } from "./canvas_geometry.js";

function rgbToHsl(r, g, b) {
  const rn = r / 255, gn = g / 255, bn = b / 255;
  const mx = Math.max(rn, gn, bn), mn = Math.min(rn, gn, bn);
  let h = 0, s = 0;
  const l = (mx + mn) * 0.5;
  if (mx !== mn) {
    const d = mx - mn;
    s = l > 0.5 ? d / (2 - mx - mn) : d / (mx + mn);
    if (mx === rn) h = (gn - bn) / d + (gn < bn ? 6 : 0);
    else if (mx === gn) h = (bn - rn) / d + 2;
    else h = (rn - gn) / d + 4;
    h *= 60;
  }
  return [h, s, l];
}

function hslToHex(h, s, l) {
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = l - c * 0.5;
  let r = 0, g = 0, b = 0;
  if (h < 60) { r = c; g = x; }
  else if (h < 120) { r = x; g = c; }
  else if (h < 180) { g = c; b = x; }
  else if (h < 240) { g = x; b = c; }
  else if (h < 300) { r = x; b = c; }
  else { r = c; b = x; }
  const hex = (v) => Math.max(0, Math.min(255, Math.round((v + m) * 255))).toString(16).padStart(2, "0");
  return `#${hex(r)}${hex(g)}${hex(b)}`;
}

function adaptBgForDark(color, isDark) {
  if (!isDark || !color) return color;
  const rgb = parseCssColorToRgb(color);
  if (!rgb) return color;
  const [h, s, l] = rgbToHsl(rgb[0], rgb[1], rgb[2]);
  if (l <= 0.78) return color;
  const nextL = s < 0.2 ? 0.14 : 0.19;
  const nextS = Math.min(s * 0.72, 0.58);
  return hslToHex(h, nextS, nextL);
}

function adaptFgForDark(color, bgColor, isDark) {
  if (!isDark || !color) return color;
  const fgRgb = parseCssColorToRgb(color);
  if (!fgRgb) return color;
  const bgRgb = parseCssColorToRgb(bgColor) || [20, 23, 26];
  const [, , bgL] = rgbToHsl(bgRgb[0], bgRgb[1], bgRgb[2]);
  if (bgL >= 0.45) return color;
  const [h, s, l] = rgbToHsl(fgRgb[0], fgRgb[1], fgRgb[2]);
  if (l >= 0.58) return color;
  const nextL = s < 0.15 ? 0.88 : 0.76;
  const nextS = s < 0.15 ? s : Math.max(s, 0.65);
  return hslToHex(h, nextS, nextL);
}

function resolveBorderColor(edgeColor, strong, tokens) {
  const safe = safeCssColor(edgeColor);
  if (safe) {
    if (tokens.isDark) {
      const rgb = parseCssColorToRgb(safe);
      if (rgb) {
        const [h, s, l] = rgbToHsl(rgb[0], rgb[1], rgb[2]);
        if (l > 0.72) return hslToHex(h, Math.min(s, 0.18), 0.24);
        if (l < 0.20) return hslToHex(h, Math.max(s, 0.3), 0.42);
      }
    }
    return safe;
  }
  return strong ? tokens.accountingBorderStrong : tokens.accountingBorder;
}

const REF_COLORS = ["#2563EB", "#DC2626", "#7C3AED", "#D97706", "#0D9488", "#DB2777"];
const patternCache = new Map();
const textWidthCache = new Map();
let textWidthCacheScale = -1;

export function clearTextWidthCache() {
  textWidthCache.clear();
  textWidthCacheScale = -1;
}

function measureTextCached(ctx, text) {
  if (!text) return 0;
  const key = `${ctx.font}\0${text}`;
  const hit = textWidthCache.get(key);
  if (hit !== undefined) return hit;
  if (textWidthCache.size > 4096) textWidthCache.clear();
  const w = ctx.measureText(text).width;
  textWidthCache.set(key, w);
  return w;
}

export function setTextWidthCacheScale(scale) {
  if (textWidthCacheScale !== scale) {
    textWidthCache.clear();
    textWidthCacheScale = scale;
  }
}

function getBorderSpec(g, cache, r, c) {
  const k = `${r}:${c}`;
  if (cache.has(k)) return cache.get(k);
  const rc = g.map.get(k);
  const sp = borderSpecForCell(r, rc, g.rowHasSubtotal.has(r));
  cache.set(k, sp);
  return sp;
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

function getFillPattern(ctx, type, fg, bg, dpr) {
  if (!type || type === "none" || type === "solid") return null;
  const c = safeCssColor(fg) || "#64748B";
  const b = safeCssColor(bg) || "transparent";
  const tileScale = Math.min(4, Math.max(1, Math.round(dpr * 2) / 2));
  const key = `${type}|${c}|${b}|${tileScale}`;
  if (patternCache.has(key)) return patternCache.get(key);

  const sz = type.startsWith("gray") ? 4 : 6;
  const tile = document.createElement("canvas");
  tile.width = Math.max(1, Math.round(sz * tileScale));
  tile.height = Math.max(1, Math.round(sz * tileScale));
  const tctx = tile.getContext("2d");
  if (!tctx) return null;
  tctx.setTransform(tileScale, 0, 0, tileScale, 0, 0);

  if (type === "gray75") {
    tctx.fillStyle = c;
    tctx.fillRect(0, 0, 4, 4);
    if (b !== "transparent") {
      tctx.fillStyle = b;
      tctx.fillRect(0, 0, 1.5, 1.5);
    } else {
      tctx.clearRect(0, 0, 1.5, 1.5);
    }
  } else if (type === "gray50") {
    tctx.fillStyle = c;
    tctx.fillRect(0, 0, 2, 2);
    tctx.fillRect(2, 2, 2, 2);
  } else if (type === "gray25") {
    tctx.fillStyle = c;
    tctx.fillRect(0, 0, 1.5, 1.5);
  } else {
    tctx.strokeStyle = c;
    if (type === "stripe_h") {
      tctx.lineWidth = 1.5;
      tctx.beginPath(); tctx.moveTo(0, 2); tctx.lineTo(6, 2); tctx.stroke();
    } else if (type === "stripe_v") {
      tctx.lineWidth = 1.5;
      tctx.beginPath(); tctx.moveTo(2, 0); tctx.lineTo(2, 6); tctx.stroke();
    } else if (type === "stripe_dd") {
      tctx.lineWidth = 1.3;
      tctx.beginPath();
      tctx.moveTo(0, 0); tctx.lineTo(6, 6);
      tctx.moveTo(-3, 3); tctx.lineTo(3, 9);
      tctx.moveTo(3, -3); tctx.lineTo(9, 3);
      tctx.stroke();
    } else if (type === "stripe_du") {
      tctx.lineWidth = 1.3;
      tctx.beginPath();
      tctx.moveTo(0, 6); tctx.lineTo(6, 0);
      tctx.moveTo(-3, 3); tctx.lineTo(3, -3);
      tctx.moveTo(3, 9); tctx.lineTo(9, 3);
      tctx.stroke();
    } else if (type === "grid") {
      tctx.lineWidth = 1;
      tctx.beginPath();
      tctx.moveTo(0, 0.5); tctx.lineTo(6, 0.5);
      tctx.moveTo(0.5, 0); tctx.lineTo(0.5, 6);
      tctx.stroke();
    } else if (type === "trellis") {
      tctx.lineWidth = 1;
      tctx.beginPath();
      tctx.moveTo(0, 0); tctx.lineTo(6, 6);
      tctx.moveTo(0, 6); tctx.lineTo(6, 0);
      tctx.stroke();
    } else {
      return null;
    }
  }

  const pat = ctx.createPattern(tile, "repeat");
  if (pat && typeof DOMMatrix === "function" && pat.setTransform && tileScale !== 1) {
    pat.setTransform(new DOMMatrix().scale(1 / tileScale, 1 / tileScale));
  }
  if (patternCache.size > 256) patternCache.clear();
  patternCache.set(key, pat);
  return pat;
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
      ctx.moveTo(mx - off, y1); ctx.lineTo(mx - off, y2);
      ctx.moveTo(mx + off, y1); ctx.lineTo(mx + off, y2);
      ctx.stroke();
    } else {
      const my = Math.floor(y1) + 0.5;
      ctx.beginPath();
      ctx.moveTo(x1, my - off); ctx.lineTo(x2, my - off);
      ctx.moveTo(x1, my + off); ctx.lineTo(x2, my + off);
      ctx.stroke();
    }
  } else {
    const w = m.w;
    ctx.lineWidth = w;
    ctx.setLineDash(edgeDashPattern(edge.style));
    ctx.beginPath();
    if (isVertical) {
      const ax = w % 2 === 1 ? Math.floor(x1) + 0.5 : Math.round(x1);
      ctx.moveTo(ax, y1); ctx.lineTo(ax, y2);
    } else {
      const ay = w % 2 === 1 ? Math.floor(y1) + 0.5 : Math.round(y1);
      ctx.moveTo(x1, ay); ctx.lineTo(x2, ay);
    }
    ctx.stroke();
  }
  ctx.restore();
}

function truncateText(ctx, text, maxW) {
  if (!text || maxW <= 0) return "";
  if (measureTextCached(ctx, text) <= maxW) return text;
  const ell = "…";
  const ellW = measureTextCached(ctx, ell);
  if (ellW >= maxW) return "";
  let lo = 0, hi = text.length;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (measureTextCached(ctx, text.slice(0, mid)) + ellW <= maxW) lo = mid;
    else hi = mid - 1;
  }
  return lo > 0 ? text.slice(0, lo) + ell : "";
}

function resolveUnderlineStyle(cell) {
  const s = cell && cell.underlineStyle ? String(cell.underlineStyle) : "";
  if (s && s !== "none") return s;
  return cell && cell.underline ? "single" : "none";
}

function strokeLine(ctx, x1, y1, x2, y2) {
  ctx.beginPath();
  ctx.moveTo(x1, y1);
  ctx.lineTo(x2, y2);
  ctx.stroke();
}

function drawTextDecorations(ctx, underlineStyle, strike, x0, x1, yCenter, fontPx, color, acctX0, acctX1, acctBottomY) {
  if (underlineStyle === "none" && !strike) return;
  ctx.save();
  ctx.strokeStyle = color;
  ctx.lineWidth = 1;
  if (underlineStyle === "single") {
    const uy = Math.round(yCenter + fontPx * 0.46) + 0.5;
    strokeLine(ctx, x0, uy, x1, uy);
  } else if (underlineStyle === "double") {
    const uy = Math.round(yCenter + fontPx * 0.42) + 0.5;
    strokeLine(ctx, x0, uy - 1, x1, uy - 1);
    strokeLine(ctx, x0, uy + 1.5, x1, uy + 1.5);
  } else if (underlineStyle === "single_accounting") {
    const uy = Math.round(acctBottomY) + 0.5;
    strokeLine(ctx, acctX0, uy, acctX1, uy);
  } else if (underlineStyle === "double_accounting") {
    const uy = Math.round(acctBottomY - 1.5) + 0.5;
    strokeLine(ctx, acctX0, uy - 1, acctX1, uy - 1);
    strokeLine(ctx, acctX0, uy + 1.5, acctX1, uy + 1.5);
  }
  if (strike) {
    const sy = Math.round(yCenter) + 0.5;
    strokeLine(ctx, x0, sy, x1, sy);
  }
  ctx.restore();
}

function drawWrappedText(ctx, text, x, y, w, h, hAlign, vAlign, fontPx, lineH, underlineStyle, strike, color) {
  const paragraphs = String(text).replace(/\r\n?/g, "\n").split("\n");
  const lines = [];
  const pushBrokenWord = (word) => {
    let chunk = "";
    for (const ch of word) {
      const next = chunk + ch;
      if (measureTextCached(ctx, next) <= w || !chunk) chunk = next;
      else {
        lines.push(chunk);
        chunk = ch;
      }
    }
    return chunk;
  };
  for (let p = 0; p < paragraphs.length; p++) {
    const words = paragraphs[p].split(/[ \t]+/);
    let cur = "";
    for (let i = 0; i < words.length; i++) {
      const wd = words[i];
      if (!wd) continue;
      const next = cur ? cur + " " + wd : wd;
      if (measureTextCached(ctx, next) <= w) {
        cur = next;
      } else if (!cur) {
        cur = pushBrokenWord(wd);
      } else {
        lines.push(cur);
        cur = measureTextCached(ctx, wd) <= w ? wd : pushBrokenWord(wd);
      }
    }
    lines.push(cur);
  }
  const totalH = lines.length * lineH;
  let startY;
  if (vAlign === "top") startY = y + lineH * 0.5;
  else if (vAlign === "bottom") startY = y + h - totalH + lineH * 0.5;
  else startY = y + (h - totalH) * 0.5 + lineH * 0.5;

  const isAcct = underlineStyle === "single_accounting" || underlineStyle === "double_accounting";
  const lineUl = isAcct ? "none" : underlineStyle;

  for (let i = 0; i < lines.length; i++) {
    const ly = startY + i * lineH;
    if (ly + lineH < y) continue;
    if (ly - lineH > y + h) break;
    const line = lines[i];
    const lw = measureTextCached(ctx, line);
    let lx = x;
    if (hAlign === "center") lx = x + (w - lw) * 0.5;
    else if (hAlign === "right") lx = x + w - lw;
    ctx.fillText(line, lx, ly);
    drawTextDecorations(ctx, lineUl, strike, lx, lx + lw, ly, fontPx, color, x, x + w, y + h - 2.5);
  }
  if (isAcct) {
    drawTextDecorations(ctx, underlineStyle, false, x, x + w, startY, fontPx, color, x, x + w, y + h - 2.5);
  }
}

function drawRotatedText(ctx, text, deg, tx, y, tw, h, hAlign, vAlign, fontPx, underlineStyle, strike, color) {
  const clamped = Math.max(-90, Math.min(90, deg));
  const rad = (-clamped * Math.PI) / 180;
  const absCos = Math.abs(Math.cos(rad));
  const absSin = Math.abs(Math.sin(rad));
  const maxLen = Math.min(
    absCos > 1e-4 ? (tw / absCos) : Infinity,
    absSin > 1e-4 ? ((Math.max(4, h - 4)) / absSin) : Infinity,
  );
  const line = truncateText(ctx, text, Math.max(8, maxLen));
  if (!line) return;
  const lw = measureTextCached(ctx, line);

  const cx = tx + tw * 0.5;
  const cy = y + h * 0.5;
  let px = cx;
  let py = cy;
  let drawX = -lw * 0.5;

  if (Math.abs(clamped) >= 75) {
    // Near-vertical: keep centered inside column width, honor vertical alignment inside cell height.
    if (hAlign === "left") px = tx + Math.min(tw * 0.5, fontPx * 0.65);
    else if (hAlign === "right") px = tx + Math.max(tw * 0.5, tw - fontPx * 0.65);
    const dirY = clamped > 0 ? -1 : 1; // +90 draws bottom->top, -90 draws top->bottom
    if (vAlign === "top") py = dirY < 0 ? (y + Math.min(h - 3, lw + 3)) : (y + 3);
    else if (vAlign === "bottom") py = dirY < 0 ? (y + h - 3) : (y + Math.max(3, h - lw - 3));
    if (vAlign === "top" || vAlign === "bottom") drawX = 0;
  } else {
    if (hAlign === "left") {
      px = tx + 2;
      py = clamped > 0 ? (y + h - 4 - fontPx * 0.35) : (y + 4 + fontPx * 0.35);
      if (vAlign === "middle") py = cy + (clamped > 0 ? Math.min(h * 0.28, (lw * absSin) * 0.35) : -Math.min(h * 0.28, (lw * absSin) * 0.35));
      drawX = 0;
    } else if (hAlign === "right") {
      px = tx + tw - 2;
      py = clamped > 0 ? (y + 4 + fontPx * 0.35) : (y + h - 4 - fontPx * 0.35);
      if (vAlign === "middle") py = cy - (clamped > 0 ? Math.min(h * 0.28, (lw * absSin) * 0.35) : -Math.min(h * 0.28, (lw * absSin) * 0.35));
      drawX = -lw;
    }
  }

  ctx.save();
  ctx.translate(px, py);
  ctx.rotate(rad);
  ctx.textBaseline = "middle";
  ctx.fillText(line, drawX, 0);
  drawTextDecorations(ctx, underlineStyle, strike, drawX, drawX + lw, 0, fontPx, color, drawX, drawX + lw, fontPx * 0.56);
  ctx.restore();
}

function drawFilterButton(ctx, rect, active, tokens) {
  const { x, y, w, h } = rect;
  ctx.save();
  ctx.fillStyle = active ? tokens.accentSoft : tokens.chromeElev;
  ctx.strokeStyle = active ? tokens.accent : tokens.inputBorder;
  ctx.lineWidth = 1;
  ctx.beginPath();
  if (ctx.roundRect) ctx.roundRect(x + 0.5, y + 0.5, w - 1, h - 1, 3);
  else ctx.rect(x + 0.5, y + 0.5, w - 1, h - 1);
  ctx.fill();
  ctx.stroke();

  const cx = x + w * 0.5;
  const cy = y + h * 0.5;
  if (active) {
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

export function drawDvButton(ctx, rect, tokens) {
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

export function drawQuadrant(ctx, s, g, tokens, qClip, rStart, rEnd, cStart, cEnd, offX, offY, ctxInfo) {
  const { clipX, clipY, clipW, clipH } = qClip;
  if (clipW <= 0 || clipH <= 0 || rStart > rEnd || cStart > cEnd) return;

  ctx.save();
  ctx.beginPath();
  ctx.rect(clipX, clipY, clipW, clipH);
  ctx.clip();

  const { borderSpecCache, hlRanges, fillPreview, borderPreview, showGridlines, scale, multiSel, activeFilterCols, dpr } = ctxInfo;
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
        const mr0 = Math.max(0, Math.min(g.numRows - 1, reg.r0));
        const mc0 = Math.max(0, Math.min(g.numCols - 1, reg.c0));
        const mr1 = Math.max(mr0, Math.min(g.numRows - 1, reg.r1));
        const mc1 = Math.max(mc0, Math.min(g.numCols - 1, reg.c1));
        const mx = g.colLeft[mc0] + offX;
        const my = g.rowMetrics.topOf(mr0) + offY;
        const mw = Math.max(0, g.colLeft[mc1 + 1] - g.colLeft[mc0]);
        const mh = Math.max(0, g.rowMetrics.topOf(mr1 + 1) - g.rowMetrics.topOf(mr0));
        collectCells.push({ r: mr0, c: mc0, r1: mr1, c1: mc1, x: mx, y: my, w: mw, h: mh, cell: reg.origin, isMerge: true });
      } else {
        collectCells.push({ r, c, r1: r, c1: c, x: cx, y: ry, w: cw, h: rh, cell: g.map.get(`${r}:${c}`) || null, isMerge: false });
      }
    }
  }

  // 1. Backgrounds, fill patterns & data bars
  for (let i = 0; i < collectCells.length; i++) {
    const it = collectCells[i];
    const { r, c, x, y, w, h, cell } = it;
    const ownSpec = getBorderSpec(g, borderSpecCache, r, c);
    let bg = "";
    if (cell) {
      bg = safeCssColor(cell.condBg) || safeCssColor(cell.bgColor);
    }
    if (ownSpec && ownSpec.bg && !bg) {
      bg = ownSpec.bg === "#F8FAFC" && tokens.isDark ? tokens.accountingBg : (safeCssColor(ownSpec.bg) || bg);
    }
    bg = adaptBgForDark(bg, tokens.isDark);
    it.effBg = bg;
    if (bg) {
      ctx.fillStyle = bg;
      ctx.fillRect(x, y, w, h);
    }
    if (cell && cell.patternType && cell.patternType !== "none") {
      if (cell.patternType === "solid") {
        ctx.fillStyle = safeCssColor(cell.patternColor) || bg || "#64748B";
        ctx.fillRect(x, y, w, h);
      } else {
        const pat = getFillPattern(ctx, cell.patternType, cell.patternColor, bg, dpr || 1);
        if (pat) {
          ctx.fillStyle = pat;
          ctx.fillRect(x, y, w, h);
        }
      }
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
          if (c === cEnd) { ctx.moveTo(segStart, ly); ctx.lineTo(lx0 + cw, ly); }
        } else if (segStart >= 0) {
          ctx.moveTo(segStart, ly); ctx.lineTo(lx0, ly);
          segStart = -1;
        }
      }
    }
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
          if (r === rEnd) { ctx.moveTo(lx, segStart); ctx.lineTo(lx, ly0 + rh); }
        } else if (segStart >= 0) {
          ctx.moveTo(lx, segStart); ctx.lineTo(lx, ly0);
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
      if (sp && sp.t && (r === 0 || r === rStart || (g.freezeRows > 0 && r === g.freezeRows) || g.hiddenRows.has(r - 1))) {
        drawBorderEdge(ctx, sp.t, cx, ry, cx + cw, ry, false, tokens);
      }
      if (sp && sp.l && (c === 0 || c === cStart || (g.freezeCols > 0 && c === g.freezeCols) || g.hiddenCols.has(c - 1))) {
        drawBorderEdge(ctx, sp.l, cx, ry, cx, ry + rh, true, tokens);
      }
      if (sp && (sp.dd || sp.du)) {
        const mr0 = reg ? Math.max(0, Math.min(g.numRows - 1, reg.r0)) : r;
        const mc0 = reg ? Math.max(0, Math.min(g.numCols - 1, reg.c0)) : c;
        const mr1 = reg ? Math.max(mr0, Math.min(g.numRows - 1, reg.r1)) : r;
        const mc1 = reg ? Math.max(mc0, Math.min(g.numCols - 1, reg.c1)) : c;
        const dx = reg ? g.colLeft[mc0] + offX : cx;
        const dy = reg ? g.rowMetrics.topOf(mr0) + offY : ry;
        const dw = reg ? Math.max(0, g.colLeft[mc1 + 1] - g.colLeft[mc0]) : cw;
        const dh = reg ? Math.max(0, g.rowMetrics.topOf(mr1 + 1) - g.rowMetrics.topOf(mr0)) : rh;
        if (!reg || (r === mr0 && c === mc0)) {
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

  // 5. Cell content (text, overflow, ###, rotation, underlineStyle, icon tiers, checkboxes, sparklines, comment tri, AutoFilter button)
  const padXBase = Math.max(3, Math.round(5 * scale));
  const cellIsOccupied = (row, col) => {
    if (g.mergeMap.has(`${row}:${col}`)) return true;
    const neighbor = g.map.get(`${row}:${col}`);
    if (!neighbor) return false;
    if (neighbor.checkbox != null || (neighbor.sparkline && neighbor.sparkline.length > 1)) return true;
    const d = neighbor.display != null ? String(neighbor.display) : "";
    const rw = neighbor.raw != null ? String(neighbor.raw) : "";
    return d !== "" || rw !== "";
  };
  const computeOverflowWidth = (row, col, baseW, neededW) => {
    if (neededW <= baseW) return 0;
    let extra = 0;
    for (let nc = col + 1; nc < g.numCols && extra + baseW < neededW + padXBase * 2; nc++) {
      const ncw = g.colWArr[nc];
      if (ncw <= 0) continue;
      if (cellIsOccupied(row, nc)) break;
      extra += ncw;
    }
    return extra;
  };
  const buildHashOverflow = (ctx, maxW) => {
    const hashW = measureTextCached(ctx, "#");
    if (!(hashW > 0) || maxW < hashW * 0.5) return "#";
    const count = Math.max(1, Math.min(32, Math.floor(maxW / hashW)));
    return "#".repeat(count);
  };
  // Also include off-screen left text cells that overflow into the visible quadrant.
  const overflowLeftItems = [];
  for (let r = rStart; r <= rEnd; r++) {
    const rh = g.rowMetrics.heightOf(r);
    if (rh <= 0) continue;
    const ry = g.rowMetrics.topOf(r) + offY;
    for (let lc = cStart - 1; lc >= Math.max(0, cStart - 24); lc--) {
      if (g.colWArr[lc] <= 0) continue;
      if (g.mergeMap.has(`${r}:${lc}`)) break;
      const lcell = g.map.get(`${r}:${lc}`);
      if (lcell) {
        const lhAlign = lcell.hAlign && lcell.hAlign !== "auto"
          ? lcell.hAlign
          : (lcell.kind === "number" || lcell.kind === "array" ? "right" : lcell.kind === "bool" ? "center" : "left");
        if (lhAlign === "left" && !lcell.wrap && !lcell.isError && !Number(lcell.textRotation || 0) && lcell.checkbox == null && !(lcell.sparkline && lcell.sparkline.length > 1) && !lcell.inFilterRow && lcell.display) {
          overflowLeftItems.push({ r, c: lc, r1: r, c1: lc, x: g.colLeft[lc] + offX, y: ry, w: g.colWArr[lc], h: rh, cell: lcell, isMerge: false, isOverflowOnly: true });
        }
        break;
      }
    }
  }
  const paintItems = overflowLeftItems.length ? overflowLeftItems.concat(collectCells) : collectCells;
  for (let i = 0; i < paintItems.length; i++) {
    const it = paintItems[i];
    const { r, c, x, y, w, h, cell, isOverflowOnly } = it;
    if (!cell || w < 2 || h < 2) continue;

    if (cell.checkbox != null && !isOverflowOnly) {
      ctx.save();
      ctx.beginPath();
      ctx.rect(x, y, w, h);
      ctx.clip();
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
      ctx.restore();
    } else if (cell.sparkline && cell.sparkline.length > 1 && !isOverflowOnly) {
      ctx.save();
      ctx.beginPath();
      ctx.rect(x, y, w, h);
      ctx.clip();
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
      ctx.restore();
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
      else fg = adaptFgForDark(fg, it.effBg || tokens.gridBg, tokens.isDark);
      ctx.fillStyle = fg;
      ctx.textBaseline = "middle";

      let iconOffset = 0;
      const textRot = Number(cell.textRotation || 0);
      const isRotated = textRot !== 0 && Number.isFinite(textRot);
      const canOverflowRight =
        !isRotated && !cell.wrap && !cell.isError && !it.isMerge && !hasFilter &&
        hAlign === "left" && cell.kind !== "number" && cell.kind !== "array" &&
        disp !== "";
      const measuredW = disp ? measureTextCached(ctx, disp) : 0;
      const overflowExtraW = canOverflowRight
        ? computeOverflowWidth(r, c, w, measuredW + iconOffset + (cell.iconTier != null ? 12 : 0))
        : 0;
      if (isOverflowOnly && overflowExtraW <= 0) continue;

      ctx.save();
      ctx.beginPath();
      ctx.rect(x, y, w + overflowExtraW, h);
      ctx.clip();

      if (cell.iconTier != null && !isOverflowOnly) {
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

      if (disp && (innerW > 2 || overflowExtraW > 0)) {
        const tx = innerX + (hAlign === "left" ? iconOffset : 0);
        const tw = Math.max(0, innerW - iconOffset + overflowExtraW);
        const underlineStyle = resolveUnderlineStyle(cell);
        const strike = !!cell.strikethrough;
        if (isRotated) {
          drawRotatedText(ctx, disp, textRot, tx, y, tw, h, hAlign, vAlign, fontPx, underlineStyle, strike, fg);
        } else if (cell.wrap && h > fontPx * 1.8 && (disp.includes(" ") || disp.includes("\n") || measuredW > tw)) {
          drawWrappedText(ctx, disp, tx, y + 1, tw, h - 2, hAlign, vAlign, fontPx, fontPx * 1.25, underlineStyle, strike, fg);
        } else {
          const isNumericOrDate = cell.kind === "number" && !cell.isError;
          const overflowsCell = measuredW > tw;
          const line = isNumericOrDate && overflowsCell
            ? buildHashOverflow(ctx, tw)
            : (overflowExtraW > 0 && measuredW <= tw ? disp : truncateText(ctx, disp, tw));
          if (line) {
            const lw = measureTextCached(ctx, line);
            let lx = tx;
            if (hAlign === "center") lx = tx + (tw - lw) * 0.5;
            else if (hAlign === "right") lx = tx + tw - lw;
            let ly = y + h * 0.5;
            if (vAlign === "top") ly = y + fontPx * 0.65;
            else if (vAlign === "bottom") ly = y + h - fontPx * 0.55;
            ctx.fillText(line, lx, ly);
            drawTextDecorations(ctx, underlineStyle, strike, lx, lx + lw, ly, fontPx, fg, tx, tx + tw, y + h - 2.5);
          }
        }
      }
      ctx.restore();
    }

    if (isOverflowOnly) continue;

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

export function drawHeaders(ctx, s, g, tokens, viewW, viewH, scrollLeft, scrollTop, brStart, brEnd, bcStart, bcEnd, activeFilterCols) {
  if (!g.showHeadings) return;
  const anyFilterActive = activeFilterCols.size > 0;
  const fltRangeB = anyFilterActive && s.filterRange ? parseRangeJs(s.filterRange) : null;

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
      ctx.beginPath(); ctx.moveTo(rx, 0); ctx.lineTo(rx, g.theadH); ctx.stroke();
      if (isAct) {
        ctx.fillStyle = tokens.accent;
        ctx.fillRect(x, g.theadH - 2, w, 2);
      } else {
        ctx.beginPath(); ctx.moveTo(x, g.theadH - 0.5); ctx.lineTo(x + w, g.theadH - 0.5); ctx.stroke();
      }
    }
    ctx.restore();
  };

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
      ctx.beginPath(); ctx.moveTo(0, by); ctx.lineTo(g.headW, by); ctx.stroke();
      if (isAct) {
        ctx.fillStyle = tokens.accent;
        ctx.fillRect(g.headW - 2, y, 2, h);
      } else {
        ctx.beginPath(); ctx.moveTo(g.headW - 0.5, y); ctx.lineTo(g.headW - 0.5, y + h); ctx.stroke();
      }
    }
    ctx.restore();
  };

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

  ctx.strokeStyle = tokens.gridLine;
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(0, g.theadH - 0.5); ctx.lineTo(viewW, g.theadH - 0.5);
  ctx.moveTo(g.headW - 0.5, 0); ctx.lineTo(g.headW - 0.5, viewH);
  ctx.stroke();

  ctx.fillStyle = tokens.headerBg;
  ctx.fillRect(0, 0, g.headW, g.theadH);
  ctx.strokeStyle = tokens.gridLine;
  ctx.beginPath();
  ctx.moveTo(g.headW - 0.5, 0); ctx.lineTo(g.headW - 0.5, g.theadH);
  ctx.moveTo(0, g.theadH - 0.5); ctx.lineTo(g.headW, g.theadH - 0.5);
  ctx.stroke();
}
