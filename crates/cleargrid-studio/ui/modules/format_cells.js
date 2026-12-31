// ClearGrid Studio — Format Cells draft state, SVG previews, number format engine, modal bindings
import { FMT_PRESETS, LINE_STYLES } from "./constants.js";
import { state, ui, esc, t, activeCell, isCellInMerge, safeCssColor } from "./state.js";
import { parseBorderFull } from "./borders.js";
import { runCmd } from "./bridge.js";

const render = () => ui.render();

export function initFmtDraft() {
  const s = state.snap;
  const ac = activeCell() || {};
  const full = parseBorderFull(ac.border || "none");
  const fontStyle = ac.bold && ac.italic ? "bold_italic" : ac.bold ? "bold" : ac.italic ? "italic" : "regular";
  const numFmt = ac.numFmt || "general";
  const numCatMap = {
    general: "General", number0: "Number", number2: "Number", comma: "Number", integer: "Number",
    currency: "Currency", accounting: "Accounting", date: "Date", short_date: "Date", long_date: "Date",
    time: "Time", percent: "Percentage", percent1: "Percentage", percent2: "Percentage",
    fraction: "Fraction", scientific: "Scientific", text: "Text", custom: "Custom",
  };
  const cat = numCatMap[numFmt] || "General";
  state.fmtCat = cat;
  state.fmtCustom = ac.customFmt || (FMT_PRESETS[cat] && FMT_PRESETS[cat][0]) || "general";
  state.fmtDraft = {
    numCat: cat,
    numFmt: numFmt,
    customFmt: state.fmtCustom,
    hAlign: ac.hAlign || "auto",
    vAlign: ac.vAlign || "middle",
    indent: Number(ac.indent || 0),
    wrap: !!ac.wrap,
    shrinkToFit: !!ac.shrinkToFit,
    mergeCells: isCellInMerge(s, s.activeRow, s.activeCol),
    readingOrder: ac.readingOrder || "context",
    textRotation: Number(ac.textRotation || 0),
    fontFamily: ac.fontFamily || "Inter",
    fontStyle,
    fontSize: Number(ac.fontSize || 11),
    underlineStyle: ac.underlineStyle || (ac.underline ? "single" : "none"),
    fgColor: ac.fgColor || "",
    strikethrough: !!ac.strikethrough,
    superscript: !!ac.superscript,
    subscript: !!ac.subscript,
    bgColor: ac.bgColor || "",
    patternType: ac.patternType || "none",
    patternColor: ac.patternColor || "#94A3B8",
    locked: ac.locked !== false,
    hiddenFormula: !!ac.hiddenFormula,
    borderDirty: false,
    borderEdges: {
      t: full.t ? { ...full.t } : null,
      mh: null,
      b: full.b ? { ...full.b } : null,
      l: full.l ? { ...full.l } : null,
      mv: null,
      r: full.r ? { ...full.r } : null,
      dd: full.dd ? { ...full.dd } : null,
      du: full.du ? { ...full.du } : null,
    },
  };
}

export function openFormatCellsModal(tabName) {
  state.ctxMenu = null;
  state.ctxPasteSub = false;
  state.filterPop = null;
  state.dvPop = null;
  state.colorPop = null;
  state.borderPop = null;
  state.borderSubmenu = null;
  state.numFmtPop = null;
  state.freezePop = null;
  state.mergePop = null;
  state.pastePop = null;
  initFmtDraft();
  state.fmtTab = tabName || "Number";
  state.modal = "format";
  render();
}

export function buildPatternDefSvg(id, type, fg, bg) {
  const c = safeCssColor(fg) || "#64748B";
  const b = safeCssColor(bg) || "transparent";
  if (!type || type === "none") return "";
  if (type === "solid") return `<rect width="100%" height="100%" fill="${esc(c)}"/>`;
  let patBody = "";
  if (type === "gray75") patBody = `<rect width="4" height="4" fill="${esc(c)}"/><rect x="0" y="0" width="1.5" height="1.5" fill="${esc(b === "transparent" ? "#fff" : b)}"/>`;
  else if (type === "gray50") patBody = `<rect width="2" height="2" fill="${esc(c)}"/><rect x="2" y="2" width="2" height="2" fill="${esc(c)}"/>`;
  else if (type === "gray25") patBody = `<rect width="1.5" height="1.5" fill="${esc(c)}"/>`;
  else if (type === "stripe_h") patBody = `<line x1="0" y1="2" x2="6" y2="2" stroke="${esc(c)}" stroke-width="1.5"/>`;
  else if (type === "stripe_v") patBody = `<line x1="2" y1="0" x2="2" y2="6" stroke="${esc(c)}" stroke-width="1.5"/>`;
  else if (type === "stripe_dd") patBody = `<path d="M0 0L6 6M-3 3L3 9M3 -3L9 3" stroke="${esc(c)}" stroke-width="1.3"/>`;
  else if (type === "stripe_du") patBody = `<path d="M0 6L6 0M-3 3L3 -3M3 9L9 3" stroke="${esc(c)}" stroke-width="1.3"/>`;
  else if (type === "grid") patBody = `<path d="M0 0H6M0 0V6" stroke="${esc(c)}" stroke-width="1"/>`;
  else if (type === "trellis") patBody = `<path d="M0 0L6 6M0 6L6 0" stroke="${esc(c)}" stroke-width="1"/>`;
  const sz = type.startsWith("gray") ? 4 : 6;
  return `<defs><pattern id="${id}" width="${sz}" height="${sz}" patternUnits="userSpaceOnUse">${patBody}</pattern></defs><rect width="100%" height="100%" fill="url(#${id})"/>`;
}

export function buildOrientationDialSvg(deg) {
  const rad = (-deg * Math.PI) / 180;
  const cx = 30, cy = 78, r = 44;
  const tx = cx + r * Math.cos(rad);
  const ty = cy + r * Math.sin(rad);
  let ticks = "";
  for (let a = -90; a <= 90; a += 15) {
    const ar = (-a * Math.PI) / 180;
    const isMajor = a % 45 === 0;
    const rIn = isMajor ? r - 7 : r - 4;
    const rOut = r + 2;
    const x1 = cx + rIn * Math.cos(ar), y1 = cy + rIn * Math.sin(ar);
    const x2 = cx + rOut * Math.cos(ar), y2 = cy + rOut * Math.sin(ar);
    const active = Math.abs(a - deg) < 3;
    if (isMajor) {
      const dx = cx + (r + 10) * Math.cos(ar), dy = cy + (r + 10) * Math.sin(ar);
      ticks += `<rect x="${(dx - 3).toFixed(1)}" y="${(dy - 3).toFixed(1)}" width="6" height="6" transform="rotate(45 ${dx.toFixed(1)} ${dy.toFixed(1)})" fill="${active ? "var(--coral)" : "var(--text-muted)"}" data-dial-deg="${a}"/>`;
    } else {
      ticks += `<line x1="${x1.toFixed(1)}" y1="${y1.toFixed(1)}" x2="${x2.toFixed(1)}" y2="${y2.toFixed(1)}" stroke="${active ? "var(--accent)" : "var(--text-muted)"}" stroke-width="${active ? 2 : 1.2}"/>`;
    }
  }
  const rTextEnd = 31;
  const lx = cx + rTextEnd * Math.cos(rad);
  const ly = cy + rTextEnd * Math.sin(rad);
  return `<svg class="fmt-dial-svg" id="fmt-dial-svg" viewBox="0 0 124 156">
    <path d="M ${cx} ${cy - r} A ${r} ${r} 0 0 1 ${cx} ${cy + r}" fill="none" stroke="var(--ribbon-border)" stroke-width="1.5"/>
    <line x1="${cx}" y1="${cy - r}" x2="${cx}" y2="${cy + r}" stroke="var(--grid-line)" stroke-width="1"/>
    ${ticks}
    <line x1="${lx.toFixed(1)}" y1="${ly.toFixed(1)}" x2="${tx.toFixed(1)}" y2="${ty.toFixed(1)}" stroke="var(--accent)" stroke-width="2.2" stroke-linecap="round"/>
    <circle cx="${cx}" cy="${cy}" r="3" fill="var(--accent)"/>
    <circle cx="${tx.toFixed(1)}" cy="${ty.toFixed(1)}" r="4.5" fill="var(--accent)" stroke="#fff" stroke-width="1.2"/>
    <text x="${cx + 7}" y="${cy + 3}" font-size="9.5" font-weight="700" fill="var(--text)" transform="rotate(${-deg} ${cx} ${cy})">Text</text>
    <text x="${cx}" y="${cy - r - 19}" text-anchor="middle" font-size="9.5" fill="var(--text-muted)">90°</text>
    <text x="${cx + r + 24}" y="${cy + 3}" text-anchor="middle" font-size="9.5" fill="var(--text-muted)">0°</text>
    <text x="${cx}" y="${cy + r + 26}" text-anchor="middle" font-size="9.5" fill="var(--text-muted)">-90°</text>
  </svg>`;
}

export function buildBorderPreviewSvg(edges) {
  const draw = (edge, x1, y1, x2, y2, isDiag) => {
    if (!edge || !edge.style || edge.style === "none") {
      return isDiag ? "" : `<line x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}" stroke="var(--grid-line)" stroke-width="1" stroke-dasharray="2,2"/>`;
    }
    const col = safeCssColor(edge.color) || "var(--text)";
    const ls = LINE_STYLES.find((x) => x.id === edge.style);
    if (ls && ls.dbl) {
      const horiz = Math.abs(y1 - y2) < 1;
      if (horiz) {
        return `<line x1="${x1}" y1="${y1 - 2}" x2="${x2}" y2="${y2 - 2}" stroke="${esc(col)}" stroke-width="1.1"/><line x1="${x1}" y1="${y1 + 2}" x2="${x2}" y2="${y2 + 2}" stroke="${esc(col)}" stroke-width="1.1"/>`;
      }
      return `<line x1="${x1 - 2}" y1="${y1}" x2="${x2 - 2}" y2="${y2}" stroke="${esc(col)}" stroke-width="1.1"/><line x1="${x1 + 2}" y1="${y1}" x2="${x2 + 2}" y2="${y2}" stroke="${esc(col)}" stroke-width="1.1"/>`;
    }
    const sw = ls ? ls.width : 1.5;
    const dash = ls && ls.dash ? ` stroke-dasharray="${ls.dash}"` : "";
    return `<line x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}" stroke="${esc(col)}" stroke-width="${sw}"${dash}/>`;
  };
  return `<svg class="fmt-border-svg" viewBox="0 0 136 112">
    <rect x="6" y="6" width="124" height="100" fill="var(--grid-bg)" rx="1"/>
    <text x="37" y="34" text-anchor="middle" font-size="10" fill="var(--text-muted)">Text</text>
    <text x="99" y="34" text-anchor="middle" font-size="10" fill="var(--text-muted)">Text</text>
    <text x="37" y="84" text-anchor="middle" font-size="10" fill="var(--text-muted)">Text</text>
    <text x="99" y="84" text-anchor="middle" font-size="10" fill="var(--text-muted)">Text</text>
    ${draw(edges.t, 6, 6, 130, 6, false)}
    ${draw(edges.mh, 6, 56, 130, 56, false)}
    ${draw(edges.b, 6, 106, 130, 106, false)}
    ${draw(edges.l, 6, 6, 6, 106, false)}
    ${draw(edges.mv, 68, 6, 68, 106, false)}
    ${draw(edges.r, 130, 6, 130, 106, false)}
    ${draw(edges.dd, 6, 6, 130, 106, true)}
    ${draw(edges.du, 6, 106, 130, 6, true)}
  </svg>`;
}

export function numFmtLabel(fmt) {
  const map = {
    general: "fmt_general",
    number2: "fmt_number",
    number0: "fmt_number",
    comma: "fmt_comma",
    currency: "fmt_currency",
    accounting: "fmt_accounting",
    date: "fmt_short_date",
    short_date: "fmt_short_date",
    long_date: "fmt_long_date",
    time: "fmt_time",
    percent: "fmt_percent",
    percent1: "fmt_percent",
    percent2: "fmt_percent",
    fraction: "fmt_fraction",
    scientific: "fmt_scientific",
    text: "fmt_text",
    custom: "fmt_custom",
  };
  return t(map[fmt || "general"] || "fmt_general");
}

export function formatThousandsJs(v, dec) {
  const neg = v < 0;
  const parts = Math.abs(v).toFixed(dec).split(".");
  parts[0] = parts[0].replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  return (neg ? "-" : "") + parts.join(".");
}

export function serialToDateParts(serial, date1904 = false) {
  if (!Number.isFinite(serial)) return null;
  const rawDays = Math.floor(serial);
  if (rawDays < 0 || rawDays > 2958465) return null;
  const days = date1904 ? rawDays + 1462 : rawDays;
  if (days <= 0 || days > 2958465) return null;
  if (days === 60) return { y: 1900, m: 2, d: 29, wd: 3 };
  const adj = days > 60 ? days - 1 : days;
  const z = adj + 719468 - 25568;
  const era = Math.floor((z >= 0 ? z : z - 146096) / 146097);
  const doe = z - era * 146097;
  const yoe = Math.floor((doe - Math.floor(doe / 1460) + Math.floor(doe / 36524) - Math.floor(doe / 146096)) / 365);
  let y = yoe + era * 400;
  const doy = doe - (365 * yoe + Math.floor(yoe / 4) - Math.floor(yoe / 100));
  const mp = Math.floor((5 * doy + 2) / 153);
  const d = doy - Math.floor((153 * mp + 2) / 5) + 1;
  const m = mp < 10 ? mp + 3 : mp - 9;
  if (m <= 2) y += 1;
  const wd = ((adj % 7) + 7) % 7;
  return { y, m, d, wd };
}

export function formatFractionJs(v) {
  if (!Number.isFinite(v)) return "#NUM!";
  const neg = v < 0;
  const abs = Math.abs(v);
  const whole = Math.floor(abs);
  const frac = abs - whole;
  if (frac < 1e-6) return (neg ? "-" : "") + String(whole);
  let bestN = 0, bestD = 1, bestErr = Infinity;
  for (let d = 1; d <= 99; d++) {
    const n = Math.round(frac * d);
    if (n === 0 || n === d) continue;
    const err = Math.abs(frac - n / d);
    if (err < bestErr - 1e-12) {
      bestErr = err; bestN = n; bestD = d;
      if (err < 1e-6) break;
    }
  }
  if (bestN === 0) return (neg ? "-" : "") + String(whole);
  const sign = neg ? "-" : "";
  return whole === 0 ? `${sign}${bestN}/${bestD}` : `${sign}${whole} ${bestN}/${bestD}`;
}

function formatCustomPreview(v, fmt, date1904) {
  const s = String(fmt || "").split(";")[0];
  const unquoted = s.replace(/"[^"]*"/g, "");
  if (/[yYdDhHsS]|m{2,}/.test(unquoted) && !/[#0?]/.test(unquoted)) {
    const minSerial = date1904 ? 0 : 1;
    const maxSerial = date1904 ? 2957004 : 2958466;
    const serial = v >= minSerial && v < maxSerial ? v : (date1904 ? 44196 : 45658);
    const dp = serialToDateParts(serial, date1904);
    if (!dp) return "#NUM!";
    const frac = Math.abs(serial - Math.floor(serial));
    const totalSec = Math.round(frac * 86400);
    const hh = Math.floor(totalSec / 3600) % 24;
    const mm = Math.floor((totalSec % 3600) / 60);
    const ss = totalSec % 60;
    const monsShort = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    const monsLong = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    const daysLong = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const daysShort = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    return s.replace(/"([^"]*)"|yyyy|yy|mmmm|mmm|mm|m|dddd|ddd|dd|d|hh|ss/gi, (tok, lit) => {
      if (lit != null) return lit;
      const low = tok.toLowerCase();
      if (low === "yyyy") return String(dp.y);
      if (low === "yy") return String(dp.y % 100).padStart(2, "0");
      if (low === "mmmm") return monsLong[dp.m - 1];
      if (low === "mmm") return monsShort[dp.m - 1];
      if (low === "mm") return /h/i.test(unquoted) ? String(mm).padStart(2, "0") : String(dp.m).padStart(2, "0");
      if (low === "m") return String(dp.m);
      if (low === "dddd") return daysLong[dp.wd];
      if (low === "ddd") return daysShort[dp.wd];
      if (low === "dd") return String(dp.d).padStart(2, "0");
      if (low === "d") return String(dp.d);
      if (low === "hh") return String(hh).padStart(2, "0");
      if (low === "ss") return String(ss).padStart(2, "0");
      return tok;
    });
  }
  if (!Number.isFinite(v)) return "#NUM!";
  if (Math.abs(v) >= 1e15) return v.toExponential(2).replace("e+", "E+").replace("e-", "E-");
  const isPct = unquoted.includes("%");
  const scaled = isPct ? v * 100 : v;
  const decMatch = unquoted.match(/\.([0#?]+)/);
  const dec = decMatch ? decMatch[1].length : 0;
  const useGroup = /,/.test(unquoted.replace(/,+$/, ""));
  const core = useGroup ? formatThousandsJs(scaled, dec) : scaled.toFixed(dec);
  const prefMatch = s.match(/^(?:"([^"]*)"|([$€£¥₽]))/);
  const prefix = prefMatch ? (prefMatch[1] || prefMatch[2] || "") : "";
  const suffMatch = s.match(/(?:"([^"]*)"|(%))$/);
  const suffix = suffMatch ? (suffMatch[1] || suffMatch[2] || "") : (isPct ? "%" : "");
  return scaled < 0 && prefix ? `-${prefix}${core.slice(1)}${suffix}` : `${prefix}${core}${suffix}`;
}

export function formatLiveSample(numVal, rawText, fmtId, date1904 = false) {
  const hasNum = Number.isFinite(numVal);
  const v = hasNum ? (numVal === 0 ? 0 : numVal) : 1234.56;
  const isDate1904 = Boolean(date1904);
  if (fmtId === "text" || fmtId === "@") return hasNum ? String(numVal) : String(rawText || "1234.56");
  if (fmtId === "general" || fmtId === "General") {
    if (!hasNum) return String(rawText || "General");
    if (Math.abs(v - Math.round(v)) < 1e-10 && Math.abs(v) < 1e12) return String(Math.round(v));
    return Number(v.toPrecision(12)).toString();
  }
  if (fmtId === "number2" || fmtId === "#,##0.00") return Math.abs(v) >= 1e15 ? v.toExponential(2).replace("e+", "E+").replace("e-", "E-") : formatThousandsJs(v, 2);
  if (fmtId === "currency" || fmtId === "$#,##0.00") return v < 0 ? `-$${formatThousandsJs(-v, 2)}` : `$${formatThousandsJs(v, 2)}`;
  if (fmtId === "accounting") {
    if (Math.abs(v) < 1e-12) return "$ -";
    return v < 0 ? `$ (${formatThousandsJs(-v, 2)})` : `$ ${formatThousandsJs(v, 2)}`;
  }
  if (fmtId === "short_date" || fmtId === "date" || fmtId === "m/d/yyyy") {
    const minSerial = isDate1904 ? 0 : 1;
    const maxSerial = isDate1904 ? 2957004 : 2958466;
    const serial = v >= minSerial && v < maxSerial ? v : (isDate1904 ? 44196 : 45658);
    const dp = serialToDateParts(serial, isDate1904);
    if (!dp) return isDate1904 ? "1/1/1904" : "1/1/2025";
    return `${dp.m}/${dp.d}/${dp.y}`;
  }
  if (fmtId === "long_date" || fmtId === "dddd, mmmm d, yyyy") {
    const minSerial = isDate1904 ? 0 : 1;
    const maxSerial = isDate1904 ? 2957004 : 2958466;
    const serial = v >= minSerial && v < maxSerial ? v : (isDate1904 ? 44196 : 45658);
    const dp = serialToDateParts(serial, isDate1904);
    const days = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const mons = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    if (!dp) return isDate1904 ? "Friday, January 1, 1904" : "Wednesday, January 1, 2025";
    return `${days[dp.wd]}, ${mons[dp.m - 1]} ${dp.d}, ${dp.y}`;
  }
  if (fmtId === "time" || fmtId === "hh:mm") {
    const frac = Math.abs(v - Math.floor(v));
    const totalMin = Math.round(frac * 1440);
    const hh = String(Math.floor(totalMin / 60) % 24).padStart(2, "0");
    const mm = String(totalMin % 60).padStart(2, "0");
    return `${hh}:${mm}`;
  }
  if (fmtId === "percent") return `${(v * 100).toFixed(2)}%`;
  if (fmtId === "fraction" || fmtId === "# ?/?") return formatFractionJs(v);
  if (fmtId === "scientific" || fmtId === "0.00E+00") return v.toExponential(2).replace("e+", "E+").replace("e-", "E-");
  return formatCustomPreview(v, fmtId, isDate1904);
}

export function bindFormatCellsEvents(q) {
  // Format Cells modal (Wave 2: persistent 6-tab draft + dial + 8-edge border square)
  document.querySelectorAll("[data-fmt-tab]").forEach((el) => el.onclick = () => { if (!state.fmtDraft) initFmtDraft(); state.fmtTab = el.dataset.fmtTab; render(); });
  document.querySelectorAll("[data-fmt-cat]").forEach((el) => el.onclick = () => {
    if (!state.fmtDraft) initFmtDraft();
    state.fmtDraft.numCat = el.dataset.fmtCat;
    state.fmtDraft.customFmt = (FMT_PRESETS[el.dataset.fmtCat] && FMT_PRESETS[el.dataset.fmtCat][0]) || "general";
    state.fmtCat = state.fmtDraft.numCat;
    state.fmtCustom = state.fmtDraft.customFmt;
    render();
  });
  document.querySelectorAll("[data-fmt-preset]").forEach((el) => el.onclick = () => {
    if (!state.fmtDraft) initFmtDraft();
    state.fmtDraft.customFmt = el.dataset.fmtPreset;
    state.fmtCustom = el.dataset.fmtPreset;
    render();
  });
  if (q("fmt-custom")) q("fmt-custom").oninput = (e) => { if (state.fmtDraft) state.fmtDraft.customFmt = e.target.value; state.fmtCustom = e.target.value; };
  if (q("fmt-halign")) q("fmt-halign").onchange = (e) => { if (state.fmtDraft) state.fmtDraft.hAlign = e.target.value; };
  if (q("fmt-valign")) q("fmt-valign").onchange = (e) => { if (state.fmtDraft) state.fmtDraft.vAlign = e.target.value; };
  if (q("fmt-indent")) q("fmt-indent").oninput = (e) => { if (state.fmtDraft) state.fmtDraft.indent = Math.max(0, Math.min(15, Number(e.target.value) || 0)); };
  if (q("fmt-wrap")) q("fmt-wrap").onchange = (e) => { if (state.fmtDraft) state.fmtDraft.wrap = e.target.checked; };
  if (q("fmt-shrink")) q("fmt-shrink").onchange = (e) => { if (state.fmtDraft) state.fmtDraft.shrinkToFit = e.target.checked; };
  if (q("fmt-merge")) q("fmt-merge").onchange = (e) => { if (state.fmtDraft) state.fmtDraft.mergeCells = e.target.checked; };
  if (q("fmt-dir")) q("fmt-dir").onchange = (e) => { if (state.fmtDraft) state.fmtDraft.readingOrder = e.target.value; };
  if (q("fmt-rot-deg")) q("fmt-rot-deg").oninput = (e) => {
    if (!state.fmtDraft) return;
    state.fmtDraft.textRotation = Math.max(-90, Math.min(90, Math.round(Number(e.target.value) || 0)));
    const dial = q("fmt-dial-svg");
    if (dial) dial.outerHTML = buildOrientationDialSvg(state.fmtDraft.textRotation);
    bindDial();
  };
  const bindDial = () => {
    const dial = q("fmt-dial-svg");
    if (!dial) return;
    const updateFromPtr = (ev) => {
      const rect = dial.getBoundingClientRect();
      const cx = rect.left + (28 / 118) * rect.width;
      const cy = rect.top + (74 / 148) * rect.height;
      const dx = Math.max(0.001, ev.clientX - cx);
      const dy = cy - ev.clientY;
      const deg = Math.max(-90, Math.min(90, Math.round((Math.atan2(dy, dx) * 180) / Math.PI)));
      state.fmtDraft.textRotation = deg;
      if (q("fmt-rot-deg")) q("fmt-rot-deg").value = String(deg);
      dial.outerHTML = buildOrientationDialSvg(deg);
      bindDial();
    };
    dial.onmousedown = (e) => {
      if (e.target && e.target.dataset && e.target.dataset.dialDeg != null) {
        const deg = Number(e.target.dataset.dialDeg);
        state.fmtDraft.textRotation = deg;
        render();
        return;
      }
      e.preventDefault();
      updateFromPtr(e);
      const mv = (ev) => updateFromPtr(ev);
      const up = () => { window.removeEventListener("mousemove", mv); window.removeEventListener("mouseup", up); };
      window.addEventListener("mousemove", mv);
      window.addEventListener("mouseup", up);
    };
  };
  bindDial();
  document.querySelectorAll("[data-fmt-font]").forEach((el) => el.onclick = () => { if (state.fmtDraft) { state.fmtDraft.fontFamily = el.dataset.fmtFont; render(); } });
  document.querySelectorAll("[data-fmt-fstyle]").forEach((el) => el.onclick = () => { if (state.fmtDraft) { state.fmtDraft.fontStyle = el.dataset.fmtFstyle; render(); } });
  document.querySelectorAll("[data-fmt-fsize]").forEach((el) => el.onclick = () => { if (state.fmtDraft) { state.fmtDraft.fontSize = Number(el.dataset.fmtFsize); render(); } });
  if (q("fmt-under-style")) q("fmt-under-style").onchange = (e) => { if (state.fmtDraft) { state.fmtDraft.underlineStyle = e.target.value; render(); } };
  if (q("fmt-strike")) q("fmt-strike").onchange = (e) => { if (state.fmtDraft) { state.fmtDraft.strikethrough = e.target.checked; render(); } };
  if (q("fmt-super")) q("fmt-super").onchange = (e) => { if (state.fmtDraft) { state.fmtDraft.superscript = e.target.checked; if (e.target.checked) state.fmtDraft.subscript = false; render(); } };
  if (q("fmt-sub")) q("fmt-sub").onchange = (e) => { if (state.fmtDraft) { state.fmtDraft.subscript = e.target.checked; if (e.target.checked) state.fmtDraft.superscript = false; render(); } };
  document.querySelectorAll("[data-fmt-bpreset]").forEach((el) => el.onclick = () => {
    if (!state.fmtDraft) initFmtDraft();
    const p = el.dataset.fmtBpreset;
    const st = state.borderLineStyle && state.borderLineStyle !== "none" ? state.borderLineStyle : "thin";
    const col = state.borderLineColor || "#1E293B";
    const mk = () => ({ style: st, color: col });
    state.fmtDraft.borderDirty = true;
    if (p === "none") state.fmtDraft.borderEdges = { t: null, mh: null, b: null, l: null, mv: null, r: null, dd: null, du: null };
    if (p === "outline") { state.fmtDraft.borderEdges.t = mk(); state.fmtDraft.borderEdges.b = mk(); state.fmtDraft.borderEdges.l = mk(); state.fmtDraft.borderEdges.r = mk(); }
    if (p === "inside") { state.fmtDraft.borderEdges.mh = mk(); state.fmtDraft.borderEdges.mv = mk(); }
    render();
  });
  document.querySelectorAll("[data-fmt-edge]").forEach((el) => el.onclick = () => {
    if (!state.fmtDraft) initFmtDraft();
    const k = el.dataset.fmtEdge;
    const st = state.borderLineStyle;
    const col = state.borderLineColor || "#1E293B";
    state.fmtDraft.borderDirty = true;
    if (st === "none") {
      state.fmtDraft.borderEdges[k] = null;
    } else {
      const cur = state.fmtDraft.borderEdges[k];
      if (cur && cur.style === st && (cur.color || "") === col) state.fmtDraft.borderEdges[k] = null;
      else state.fmtDraft.borderEdges[k] = { style: st, color: col };
    }
    render();
  });
  if (q("fmt-pattern-type")) q("fmt-pattern-type").onchange = (e) => { if (state.fmtDraft) { state.fmtDraft.patternType = e.target.value; render(); } };
  if (q("fmt-pattern-color")) q("fmt-pattern-color").oninput = (e) => {
    if (!state.fmtDraft) return;
    state.fmtDraft.patternColor = e.target.value.toUpperCase();
    const lbl = document.getElementById("fmt-pattern-color-val");
    if (lbl) lbl.textContent = state.fmtDraft.patternColor;
    const svg = document.getElementById("fmt-pattern-svg");
    if (svg) svg.innerHTML = buildPatternDefSvg("fmtPatPreview", state.fmtDraft.patternType, state.fmtDraft.patternColor, state.fmtDraft.bgColor);
  };
  if (q("fmt-locked")) q("fmt-locked").onchange = (e) => { if (state.fmtDraft) state.fmtDraft.locked = e.target.checked; };
  if (q("fmt-hidden-fn")) q("fmt-hidden-fn").onchange = (e) => { if (state.fmtDraft) state.fmtDraft.hiddenFormula = e.target.checked; };
  if (q("btn-apply-fmt")) q("btn-apply-fmt").onclick = () => {
    const d = state.fmtDraft || {};
    const bold = d.fontStyle === "bold" || d.fontStyle === "bold_italic";
    const italic = d.fontStyle === "italic" || d.fontStyle === "bold_italic";
    const numFmtMap = { General: "general", Text: "text", Percentage: "percent", Scientific: "scientific", Fraction: "fraction", Accounting: "accounting", Currency: "currency", Date: "date", Time: "time" };
    const p = {
      numFmt: d.customFmt === "general" ? "general" : (numFmtMap[d.numCat] && FMT_PRESETS[d.numCat] && FMT_PRESETS[d.numCat][0] === d.customFmt ? numFmtMap[d.numCat] : "custom"),
      customFmt: d.customFmt || "general",
      hAlign: d.hAlign,
      vAlign: d.vAlign,
      indent: Number(d.indent || 0),
      wrap: !!d.wrap,
      shrinkToFit: !!d.shrinkToFit,
      mergeCells: !!d.mergeCells,
      readingOrder: d.readingOrder || "context",
      textRotation: Number(d.textRotation || 0),
      fontFamily: d.fontFamily || "Inter",
      fontSize: Number(d.fontSize || 11),
      bold,
      italic,
      underlineStyle: d.underlineStyle || "none",
      underline: !!d.underlineStyle && d.underlineStyle !== "none",
      strikethrough: !!d.strikethrough,
      superscript: !!d.superscript,
      subscript: !!d.subscript,
      fgColor: d.fgColor || "",
      bgColor: d.bgColor || "",
      patternType: d.patternType || "none",
      patternColor: d.patternColor || "",
      locked: d.locked !== false,
      hiddenFormula: !!d.hiddenFormula,
    };
    if (d.borderDirty) p.borderEdges = d.borderEdges;
    state.modal = null;
    state.fmtDraft = null;
    runCmd("home.apply_format", p);
  };
}
