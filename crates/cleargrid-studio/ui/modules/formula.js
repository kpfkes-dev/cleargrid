// ClearGrid Studio — Formula ref highlighting, autocomplete, signature tooltip, F4 abs/rel cycling
import { state, ui, invoke, esc, colLetters, parseRefToken } from "./state.js";

export function canEnterPointMode(inputEl) {
  if (!inputEl) return false;
  const val = String(inputEl.value || "");
  if (!val.startsWith("=")) return false;
  const pos = inputEl.selectionStart != null ? inputEl.selectionStart : val.length;
  if (pos <= 0) return false;
  const before = val.slice(0, pos);
  return /[=+\-*/^&(,;<>:]\s*$/.test(before);
}

export function activeFormulaInput() {
  if (state.editing) {
    const ed = document.getElementById("inline-editor");
    if (ed) return { el: ed, target: { sheet: state.editing.sheet || (state.snap && state.snap.activeSheet), row: state.editing.row, col: state.editing.col } };
  }
  if (state.formulaFocused && state.formulaCell) {
    const fInp = document.getElementById("formula-input");
    if (fInp) return { el: fInp, target: state.formulaCell };
  }
  return null;
}

export function isPointModeReady() {
  const active = activeFormulaInput();
  if (!active) return false;
  const val = String(active.el.value || "");
  if (!val.startsWith("=")) return false;
  if (state.inputMode === "point") return true;
  if (state.pointRefRange && state.pointRefRange.inputId === active.el.id && state.pointRefRange.value === val) return true;
  return canEnterPointMode(active.el);
}

export function formatSheetPrefixJs(sheetName, editSheet) {
  if (!sheetName || sheetName === editSheet) return "";
  if (/^[A-Za-z_][A-Za-z0-9_.]*$/.test(sheetName)) return `${sheetName}!`;
  return `'${String(sheetName).replace(/'/g, "''")}'!`;
}

export function formatPointRef(sheetName, editSheet, r0, c0, r1, c1) {
  const loR = Math.min(r0, r1), hiR = Math.max(r0, r1);
  const loC = Math.min(c0, c1), hiC = Math.max(c0, c1);
  const prefix = formatSheetPrefixJs(sheetName, editSheet);
  const a = `${colLetters(loC)}${loR + 1}`;
  if (loR === hiR && loC === hiC) return `${prefix}${a}`;
  const b = `${colLetters(hiC)}${hiR + 1}`;
  return `${prefix}${a}:${b}`;
}

export function insertOrReplacePointRef(r0, c0, r1, c1, sheetName) {
  const active = activeFormulaInput();
  if (!active) return false;
  const { el, target } = active;
  const val = String(el.value || "");
  if (!val.startsWith("=")) return false;
  const refSheet = sheetName || (state.snap && state.snap.activeSheet) || target.sheet;
  const refText = formatPointRef(refSheet, target.sheet, r0, c0, r1, c1);
  const pr = state.pointRefRange;
  let start, end;
  if (pr && pr.inputId === el.id && pr.value === val) {
    start = pr.start;
    end = pr.end;
  } else if (canEnterPointMode(el)) {
    start = el.selectionStart != null ? el.selectionStart : val.length;
    end = el.selectionEnd != null ? el.selectionEnd : start;
  } else {
    return false;
  }
  const nextVal = val.slice(0, start) + refText + val.slice(end);
  const nextEnd = start + refText.length;
  el.value = nextVal;
  if (state.editing && el.id === "inline-editor") state.editing.text = nextVal;
  state.inputMode = "point";
  state.pointRefRange = {
    inputId: el.id,
    start,
    end: nextEnd,
    value: nextVal,
    sheet: refSheet,
    r0: Math.min(r0, r1),
    c0: Math.min(c0, c1),
  };
  if (typeof el.focus === "function") el.focus();
  if (typeof el.setSelectionRange === "function") el.setSelectionRange(nextEnd, nextEnd);
  const fWrap = document.getElementById("formula-hl-wrap");
  const fMirror = document.getElementById("formula-hl-mirror");
  if (el.id === "formula-input") {
    if (fWrap) fWrap.classList.toggle("hl-active", true);
    if (fMirror) fMirror.innerHTML = highlightFormulaHtml(nextVal);
  }
  updateRefHighlightsOnGrid(nextVal);
  cancelFnAc();
  return true;
}

export function clearPointRef() {
  state.pointRefRange = null;
}

export function activeFormulaHighlightText() {
  if (state.editing && String(state.editing.text || "").startsWith("=")) return state.editing.text;
  if (state.formulaFocused) {
    const fInp = document.getElementById("formula-input");
    if (fInp && String(fInp.value || "").startsWith("=")) return fInp.value;
    if (state.snap && String(state.snap.activeFormula || "").startsWith("=")) return state.snap.activeFormula;
  }
  return "";
}

export function extractFormulaRefRanges(text) {
  if (!text || !text.startsWith("=")) return [];
  const re = /\$?[A-Za-z]{1,3}\$?\d+(?::\$?[A-Za-z]{1,3}\$?\d+)?/g;
  const out = [];
  let m;
  while ((m = re.exec(text)) !== null) {
    const rng = parseRefToken(m[0]);
    if (rng) out.push({ token: m[0], idx: out.length % 6, ...rng });
  }
  return out;
}

export function highlightFormulaHtml(text) {
  if (!text || !text.startsWith("=")) return esc(text || "");
  const re = /\$?[A-Za-z]{1,3}\$?\d+(?::\$?[A-Za-z]{1,3}\$?\d+)?/g;
  let html = "", last = 0, idx = 0, m;
  while ((m = re.exec(text)) !== null) {
    html += esc(text.slice(last, m.index));
    html += `<span class="ref-tok-${idx % 6}">${esc(m[0])}</span>`;
    last = m.index + m[0].length;
    idx++;
  }
  html += esc(text.slice(last));
  return html;
}

export function updateRefHighlightsOnGrid(text) {
  if (document.getElementById("grid-canvas")) {
    ui.scheduleCanvasDraw();
    return;
  }
  document.querySelectorAll("td.cell[class*='ref-hl-']").forEach((td) => {
    for (let i = 0; i < 6; i++) td.classList.remove(`ref-hl-${i}`);
  });
  const ranges = extractFormulaRefRanges(text);
  ranges.forEach((rg) => {
    for (let r = rg.r0; r <= rg.r1; r++) {
      for (let c = rg.c0; c <= rg.c1; c++) {
        const td = document.querySelector(`td.cell[data-r="${r}"][data-c="${c}"]`);
        if (td) td.classList.add(`ref-hl-${rg.idx}`);
      }
    }
  });
}

let fnAcTimer = null;
export function currentFnAc(inputEl) {
  const ac = state.fnAc;
  if (!ac || !inputEl) return null;
  if (ac.inputId !== inputEl.id) return null;
  if (ac.value != null && ac.value !== inputEl.value) {
    state.fnAcSeq += 1;
    state.fnAc = null;
    renderFnAc();
    return null;
  }
  return ac;
}

export function cancelFnAc() {
  state.fnAcSeq += 1;
  clearTimeout(fnAcTimer);
  state.fnAc = null;
  renderFnAc();
}

export function updateFnAutocomplete(inputEl, text) {
  clearTimeout(fnAcTimer);
  const seq = (state.fnAcSeq += 1);
  if (!inputEl || !text || !text.startsWith("=")) {
    state.fnAc = null;
    renderFnAc();
    return;
  }
  const pos = inputEl.selectionStart != null ? inputEl.selectionStart : text.length;
  const before = text.slice(0, pos);
  const rect = inputEl.getBoundingClientRect();
  // Drop any dropdown that belongs to an older input value.
  if (state.fnAc && (state.fnAc.inputId !== inputEl.id || (state.fnAc.value != null && state.fnAc.value !== text))) {
    state.fnAc = null;
    renderFnAc();
  }
  const stillCurrent = () => inputEl.isConnected && inputEl.value === text &&
    state.fnAcSeq === seq && document.activeElement === inputEl;

  // Case 1: inside an open function call like =SUM( -> show signature tooltip
  const openMatch = before.match(/([A-Za-z][A-Za-z0-9_.]*)\([^()]*$/);
  if (openMatch) {
    const fnName = openMatch[1].toUpperCase();
    invoke("search_functions", { query: fnName, category: "All", limit: 6 }).then((res) => {
      if (!stillCurrent()) return;
      const hit = (res || []).find((f) => f.name.toUpperCase() === fnName) || (res && res[0]);
      if (hit) {
        state.fnAc = { items: [], idx: 0, value: text, sig: hit.signature, desc: hit.description, x: rect.left, y: rect.bottom + 4, inputId: inputEl.id };
        renderFnAc();
      }
    }).catch(() => {});
    return;
  }

  // Case 2: typing function prefix like =SU -> show autocomplete dropdown
  const prefMatch = before.match(/(?:^|[=+\-*/(,;\s])([A-Za-z][A-Za-z0-9_.]*)$/);
  if (!prefMatch) {
    if (state.fnAc) { state.fnAc = null; renderFnAc(); }
    return;
  }
  const pref = prefMatch[1].toUpperCase();
  fnAcTimer = setTimeout(() => {
    if (!stillCurrent()) return;
    invoke("search_functions", { query: pref, category: "All", limit: 8 }).then((res) => {
      if (!stillCurrent()) return;
      const items = (res || []).filter((f) => f.name.toUpperCase().startsWith(pref)).slice(0, 8);
      if (items.length) {
        state.fnAc = { items, idx: 0, value: text, prefix: pref, sig: items[0].signature, desc: items[0].description, x: rect.left, y: rect.bottom + 4, inputId: inputEl.id };
      } else {
        state.fnAc = null;
      }
      renderFnAc();
    }).catch(() => {});
  }, 40);
}

export function renderFnAc() {
  let box = document.getElementById("fn-ac-box");
  if (!state.fnAc) {
    if (box) box.remove();
    return;
  }
  if (!box) {
    box = document.createElement("div");
    box.id = "fn-ac-box";
    box.className = "fn-autocomplete";
    document.body.appendChild(box);
  }
  const ac = state.fnAc;
  box.style.left = `${Math.min(ac.x, window.innerWidth - 360)}px`;
  box.style.top = `${Math.min(ac.y, window.innerHeight - 240)}px`;
  if (ac.items && ac.items.length) {
    box.innerHTML = ac.items.map((f, i) => `<button type="button" class="fn-ac-item ${i === ac.idx ? "active" : ""}" data-ac-name="${esc(f.name)}"><b>${esc(f.name)}</b><span style="font-size:10.5px;color:var(--text-muted)">${esc(f.category)}</span></button>`).join("") +
      (ac.sig ? `<div class="fn-ac-sig" style="margin-top:4px">${esc(ac.sig)}</div>` : "");
    box.querySelectorAll("[data-ac-name]").forEach((btn) => {
      btn.onmousedown = (e) => {
        e.preventDefault();
        applyFnAutocomplete(btn.dataset.acName);
      };
    });
  } else if (ac.sig) {
    box.innerHTML = `<div class="fn-ac-sig">${esc(ac.sig)}</div>${ac.desc ? `<div style="padding:4px 8px;font-size:11px;color:var(--text-muted)">${esc(ac.desc)}</div>` : ""}`;
  }
}

export function applyFnAutocomplete(fnName) {
  const ac = state.fnAc;
  if (!ac) return;
  const inp = document.getElementById(ac.inputId);
  if (!inp) return;
  const val = inp.value;
  if (ac.value != null && ac.value !== val) {
    state.fnAc = null;
    renderFnAc();
    return;
  }
  const pos = inp.selectionStart != null ? inp.selectionStart : val.length;
  const before = val.slice(0, pos);
  const after = val.slice(pos);
  const nextBefore = before.replace(/([A-Za-z][A-Za-z0-9_.]*)$/, `${fnName}(`);
  inp.value = nextBefore + after;
  inp.focus();
  inp.setSelectionRange(nextBefore.length, nextBefore.length);
  if (state.editing) state.editing.text = inp.value;
  state.fnAcSeq += 1;
  state.fnAc = null;
  renderFnAc();
  updateFnAutocomplete(inp, inp.value);
  updateRefHighlightsOnGrid(inp.value);
}

// Scan formula references while skipping string literals, quoted sheet names,
// and identifiers immediately followed by "(" (function names).
function scanFormulaRefs(val) {
  const out = [];
  let i = 0;
  while (i < val.length) {
    const ch = val[i];
    if (ch === '"' || ch === "'") {
      const quote = ch;
      i += 1;
      while (i < val.length) {
        if (val[i] === quote) {
          if (val[i + 1] === quote) { i += 2; continue; }
          i += 1;
          break;
        }
        i += 1;
      }
      continue;
    }
    if (ch === "$" || /[A-Za-z]/.test(ch)) {
      const m = /^(\$?)([A-Za-z]{1,3})(\$?)(\d+)/.exec(val.slice(i));
      if (m) {
        const start = i;
        const end = i + m[0].length;
        const prev = start > 0 ? val[start - 1] : "";
        const next = end < val.length ? val[end] : "";
        let j = end;
        while (j < val.length && /\s/.test(val[j])) j += 1;
        const followedByParen = val[j] === "(";
        const prevBad = /[A-Za-z0-9_.]/.test(prev);
        const nextBad = /[A-Za-z0-9_!.]/.test(next) || followedByParen;
        if (!prevBad && !nextBad) {
          out.push({
            start,
            end,
            absCol: m[1] === "$",
            col: m[2],
            absRow: m[3] === "$",
            row: m[4],
          });
        }
        i = end;
        continue;
      }
    }
    i += 1;
  }
  return out;
}

// F4 cycles A1 -> $A$1 -> A$1 -> $A1 -> A1 around cursor inside formula editor
export function cycleRefAbsMode(inp) {
  if (!inp) return false;
  const val = inp.value || "";
  const pos = inp.selectionStart != null ? inp.selectionStart : val.length;
  const refs = scanFormulaRefs(val);
  for (const ref of refs) {
    const { start, end, absCol, col, absRow, row } = ref;
    if (pos >= start && pos <= end) {
      let next;
      if (!absCol && !absRow) next = `$${col}$${row}`;
      else if (absCol && absRow) next = `${col}$${row}`;
      else if (!absCol && absRow) next = `$${col}${row}`;
      else next = `${col}${row}`;
      inp.value = val.slice(0, start) + next + val.slice(end);
      const np = start + next.length;
      inp.setSelectionRange(np, np);
      if (state.editing) state.editing.text = inp.value;
      updateRefHighlightsOnGrid(inp.value);
      return true;
    }
  }
  return false;
}
