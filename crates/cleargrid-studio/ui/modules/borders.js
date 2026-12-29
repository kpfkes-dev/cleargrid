// ClearGrid Studio — Border weights, metrics, CSS serialization, parsing, diagonal SVG
import { LINE_STYLES } from "./constants.js";
import { esc, safeCssColor } from "./state.js";

export function accountingBorderRole(r, cell, rowSubtotal) {
  if (!cell || !cell.border || cell.border === "none") return "";
  if (cell.border === "top_bottom") return rowSubtotal ? "subtotal" : "total";
  if (cell.border === "bottom" && r === 0) return "header";
  return "";
}

export function borderEdgeWeight(edge) {
  if (!edge || !edge.style || edge.style === "none") return 0;
  switch (edge.style) {
    case "hair": return 0.7;
    case "dotted": return 1.0;
    case "dashed": return 1.1;
    case "dashDot": return 1.2;
    case "dashDotDot": return 1.2;
    case "thin": return 1.3;
    case "mediumDashed": return 2.0;
    case "mediumDashDot": return 2.1;
    case "mediumDashDotDot": return 2.1;
    case "slantDashDot": return 2.2;
    case "medium": return 2.6;
    case "double": return 3.0;
    case "thick": return 3.6;
    default: return 1.3;
  }
}

export function borderEdgeMetrics(edge) {
  if (!edge || !edge.style || edge.style === "none") return null;
  const color = safeCssColor(edge.color) || "var(--accounting-border,#475569)";
  const strong = safeCssColor(edge.color) || "var(--accounting-border-strong,#334155)";
  switch (edge.style) {
    case "hair": return { w: 1, line: "dotted", color: edge.color ? color : "#94A3B8", off: 0 };
    case "dotted": return { w: 1, line: "dotted", color, off: 0 };
    case "dashed": return { w: 1, line: "dashed", color, off: 0 };
    case "dashDot": return { w: 1, line: "dashed", color, off: 0 };
    case "dashDotDot": return { w: 1, line: "dotted", color, off: 0 };
    case "mediumDashed": return { w: 2, line: "dashed", color: strong, off: 0 };
    case "mediumDashDot": return { w: 2, line: "dashed", color: strong, off: 0 };
    case "mediumDashDotDot": return { w: 2, line: "dotted", color: strong, off: 0 };
    case "slantDashDot": return { w: 2, line: "dashed", color: strong, off: 0 };
    case "medium": return { w: 2, line: "solid", color: strong, off: 0 };
    case "thick": return { w: 3, line: "solid", color: strong, off: 1 };
    case "double": return { w: 4, line: "double", color: strong, off: 1 };
    default: return { w: 1, line: "solid", color, off: 0 };
  }
}

export function borderEdgeToCss(edge) {
  const m = borderEdgeMetrics(edge);
  if (!m) return "";
  return `${m.w}px ${m.line} ${m.color}`;
}

export function pickStrongerEdge(a, b) {
  if (!a) return b || null;
  if (!b) return a;
  return borderEdgeWeight(b) > borderEdgeWeight(a) ? b : a;
}

export function parseBorderFull(key) {
  const empty = { t: null, r: null, b: null, l: null, dd: null, du: null };
  if (!key || key === "none") return empty;
  const mk = (style, color = "") => ({ style, color });
  if (key === "all") return { t: mk("thin"), r: mk("thin"), b: mk("thin"), l: mk("thin"), dd: null, du: null };
  if (key === "thick_box") return { t: mk("medium"), r: mk("medium"), b: mk("medium"), l: mk("medium"), dd: null, du: null };
  if (key === "outside") return { t: mk("thin"), r: mk("thin"), b: mk("thin"), l: mk("thin"), dd: null, du: null };
  if (key === "top") return { ...empty, t: mk("thin") };
  if (key === "bottom") return { ...empty, b: mk("thin") };
  if (key === "left") return { ...empty, l: mk("thin") };
  if (key === "right") return { ...empty, r: mk("thin") };
  if (key === "top_bottom") return { ...empty, t: mk("thin"), b: mk("double") };
  if (key.startsWith("x:")) {
    const out = { ...empty };
    const parts = key.slice(2).split(";");
    for (const part of parts) {
      const eq = part.indexOf("=");
      if (eq < 0) continue;
      const k = part.slice(0, eq).trim();
      const v = part.slice(eq + 1).trim();
      const at = v.indexOf("@");
      const st = at >= 0 ? v.slice(0, at).trim() : v;
      const col = at >= 0 ? safeCssColor(v.slice(at + 1).trim()) : "";
      if (!st || st === "none") continue;
      if (k === "t" || k === "r" || k === "b" || k === "l" || k === "dd" || k === "du") {
        out[k] = mk(st, col);
      }
    }
    return out;
  }
  if (key.startsWith("e:")) {
    const out = { ...empty };
    const spec = key.slice(2);
    for (let i = 0; i < spec.length; i++) {
      const ch = spec[i];
      if (ch === "t") out.t = mk("thin");
      else if (ch === "T") out.t = mk("medium");
      else if (ch === "r") out.r = mk("thin");
      else if (ch === "R") out.r = mk("medium");
      else if (ch === "b") {
        if (spec[i + 1] === "d") { out.b = mk("double"); i++; }
        else out.b = mk("thin");
      } else if (ch === "B") out.b = mk("medium");
      else if (ch === "l") out.l = mk("thin");
      else if (ch === "L") out.l = mk("medium");
    }
    return out;
  }
  return empty;
}

export function borderSpecForCell(r, cell, rowSubtotal) {
  const role = accountingBorderRole(r, cell, rowSubtotal);
  if (role === "header") {
    return { role, t: null, r: null, b: { style: "thin", color: "#CBD5E1" }, l: null, dd: null, du: null, bg: "#F8FAFC" };
  }
  if (role === "subtotal") {
    return { role, t: { style: "thin", color: "#CBD5E1" }, r: null, b: null, l: null, dd: null, du: null, bg: "#F8FAFC" };
  }
  if (role === "total") {
    return { role, t: { style: "thin", color: "#94A3B8" }, r: null, b: { style: "double", color: "#64748B" }, l: null, dd: null, du: null, bg: "#F8FAFC" };
  }
  const full = parseBorderFull(cell && cell.border);
  if (!full.t && !full.r && !full.b && !full.l && !full.dd && !full.du) return null;
  return { role: "", ...full };
}

export function diagBorderSvgHtml(spec) {
  if (!spec || (!spec.dd && !spec.du)) return "";
  const drawLine = (edge, x1, y1, x2, y2) => {
    if (!edge) return "";
    const col = safeCssColor(edge.color) || "var(--accounting-border,#475569)";
    const ls = LINE_STYLES.find((x) => x.id === edge.style);
    const sw = ls ? ls.width : 1.2;
    const dash = ls && ls.dash ? ` stroke-dasharray="${ls.dash}"` : "";
    return `<line x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}" stroke="${esc(col)}" stroke-width="${sw}"${dash}/>`;
  };
  return `<svg class="diag-border-svg" viewBox="0 0 100 100" preserveAspectRatio="none">${drawLine(spec.dd, 0, 0, 100, 100)}${drawLine(spec.du, 0, 100, 100, 0)}</svg>`;
}
