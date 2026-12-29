// ClearGrid Studio — Main UI Controller (100% offline, Tauri v2 IPC, zero stubs)
(function () {
  const { esc, ic, brText, renderBackstage, renderPivotPane, renderBottomDrawer, renderChartSvg } = window.CG_VIEWS;
  const t = (key, vars) => (window.CG_I18N ? window.CG_I18N.makeT(state.snap)(key, vars) : key);
  const TAB_KEYS = {
    "Home": "tab_home", "Insert": "tab_insert", "Draw": "tab_draw",
    "Page Layout": "tab_page_layout", "Formulas": "tab_formulas", "Data": "tab_data",
    "Review": "tab_review", "View": "tab_view", "Automate": "tab_automate", "Help": "tab_help",
  };
  const invoke = (cmd, args) => {
    const tauriInvoke =
      (window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke) ||
      (window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke);
    if (tauriInvoke) {
      return tauriInvoke(cmd, args || {});
    }
    // Headless DOM verification bridge (only populated by automated browser test harness)
    if (window.__CG_MOCK_INVOKE__) return window.__CG_MOCK_INVOKE__(cmd, args || {});
    return Promise.reject(new Error("Tauri IPC unavailable"));
  };

  const TABS = ["Home", "Insert", "Draw", "Page Layout", "Formulas", "Data", "Review", "View", "Automate", "Help"];
  // Unified 4-tier palette (ClearGrid original calibrated swatches):
  // Row 0 = 10 base theme colors; Rows 1..5 = 5 calibrated tints/shades => 10x6 = 60 swatches.
  const THEME_COLORS_GRID = [
    // Row 0: Base
    "#FFFFFF", "#111827", "#E5E7EB", "#334155", "#0F7643", "#2563EB", "#D97706", "#DC2626", "#7C3AED", "#0D9488",
    // Row 1: Lightest tint
    "#F9FAFB", "#4B5563", "#D1D5DB", "#E2E8F0", "#DCFCE7", "#DBEAFE", "#FEF3C7", "#FEE2E2", "#EDE9FE", "#CCFBF1",
    // Row 2: Light tint
    "#F3F4F6", "#374151", "#9CA3AF", "#CBD5E1", "#BBF7D0", "#BFDBFE", "#FDE68A", "#FECACA", "#DDD6FE", "#99F6E4",
    // Row 3: Medium tint
    "#E5E7EB", "#1F2937", "#6B7280", "#94A3B8", "#86EFAC", "#93C5FD", "#FCD34D", "#FCA5A5", "#C4B5FD", "#5EEAD4",
    // Row 4: Shade
    "#D1D5DB", "#0F172A", "#4B5563", "#64748B", "#16A34A", "#3B82F6", "#F59E0B", "#EF4444", "#8B5CF6", "#14B8A6",
    // Row 5: Darkest shade
    "#9CA3AF", "#000000", "#374151", "#1E293B", "#064E3B", "#1E3A8A", "#78350F", "#7F1D1D", "#4C1D95", "#134E4A",
  ];
  const STANDARD_COLORS = [
    "#991B1B", "#DC2626", "#EA580C", "#EAB308", "#84CC16",
    "#16A34A", "#06B6D4", "#2563EB", "#1E3A8A", "#7C3AED",
  ];
  const LINE_STYLES = [
    { id: "none", labelKey: "bstyle_none", width: 0, dash: "" },
    { id: "hair", labelKey: "bstyle_hair", width: 1, dash: "1,1" },
    { id: "dotted", labelKey: "bstyle_dotted", width: 1.2, dash: "2,2" },
    { id: "dashDotDot", labelKey: "bstyle_dash_dot_dot", width: 1.3, dash: "6,2,1.5,2,1.5,2" },
    { id: "dashDot", labelKey: "bstyle_dash_dot", width: 1.3, dash: "6,2,1.5,2" },
    { id: "dashed", labelKey: "bstyle_dashed", width: 1.3, dash: "5,3" },
    { id: "thin", labelKey: "bstyle_thin", width: 1.2, dash: "" },
    { id: "mediumDashDotDot", labelKey: "bstyle_med_ddd", width: 2.2, dash: "7,2.5,1.5,2.5,1.5,2.5" },
    { id: "slantDashDot", labelKey: "bstyle_slant_dd", width: 2.2, dash: "8,2,2,2" },
    { id: "mediumDashDot", labelKey: "bstyle_med_dd", width: 2.2, dash: "7,2.5,1.5,2.5" },
    { id: "mediumDashed", labelKey: "bstyle_med_dash", width: 2.2, dash: "6,3" },
    { id: "medium", labelKey: "bstyle_medium", width: 2.5, dash: "" },
    { id: "thick", labelKey: "bstyle_thick", width: 3.5, dash: "" },
    { id: "double", labelKey: "bstyle_double", width: 3, dash: "", dbl: true },
  ];
  const BORDER_GLYPH_MAP = {
    bottom: "g-bottom", top: "g-top", left: "g-left", right: "g-right",
    none: "g-none", all: "g-all", outside: "g-outside", thick_box: "g-thick",
    double_bottom: "g-double-bottom", thick_bottom: "g-thick-bottom",
    top_thin_bottom_thin: "g-top-thin-bottom", top_thick_bottom: "g-top-thick-bottom",
    top_bottom: "g-tb", inside: "g-inside",
  };
  const SYMBOLS = ["±", "×", "÷", "≈", "≠", "≤", "≥", "∞", "√", "∑", "∏", "π", "Δ", "α", "β", "γ", "€", "£", "¥", "₴", "$", "¢", "©", "®", "™", "°", "→", "←", "↑", "↓", "✓", "★"];
  const FMT_PRESETS = {
    General: ["general"],
    Number: ["0.00", "#,##0", "#,##0.00", "0", "#,##0;[Red]-#,##0"],
    Currency: ["$#,##0.00", "$#,##0", "$#,##0.00;[Red]($#,##0.00)"],
    Accounting: ["_($* #,##0.00_);_($* (#,##0.00);_($* \"-\"??_);_(@_)", "$#,##0.00;($#,##0.00)"],
    Date: ["d-mmm-yy", "m/d/yyyy", "dddd, mmmm d, yyyy"],
    Time: ["hh:mm", "h:mm AM/PM", "hh:mm:ss"],
    Percentage: ["0%", "0.00%", "+0.0%;-0.0%;0.0%"],
    Fraction: ["# ?/?", "# ??/??"],
    Scientific: ["0.00E+00", "0.0E+00"],
    Text: ["@"],
    Special: ["00000", "000-00-0000", "(###) ###-####"],
    Custom: ["#,##0;[Red]-#,##0", "0.00", "#,##0.00", "$#,##0.00;($#,##0.00)", "0.0%"],
  };
  const PATTERN_STYLES = [
    ["none", "pat_none"], ["solid", "pat_solid"], ["gray75", "pat_gray75"],
    ["gray50", "pat_gray50"], ["gray25", "pat_gray25"], ["stripe_h", "pat_stripe_h"],
    ["stripe_v", "pat_stripe_v"], ["stripe_dd", "pat_stripe_dd"], ["stripe_du", "pat_stripe_du"],
    ["grid", "pat_grid"], ["trellis", "pat_trellis"],
  ];

  const state = {
    snap: null,
    tab: "Home",
    backstage: false,
    backstagePage: "home",
    optionsCat: 0,
    recentTab: "recent",
    recentQuery: "",
    drawer: null, // "pr" | "xray"
    xray: null,
    xrayTab: "trace",
    modal: null, // "format" | "fn" | "palette" | "find" | "comment" | "link" | "symbol" | "condfmt" | "names" | "goalseek" | "textcols" | "help" | "paste_special"
    editing: null, // { row, col, text }
    pendingCommit: null, // promise for an in-flight edit commit
    optimisticActive: null, // local { row, col } selection until cell.select IPC resolves
    optimisticSeq: 0,
    formulaCell: null, // { row, col } target captured when formula bar gains focus
    fxOriginal: null,
    formulaPending: null, // deferred formula-bar commit on blur
    formulaBlurTimer: null,
    fnAcSeq: 0, // invalidates stale async autocomplete lookups
    tabAnchorCol: null,
    draggingSel: null, // { r0, c0, r1, c1 }
    copyRange: null, // { sheet, r0, c0, r1, c1 }
    formulaFocused: false,
    fnAc: null, // { items, idx, sig, x, y }
    ctxMenu: null, // { x, y }
    ctxPasteSub: false,
    pastePop: null, // { x, y }
    dvPop: null, // { row, col, x, y, items }
    dvError: null, // { row, col, addr, attempted, previous, rule, message }
    dvHelpOpen: false,
    colorPop: null, // { kind: "bg"|"fg"|"border", x, y }
    filterPop: null, // { col, x, y }
    fltSearch: "",
    fltDraftHidden: null, // Set of hidden values for open filter popover
    fltSubmenu: false,
    fltCondDraft: null, // { op, value, value2 }
    borderPop: null, // { x, y }
    borderSubmenu: null, // "color" | "style" | null
    borderLineStyle: "thin",
    borderLineColor: "#1E293B",
    borderDrawMode: null, // null | "pencil" | "grid" | "eraser"
    borderDrawDrag: null, // { r0, c0, r1, c1 }
    lastBorderStyle: "all",
    lastBgColor: "#FEF08A",
    lastFgColor: "#DC2626",
    lastMergeMode: "merge_center",
    numFmtPop: null, // { x, y }
    freezePop: null, // { x, y }
    mergePop: null, // { x, y }
    psDraft: { mode: "all", operation: "none", skipBlanks: false, transpose: false },
    fmtDraft: null,
    palHexOpen: false,
    palHexValue: "#0F7643",
    sheetListOpen: false,
    gridScrollTop: 0,
    gridScrollLeft: 0,
    selectedChart: null, // chart id with selection frame / resize handles
    lastRStart: -1,
    lastREnd: -1,
    lastCStart: -1,
    lastCEnd: -1,
    lastCopyTsv: "",
    virtualMeta: null,
    commands: [],
    fnResults: [],
    fnQuery: "SUM",
    fnCat: "All",
    fnSelected: "SUMIFS",
    paletteQuery: "",
    findQuery: "",
    findMatches: [],
    fmtTab: "Number",
    fmtCat: "Custom",
    fmtCustom: "#,##0;[Red]-#,##0",
    toastTimer: null,
  };

  function colLetters(col) {
    let s = "", c = col + 1;
    while (c > 0) { const rem = (c - 1) % 26; s = String.fromCharCode(65 + rem) + s; c = Math.floor((c - 1) / 26); }
    return s;
  }

  function parseRefToken(tok) {
    const clean = tok.replace(/\$/g, "");
    const parts = clean.split(":");
    const p1 = parts[0].match(/^([A-Za-z]+)(\d+)$/);
    if (!p1) return null;
    const toCol = (s) => { let c = 0; for (const ch of s.toUpperCase()) c = c * 26 + (ch.charCodeAt(0) - 64); return c - 1; };
    const r0 = Number(p1[2]) - 1, c0 = toCol(p1[1]);
    if (parts[1]) {
      const p2 = parts[1].match(/^([A-Za-z]+)(\d+)$/);
      if (p2) return { r0: Math.min(r0, Number(p2[2]) - 1), c0: Math.min(c0, toCol(p2[1])), r1: Math.max(r0, Number(p2[2]) - 1), c1: Math.max(c0, toCol(p2[1])) };
    }
    return { r0, c0, r1: r0, c1: c0 };
  }

  function activeFormulaHighlightText() {
    if (state.editing && String(state.editing.text || "").startsWith("=")) return state.editing.text;
    if (state.formulaFocused && state.snap && String(state.snap.activeFormula || "").startsWith("=")) return state.snap.activeFormula;
    return "";
  }

  function extractFormulaRefRanges(text) {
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

  function highlightFormulaHtml(text) {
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

  function updateRefHighlightsOnGrid(text) {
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
  function currentFnAc(inputEl) {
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

  function cancelFnAc() {
    state.fnAcSeq += 1;
    clearTimeout(fnAcTimer);
    state.fnAc = null;
    renderFnAc();
  }

  function updateFnAutocomplete(inputEl, text) {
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

  function renderFnAc() {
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

  function applyFnAutocomplete(fnName) {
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

  // F4 cycles A1 -> $A$1 -> A$1 -> $A1 -> A1 around cursor inside formula editor
  function cycleRefAbsMode(inp) {
    if (!inp) return false;
    const val = inp.value || "";
    const pos = inp.selectionStart != null ? inp.selectionStart : val.length;
    const re = /(\$?)([A-Za-z]{1,3})(\$?)(\d+)/g;
    let m;
    while ((m = re.exec(val)) !== null) {
      const start = m.index;
      const end = start + m[0].length;
      if (pos >= start && pos <= end) {
        const absCol = m[1] === "$";
        const col = m[2];
        const absRow = m[3] === "$";
        const row = m[4];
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

  function showToast(msg) {
    const el = document.getElementById("toast");
    if (!el || !msg) return;
    el.textContent = msg;
    el.classList.add("show");
    clearTimeout(state.toastTimer);
    state.toastTimer = setTimeout(() => el.classList.remove("show"), 2000);
  }

  function applyThemeAndLocale() {
    if (!state.snap) return;
    const html = document.documentElement;
    const t = state.snap.settings.theme;
    const isDark = t === "dark" || (t === "system" && window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches);
    html.classList.toggle("dark", isDark);
    html.classList.toggle("high-contrast", !!state.snap.settings.highContrast);
    html.classList.toggle("reduced-motion", !!state.snap.settings.reducedMotion);
    html.classList.toggle("a11y-hints", !!state.snap.settings.a11yHints);
    html.dir = state.snap.locale.direction === "rtl" ? "rtl" : "ltr";
    html.lang = state.snap.locale.code || "en";
    const winTitle = `ClearGrid Studio — ${state.snap.fileName}`;
    document.title = winTitle;
    if (window.__TAURI__?.core?.invoke || window.__TAURI_INTERNALS__?.invoke) {
      invoke("set_window_title", { title: winTitle }).catch(() => {});
    }
  }

  function localizedStatus(msg) {
    if (!msg) return "";
    const code = (state.snap && state.snap.locale && state.snap.locale.code) || "en";
    if (msg === "Ready") return t("status_ready");
    if (msg === "Options saved") return t("opt_saved");
    if (msg.startsWith("Language set to ") && state.snap && state.snap.locale) {
      return t("lang_set_toast", { name: state.snap.locale.nativeName });
    }
    if (code === "ru") {
      if (msg === "Options reset to defaults") return "Параметры сброшены по умолчанию";
      if (msg === "AutoSave ON") return "Автосохранение ВКЛ";
      if (msg === "AutoSave OFF") return "Автосохранение ВЫКЛ";
      if (msg === "Removed trace arrows") return "Стрелки трассировки удалены";
      if (msg.startsWith("Switched to ")) return "Лист: " + msg.slice(12);
      if (msg.startsWith("Tracing ")) return "Трассировка: " + msg.slice(8);
      if (msg.startsWith("Inserted ")) return "Добавлено: " + msg.slice(9);
      if (msg.startsWith("Built Pivot Summary")) return "Сводная таблица построена";
      if (msg.startsWith("PivotTable Fields opened")) return "Поля сводной открыты";
      if (msg.startsWith("PivotTable Fields closed")) return "Поля сводной закрыты";
      if (msg.startsWith("Saved ")) return "Сохранено: " + msg.slice(6);
      if (msg.startsWith("Opened ")) return "Открыто: " + msg.slice(7);
      if (msg.startsWith("Created ")) return "Создано: " + msg.slice(8);
      if (msg.startsWith("Unknown command: ")) return "Неизвестная команда: " + msg.slice(17);
      if (msg.startsWith("Error: ")) return "Ошибка: " + msg.slice(7);
    } else if (code === "uk") {
      if (msg === "Options reset to defaults") return "Параметри скинуто за замовчуванням";
      if (msg === "AutoSave ON") return "Автозбереження УВІМК";
      if (msg === "AutoSave OFF") return "Автозбереження ВИМК";
      if (msg === "Removed trace arrows") return "Стрілки трасування прибрано";
      if (msg.startsWith("Switched to ")) return "Аркуш: " + msg.slice(12);
      if (msg.startsWith("Tracing ")) return "Трасування: " + msg.slice(8);
      if (msg.startsWith("Inserted ")) return "Додано: " + msg.slice(9);
      if (msg.startsWith("Built Pivot Summary")) return "Зведену таблицю побудовано";
      if (msg.startsWith("PivotTable Fields opened")) return "Поля зведеної відкрито";
      if (msg.startsWith("PivotTable Fields closed")) return "Поля зведеної закрито";
      if (msg.startsWith("Saved ")) return "Збережено: " + msg.slice(6);
      if (msg.startsWith("Opened ")) return "Відкрито: " + msg.slice(7);
      if (msg.startsWith("Created ")) return "Створено: " + msg.slice(8);
      if (msg.startsWith("Unknown command: ")) return "Невідома команда: " + msg.slice(17);
      if (msg.startsWith("Error: ")) return "Помилка: " + msg.slice(7);
    }
    return msg;
  }

  function closePopups() {
    state.filterPop = null;
    state.fltSubmenu = false;
    state.fltCondDraft = null;
    state.fltDraftHidden = null;
    state.ctxMenu = null;
    state.ctxPasteSub = false;
    state.pastePop = null;
    state.dvPop = null;
    state.colorPop = null;
    state.borderPop = null;
    state.borderSubmenu = null;
    state.numFmtPop = null;
    state.freezePop = null;
    state.mergePop = null;
    state.palHexOpen = false;
    state.sheetListOpen = false;
  }

  function parseRangeJs(rng) {
    const clean = String(rng || "").trim();
    if (!clean) return null;
    const body = clean.includes("!") ? clean.slice(clean.lastIndexOf("!") + 1) : clean;
    return parseRefToken(body);
  }

  function findDvRule(snap, r, c) {
    if (!snap || !snap.dataValidations || !snap.dataValidations.length) return null;
    for (const dv of snap.dataValidations) {
      const b = parseRangeJs(dv.range);
      if (b && r >= b.r0 && r <= b.r1 && c >= b.c0 && c <= b.c1) return dv;
    }
    return null;
  }

  function resolveDvItems(snap, dv) {
    if (!dv || dv.kind !== "list") return [];
    const raw = String(dv.formula1 || "").trim().replace(/^"|"$/g, "");
    if (!raw) return [];
    const b = parseRangeJs(raw);
    if (b && snap && snap.cells) {
      const out = [];
      for (let r = b.r0; r <= b.r1; r++) {
        for (let c = b.c0; c <= b.c1; c++) {
          const cell = snap.cells.find((x) => x.row === r && x.col === c);
          if (cell && cell.display) out.push(cell.display);
        }
      }
      if (out.length) return out;
    }
    return raw.split(",").map((s) => s.trim()).filter(Boolean);
  }

  function initFmtDraft() {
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

  function openFormatCellsModal(tabName) {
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

  function buildPatternDefSvg(id, type, fg, bg) {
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

  function buildOrientationDialSvg(deg) {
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

  function buildBorderPreviewSvg(edges) {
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

  function isCellInMerge(snap, r, c) {
    if (!snap || !snap.cells) return false;
    for (const cell of snap.cells) {
      if (cell.mergedSpan) {
        const [rs, cs] = cell.mergedSpan;
        if (r >= cell.row && r < cell.row + rs && c >= cell.col && c < cell.col + cs) return true;
      }
    }
    return false;
  }

  function numFmtLabel(fmt) {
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

  function formatThousandsJs(v, dec) {
    const neg = v < 0;
    const parts = Math.abs(v).toFixed(dec).split(".");
    parts[0] = parts[0].replace(/\B(?=(\d{3})+(?!\d))/g, ",");
    return (neg ? "-" : "") + parts.join(".");
  }

  function serialToDateParts(serial) {
    const days = Math.floor(serial);
    if (days <= 0) return null;
    const adj = days >= 60 ? days - 1 : days;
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

  function formatFractionJs(v) {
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

  function formatLiveSample(numVal, rawText, fmtId) {
    const hasNum = Number.isFinite(numVal);
    const v = hasNum ? (numVal === 0 ? 0 : numVal) : 1234.56;
    if (fmtId === "text") return hasNum ? String(numVal) : String(rawText || "1234.56");
    if (fmtId === "general") {
      if (!hasNum) return String(rawText || "General");
      if (Math.abs(v - Math.round(v)) < 1e-10 && Math.abs(v) < 1e12) return String(Math.round(v));
      return Number(v.toPrecision(12)).toString();
    }
    if (fmtId === "number2") return formatThousandsJs(v, 2);
    if (fmtId === "currency") return v < 0 ? `-$${formatThousandsJs(-v, 2)}` : `$${formatThousandsJs(v, 2)}`;
    if (fmtId === "accounting") {
      if (Math.abs(v) < 1e-12) return "$ -";
      return v < 0 ? `$ (${formatThousandsJs(-v, 2)})` : `$ ${formatThousandsJs(v, 2)}`;
    }
    if (fmtId === "short_date" || fmtId === "date") {
      const serial = v >= 1 && v < 2958466 ? v : 45658;
      const dp = serialToDateParts(serial);
      if (!dp) return "1/1/2025";
      return `${dp.m}/${dp.d}/${dp.y}`;
    }
    if (fmtId === "long_date") {
      const serial = v >= 1 && v < 2958466 ? v : 45658;
      const dp = serialToDateParts(serial);
      const days = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
      const mons = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
      if (!dp) return "Wednesday, January 1, 2025";
      return `${days[dp.wd]}, ${mons[dp.m - 1]} ${dp.d}, ${dp.y}`;
    }
    if (fmtId === "time") {
      const frac = Math.abs(v - Math.floor(v));
      const totalMin = Math.round(frac * 1440);
      const hh = String(Math.floor(totalMin / 60) % 24).padStart(2, "0");
      const mm = String(totalMin % 60).padStart(2, "0");
      return `${hh}:${mm}`;
    }
    if (fmtId === "percent") return `${(v * 100).toFixed(2)}%`;
    if (fmtId === "fraction") return formatFractionJs(v);
    if (fmtId === "scientific") return v.toExponential(2).replace("e+", "E+").replace("e-", "E-");
    return String(v);
  }

  function activeNumericValue() {
    const ac = activeCell();
    if (!ac) return { hasNum: false, num: NaN, raw: "" };
    const candidates = [ac.display, ac.raw];
    for (const c of candidates) {
      if (c == null) continue;
      const cleaned = String(c).trim().replace(/^\$\s*/, "").replace(/,/g, "");
      if (!cleaned) continue;
      if (cleaned.endsWith("%")) {
        const n = Number(cleaned.slice(0, -1));
        if (Number.isFinite(n)) return { hasNum: true, num: n / 100, raw: ac.raw || "" };
      }
      const n = Number(cleaned);
      if (Number.isFinite(n)) return { hasNum: true, num: n, raw: ac.raw || "" };
    }
    return { hasNum: false, num: NaN, raw: ac.raw || "" };
  }

  function clampPopupPos(x, y, popW, popH) {
    const pad = 8;
    const vw = window.innerWidth || 1280;
    const vh = window.innerHeight || 720;
    const left = Math.max(pad, Math.min(x, vw - popW - pad));
    const top = Math.max(pad, Math.min(y, vh - popH - pad));
    return { left, top };
  }

  // Optimistically move the active cell so a keystroke arriving before the
  // async cell.select IPC resolves still edits the cell the user clicked.
  function optimisticActive(row, col) {
    const s = state.snap;
    if (!s) return;
    state.optimisticActive = { row, col };
    state.optimisticSeq += 1;
    s.activeRow = row;
    s.activeCol = col;
    s.selR0 = row;
    s.selR1 = row;
    s.selC0 = col;
    s.selC1 = col;
  }

  function applyOptimisticSnapshot(opt) {
    const s = state.snap;
    if (!s || !opt) return;
    s.activeRow = opt.row;
    s.activeCol = opt.col;
    s.selR0 = opt.row;
    s.selR1 = opt.row;
    s.selC0 = opt.col;
    s.selC1 = opt.col;
    const oc = (s.cells || []).find((c) => c.row === opt.row && c.col === opt.col);
    s.activeFormula = oc ? oc.raw : "";
  }

  window.addEventListener("mouseup", () => {
    if (state.borderDrawDrag) {
      const d = state.borderDrawDrag;
      state.borderDrawDrag = null;
      const r0 = Math.min(d.r0, d.r1), r1 = Math.max(d.r0, d.r1);
      const c0 = Math.min(d.c0, d.c1), c1 = Math.max(d.c0, d.c1);
      const mode = state.borderDrawMode === "grid" ? "all" : "outside";
      if (state.borderDrawMode === "eraser") {
        runCmd("home.border_draw_range", { r0, c0, r1, c1, mode: "none" });
      } else {
        runCmd("home.border_draw_range", { r0, c0, r1, c1, mode, lineStyle: state.borderLineStyle, color: state.borderLineColor });
      }
      return;
    }
    if (state.draggingSel) {
      const d = state.draggingSel;
      state.draggingSel = null;
      if (d.r0 !== d.r1 || d.c0 !== d.c1) {
        optimisticActive(d.r0, d.c0);
        runCmd("cell.select", { row: d.r0, col: d.c0, rowEnd: d.r1, colEnd: d.c1 }, { silent: true });
      }
    }
  });

  function trackPendingCommit(p) {
    state.pendingCommit = p;
    const done = () => { if (state.pendingCommit === p) state.pendingCommit = null; };
    p.then(done, done);
    return p;
  }

  // Commit the inline editor value (optionally navigating afterwards).
  // Clears state.editing immediately so blur handlers cannot double-commit.
  function commitInlineEdit(nav, renderNow) {
    const edit = state.editing;
    if (!edit) return Promise.resolve();
    const ed = document.getElementById("inline-editor");
    const value = ed ? ed.value : String(edit.text == null ? "" : edit.text);
    state.editing = null;
    cancelFnAc();
    if (nav) optimisticActive(nav.row, nav.col);
    if (renderNow) render();
    const p = (async () => {
      await runCmd("cell.set", { row: edit.row, col: edit.col, value });
      if (nav) await runCmd("cell.select", { row: nav.row, col: nav.col }, { silent: true });
    })();
    return trackPendingCommit(p);
  }

  function cancelInlineEdit() {
    if (!state.editing) return;
    state.editing = null;
    state.tabAnchorCol = null;
    cancelFnAc();
    render();
  }

  function normalizeTsv(text) {
    return String(text || "").replace(/\r\n/g, "\n").replace(/\r/g, "\n").replace(/\n$/, "");
  }

  function buildSelectionTsv() {
    const s = state.snap;
    if (!s) return "";
    const map = cellMap();
    const lines = [];
    for (let r = s.selR0; r <= s.selR1; r++) {
      const cols = [];
      for (let c = s.selC0; c <= s.selC1; c++) {
        const cell = map.get(`${r}:${c}`);
        cols.push(cell ? String(cell.display || "").replace(/[\t\r\n]/g, " ") : "");
      }
      lines.push(cols.join("\t"));
    }
    return lines.join("\n");
  }

  async function writeOsClipboard(text) {
    if (text == null) return false;
    try {
      if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
        await navigator.clipboard.writeText(text);
        return true;
      }
    } catch (_) { /* fallback below */ }
    try {
      const ta = document.createElement("textarea");
      ta.value = text;
      ta.setAttribute("readonly", "");
      ta.style.cssText = "position:fixed;left:-9999px;top:0;opacity:0";
      document.body.appendChild(ta);
      ta.select();
      const ok = document.execCommand("copy");
      document.body.removeChild(ta);
      return ok;
    } catch (_) {
      return false;
    }
  }

  async function readOsClipboard() {
    try {
      if (navigator.clipboard && typeof navigator.clipboard.readText === "function") {
        return await navigator.clipboard.readText();
      }
    } catch (_) { /* permission denied or unavailable */ }
    return null;
  }

  let cmdQueue = Promise.resolve();
  function runCmd(cmd, payload, opts) {
    const callToken = state.optimisticSeq;
    const exec = async () => {
      let nextPayload = payload || {};
      if (cmd === "home.paste" && nextPayload.externalText == null) {
        const ext = await readOsClipboard();
        if (ext != null && ext !== "") {
          const norm = normalizeTsv(ext);
          if (norm !== "" && norm !== state.lastCopyTsv) {
            nextPayload = Object.assign({}, nextPayload, { externalText: ext });
          }
        }
      }
      return executeCmd(cmd, nextPayload, opts, callToken);
    };
    const p = cmdQueue.then(exec, exec);
    cmdQueue = p.then(() => {}, () => {});
    return p;
  }

  async function executeCmd(cmd, payload, opts, callToken) {
    try {
      const res = await invoke("dispatch_command", { cmd, payload: payload || {} });
      state.snap = res.snapshot;
      if (state.optimisticActive) {
        const opt = state.optimisticActive;
        const authoritative = cmd === "sheet.select" || cmd.startsWith("file.") ||
          cmd === "home.undo" || cmd === "home.redo" ||
          cmd === "review.pr_accept_cell" || cmd === "review.pr_reject_cell" ||
          cmd === "formulas.insert_fn";
        if (cmd === "cell.select") {
          if (callToken === state.optimisticSeq) {
            state.optimisticActive = null;
          } else {
            // Older selection response: keep the newer local selection.
            applyOptimisticSnapshot(opt);
          }
        } else if (authoritative) {
          state.optimisticActive = null;
        } else {
          // Non-navigation command (cell.set etc.): keep local selection.
          applyOptimisticSnapshot(opt);
        }
      }
      if (cmd.startsWith("file.new_") || cmd === "file.open") {
        state.xray = null;
        if (state.drawer === "xray") state.drawer = null;
        if (state.drawer === "pr" && !state.snap.prBranch) state.drawer = null;
        closePopups();
      }
      if (cmd === "sheet.select") {
        closePopups();
      }
      applyThemeAndLocale();
      if (res.data && res.data.validationError) {
        state.dvError = res.data.validationError;
        state.dvHelpOpen = false;
        state.modal = "dv_error";
        state.editing = null;
        render();
        return res;
      }
      if (opts && opts.silent !== true && res.message) showToast(localizedStatus(res.message));
      if (cmd === "home.copy" || cmd === "home.cut") {
        state.copyRange = {
          sheet: state.snap.activeSheet,
          r0: state.snap.selR0,
          c0: state.snap.selC0,
          r1: state.snap.selR1,
          c1: state.snap.selC1,
        };
        const tsv = res.data && typeof res.data.tsv === "string" ? res.data.tsv : "";
        if (tsv) {
          state.lastCopyTsv = normalizeTsv(tsv);
          writeOsClipboard(tsv);
        }
      }
      if (cmd === "formulas.xray" || cmd === "formulas.heatmap") {
        state.xray = res.data;
        state.drawer = "xray";
        state.xrayTab = cmd === "formulas.heatmap" ? "heatmap" : "trace";
      }
      if (cmd === "review.risk_audit" && opts && opts.openXray) {
        await openXray("trace");
        return res;
      }
      render();
      return res;
    } catch (err) {
      showToast(String(err));
      console.error("[ClearGrid]", cmd, err);
      return undefined;
    }
  }

  async function openXray(tab) {
    try {
      state.xray = await invoke("get_xray_report");
      state.drawer = "xray";
      state.xrayTab = tab || "trace";
      render();
    } catch (err) { showToast(String(err)); }
  }

  async function loadFunctions() {
    try {
      state.fnResults = await invoke("search_functions", { query: state.fnQuery, category: state.fnCat, limit: 80 });
      if (state.fnResults.length && !state.fnResults.some((f) => f.name === state.fnSelected)) {
        state.fnSelected = state.fnResults[0].name;
      }
      render();
    } catch (err) { console.error(err); }
  }

  function cellMap() {
    const map = new Map();
    if (!state.snap) return map;
    for (const c of state.snap.cells) map.set(`${c.row}:${c.col}`, c);
    return map;
  }

  function activeCell() {
    if (!state.snap) return null;
    return state.snap.cells.find((c) => c.row === state.snap.activeRow && c.col === state.snap.activeCol) || null;
  }

  function renderRibbon() {
    const s = state.snap;
    const ac = activeCell() || {};
    const prCount = s.prBranch ? s.prBranch.total : 0;

    if (state.tab === "Insert") {
      return `
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="insert.pivot">${ic("pivot")}<span>${esc(t("pivot_table"))}</span></button>
          <button class="rib-big" data-cmd="insert.table">${ic("table")}<span>${esc(t("table"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_tables"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="insert.chart_bar">${ic("chartBar")}<span>${esc(t("bar_chart"))}</span></button>
          <button class="rib-big" data-cmd="insert.chart_line">${ic("chartLine")}<span>${esc(t("line_chart"))}</span></button>
          <button class="rib-big" data-cmd="insert.chart_pie">${ic("chartPie")}<span>${esc(t("pie_chart"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_charts"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="insert.sparkline">${ic("sparkline")}<span>${esc(t("sparkline"))}</span></button>
          <button class="rib-big" data-cmd="insert.checkbox">${ic("checkbox")}<span>${esc(t("checkbox"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_micro"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-open-modal="link">${ic("link")}<span>${esc(t("link"))}</span></button>
          <button class="rib-big" data-open-modal="comment">${ic("comment")}<span>${esc(t("comment"))}</span></button>
          <button class="rib-big" data-open-modal="symbol">${ic("symbol")}<span>${esc(t("symbol"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_links_text"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="insert.sheet">${ic("plus")}<span>${esc(t("new_sheet"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_sheets"))}</div></div>`;
    }

    if (state.tab === "Draw") {
      const tools = [["select", "cursor", t("tool_select")], ["pen", "pen", t("tool_pen")], ["highlighter", "brush", t("tool_highlighter")]];
      const colors = ["#0F7643", "#2563EB", "#D97706", "#DC2626", "#7C3AED", "#191C1E"];
      return `
        <div class="rib-group"><div class="rib-group-body">
          ${tools.map(([id, icon, lbl]) => `<button class="rib-big ${s.drawTool === id ? "active" : ""}" data-cmd="draw.tool" data-arg-tool="${id}">${ic(icon)}<span>${esc(lbl)}</span></button>`).join("")}
        </div><div class="rib-group-foot">${esc(t("grp_tools"))}</div></div>
        <div class="rib-group"><div class="rib-group-body" style="align-items:center;gap:6px;padding-top:12px">
          ${colors.map((c) => `<button class="swatch" style="background:${c};${s.drawColor === c ? "outline:2px solid var(--accent);outline-offset:1px" : ""}" title="${c}" data-cmd="draw.color" data-arg-color="${c}"></button>`).join("")}
        </div><div class="rib-group-foot">${esc(t("grp_ink_color"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="draw.clear">${ic("trash")}<span>${esc(t("clear_ink"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_edit"))}</div></div>`;
    }

    if (state.tab === "Page Layout") {
      return `
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="page.orientation">${ic("pageLayout")}<span>${esc(s.settings.pageOrientation === "landscape" ? t("landscape") : t("portrait"))}</span></button>
          <div class="rib-col" style="justify-content:center;gap:4px">
            <select class="rib-select" id="rib-page-size">${["A4", "Letter", "Legal"].map((p) => `<option ${s.settings.pageSize === p ? "selected" : ""}>${p}</option>`).join("")}</select>
            <select class="rib-select" id="rib-page-margins">${["normal", "narrow", "wide"].map((m) => `<option value="${m}" ${s.settings.pageMargins === m ? "selected" : ""}>${esc(t("margins_lbl"))}: ${esc(t(`margin_${m}`))}</option>`).join("")}</select>
          </div>
          <button class="rib-big" data-cmd="page.print_area">${ic("table")}<span>${esc(t("print_area"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_page_setup"))}</div></div>
        <div class="rib-group"><div class="rib-group-body" style="align-items:center;gap:6px">
          <button class="rib-sm" data-cmd="page.scale" data-arg-value="${Math.max(50, s.settings.pageScale - 10)}">−10%</button>
          <b style="min-width:42px;text-align:center">${s.settings.pageScale}%</b>
          <button class="rib-sm" data-cmd="page.scale" data-arg-value="${Math.min(200, s.settings.pageScale + 10)}">+10%</button>
        </div><div class="rib-group-foot">${esc(t("grp_scale_fit"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-open-bs="print">${ic("print")}<span>${esc(t("print_preview"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_output"))}</div></div>`;
    }

    if (state.tab === "Formulas") {
      return `
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-open-modal="fn">${ic("fx")}<span>${brText(t("insert_fn"))}</span></button>
          <button class="rib-big" data-cmd="home.autosum" data-arg-func="SUM">${ic("sum")}<span>${esc(t("autosum"))}</span></button>
          <div class="rib-col">
            <button class="rib-sm" data-open-fn-cat="Financial">${esc(t("fn_financial"))}</button>
            <button class="rib-sm" data-open-fn-cat="Logical">${esc(t("fn_logical"))}</button>
            <button class="rib-sm" data-open-fn-cat="Lookup">${esc(t("fn_lookup"))}</button>
          </div>
          <div class="rib-col">
            <button class="rib-sm" data-open-fn-cat="Math">${esc(t("fn_math"))}</button>
            <button class="rib-sm" data-open-fn-cat="Stats">${esc(t("fn_stats"))}</button>
            <button class="rib-sm" data-open-fn-cat="Text">${esc(t("fn_text"))}</button>
          </div>
        </div><div class="rib-group-foot">${esc(t("grp_fn_lib", { n: s.fnCount }))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-open-modal="names">${ic("format")}<span>${brText(t("name_manager"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_defined_names"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <div class="rib-col">
            <button class="rib-sm" data-cmd="formulas.trace_precedents">${ic("chevR")} ${esc(t("trace_prec"))}</button>
            <button class="rib-sm" data-cmd="formulas.trace_dependents">${ic("chevL")} ${esc(t("trace_dep"))}</button>
            <button class="rib-sm" data-cmd="formulas.remove_arrows">${ic("x")} ${esc(t("remove_arrows"))}</button>
          </div>
          <button class="rib-big ${state.drawer === "xray" && state.xrayTab === "trace" ? "active" : ""}" data-open-xray="trace">${ic("xray")}<span>${brText(t("xray_dbg"))}</span></button>
          <button class="rib-big ${state.drawer === "xray" && state.xrayTab === "heatmap" ? "active" : ""}" data-cmd="formulas.heatmap">${ic("heatmap")}<span>${brText(t("recalc_heatmap"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_fn_audit"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="formulas.recalc">${ic("play")}<span>${brText(t("calc_now"))}</span></button>
          <button class="rib-big ${s.settings.showFormulas ? "active" : ""}" data-cmd="formulas.show_formulas">${ic("fx")}<span>${brText(t("show_formulas"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_calculation"))}</div></div>`;
    }

    if (state.tab === "Data") {
      return `
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="data.import_csv">${ic("download")}<span>${esc(t("from_csv"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_get_data"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="data.sort_asc">${ic("sortAsc")}<span>${esc(t("sort_az"))}</span></button>
          <button class="rib-big" data-cmd="data.sort_desc">${ic("sortDesc")}<span>${esc(t("sort_za"))}</span></button>
          <button class="rib-big ${s.filterRange ? "active" : ""}" data-cmd="data.filter_toggle">${ic("filter")}<span>${esc(t("filter"))}</span></button>
          <button class="rib-sm" style="align-self:center" data-cmd="data.filter_clear">${esc(t("clear"))}</button>
        </div><div class="rib-group-foot">${esc(t("grp_sort_filter"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="data.text_to_columns" data-open-modal="textcols">${ic("table")}<span>${brText(t("text_to_cols"))}</span></button>
          <button class="rib-big" data-cmd="data.dedupe">${ic("deleteRow")}<span>${brText(t("remove_dups"))}</span></button>
          <button class="rib-big" data-open-modal="dv_config">${ic("validation")}<span>${brText(t("dv_btn"))}</span></button>
          <button class="rib-big" data-open-modal="goalseek">${ic("goalSeek")}<span>${brText(t("goal_seek"))}</span></button>
          <button class="rib-big" data-cmd="data.subtotal">${ic("sum")}<span>${brText(t("subtotal"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_data_tools"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big ${s.pivot.open ? "active" : ""}" data-cmd="data.pivot_toggle">${ic("pivot")}<span>${esc(t("pivot_fields"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_analyze"))}</div></div>`;
    }

    if (state.tab === "Review") {
      return `
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big ${state.drawer === "pr" ? "active" : ""}" data-open-pr="1">${ic("prDiff")}<span>${brText(t("agent_pr_lbl", { n: prCount }))}</span></button>
          <div class="rib-pr-stack">
            <button class="btn-accent-sm" data-cmd="review.pr_accept_all">${ic("check")} ${esc(t("accept_change"))}</button>
            <button class="btn-danger-outline" data-cmd="review.pr_reject_all">${ic("x")} ${esc(t("reject_change"))}</button>
          </div>
        </div><div class="rib-group-foot">${esc(t("grp_agent_pr"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="review.risk_audit" data-open-xray="1">${ic("risk")}<span>${brText(t("risk_audit"))}</span></button>
          <button class="rib-big" data-open-bs="info">${ic("info")}<span>${brText(t("wb_stats"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_audit"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-open-modal="comment">${ic("comment")}<span>${brText(t("new_comment"))}</span></button>
          <button class="rib-big ${s.settings.showComments ? "active" : ""}" data-cmd="review.comments_toggle">${ic("comment")}<span>${brText(t("show_comments"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_comments"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big ${s.protected ? "active" : ""}" data-cmd="review.protect_toggle">${ic("protect")}<span>${brText(s.protected ? t("unprotect_sheet") : t("protect_sheet"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_protect"))}</div></div>`;
    }

    if (state.tab === "View") {
      return `
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big ${s.settings.viewMode === "normal" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="normal">${ic("normalView")}<span>${esc(t("view_normal"))}</span></button>
          <button class="rib-big ${s.settings.viewMode === "break" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="break">${ic("pageBreak")}<span>${esc(t("view_break"))}</span></button>
          <button class="rib-big ${s.settings.viewMode === "layout" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="layout">${ic("pageLayout")}<span>${esc(t("view_layout"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_wb_views"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <div class="rib-col" style="padding:2px 4px;gap:2px">
            <label class="rib-sm"><input type="checkbox" ${s.settings.showGridlines ? "checked" : ""} data-toggle-cmd="view.gridlines"> ${esc(t("gridlines"))}</label>
            <label class="rib-sm"><input type="checkbox" ${s.settings.showHeadings ? "checked" : ""} data-toggle-cmd="view.headings"> ${esc(t("headings"))}</label>
          </div>
          <div class="rib-col" style="padding:2px 4px;gap:2px">
            <label class="rib-sm"><input type="checkbox" ${s.settings.showFormulaBar ? "checked" : ""} data-toggle-cmd="view.formula_bar"> ${esc(t("formula_bar"))}</label>
            <label class="rib-sm"><input type="checkbox" ${s.settings.showRuler ? "checked" : ""} data-toggle-cmd="view.ruler"> ${esc(t("ruler"))}</label>
          </div>
        </div><div class="rib-group-foot">${esc(t("grp_show"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big ${(s.freezeRows > 0 || s.freezeCols > 0) ? "active" : ""}" data-open-freeze="1">${ic("freeze")}<span>${brText(t("freeze_panes"))} ▾</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_window"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="view.zoom" data-arg-value="100">${ic("search")}<span>100%</span></button>
          <button class="rib-big" data-cmd="view.theme">${ic(s.settings.theme === "dark" ? "sun" : "moon")}<span>${esc(t("theme"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_zoom_theme"))}</div></div>`;
    }

    if (state.tab === "Automate") {
      return `
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big ${s.settings.macroRecording ? "active" : ""}" data-cmd="automate.record_toggle">${ic("rec")}<span>${brText(s.settings.macroRecording ? t("stop_steps") : t("rec_steps"))}</span></button>
          <button class="rib-big" data-cmd="automate.replay">${ic("play")}<span>${brText(t("replay", { n: s.settings.recordedSteps.length }))}</span></button>
          <button class="rib-big" data-cmd="automate.clear">${ic("trash")}<span>${esc(t("clear"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_macro_rec"))}</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-open-pr="1">${ic("prDiff")}<span>${brText(t("agent_branches"))}</span></button>
          <button class="rib-big" data-cmd="review.pr_create_demo">${ic("plus")}<span>${brText(t("load_demo_pr"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_agent_sandbox"))}</div></div>`;
    }

    if (state.tab === "Help") {
      return `
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-open-modal="help">${ic("info")}<span>${brText(t("shortcuts_about"))}</span></button>
          <button class="rib-big" data-open-modal="palette">${ic("search")}<span>${brText(t("cmd_search"))}</span></button>
          <button class="rib-big" data-open-modal="fn">${ic("fx")}<span>${brText(t("fn_docs"))}</span></button>
        </div><div class="rib-group-foot">${esc(t("grp_help"))}</div></div>`;
    }

    // Default: Home (classic 7-group order matching Stitch screen)
    return `
      <div class="rib-group"><div class="rib-group-body">
        <div class="paste-split-big">
          <button class="ps-main" data-cmd="home.paste">${ic("paste")}<span>${esc(t("paste"))}</span></button>
          <button class="ps-caret" data-open-paste="1" aria-label="${esc(t("paste_special"))}">▾</button>
        </div>
        <div class="rib-col">
          <button class="rib-sm" data-cmd="home.cut">${ic("cut")} ${esc(t("cut"))}</button>
          <button class="rib-sm" data-cmd="home.copy">${ic("copy")} ${esc(t("copy"))}</button>
          <button class="rib-sm ${s.formatPainterActive ? "active" : ""}" data-cmd="home.format_painter">${ic("brush")} ${esc(t("format_painter"))}</button>
        </div>
      </div><div class="rib-group-foot">${esc(t("grp_clipboard"))}<button class="rib-launcher" title="${esc(t("paste_special"))}" data-open-modal="paste_special">↘</button></div></div>

      <div class="rib-group"><div class="rib-group-body">
        <div class="rib-col">
          <div class="rib-row">
            <select class="rib-select" id="rib-font-fam" style="width:94px">${["Inter", "Segoe UI", "Calibri", "Arial", "Consolas"].map((f) => `<option ${(ac.fontFamily || s.settings.defaultFont || "Inter") === f ? "selected" : ""}>${f}</option>`).join("")}</select>
            <select class="rib-select" id="rib-font-sz" style="width:44px">${[9, 10, 11, 12, 13, 14, 16, 18, 20, 24].map((z) => `<option value="${z}" ${(ac.fontSize || s.settings.defaultFontSize || 11) === z ? "selected" : ""}>${z}</option>`).join("")}</select>
            <button class="rib-ico" title="${esc(t("font_inc_tip"))}" data-cmd="home.font_inc"><b>A⁺</b></button>
            <button class="rib-ico" title="${esc(t("font_dec_tip"))}" data-cmd="home.font_dec"><b>A⁻</b></button>
          </div>
          <div class="rib-row">
            <button class="rib-ico ${ac.bold ? "active" : ""}" title="${esc(t("bold_tip"))}" data-cmd="home.bold"><b>B</b></button>
            <button class="rib-ico ${ac.italic ? "active" : ""}" title="${esc(t("italic_tip"))}" data-cmd="home.italic"><i>I</i></button>
            <button class="rib-ico ${ac.underline ? "active" : ""}" title="${esc(t("underline_tip"))}" data-cmd="home.underline"><u>U</u></button>
            <button class="rib-ico ${ac.strikethrough ? "active" : ""}" title="${esc(t("strike_tip"))}" data-cmd="home.strike"><s>S</s></button>
            <div class="rib-sep-v"></div>
            <div class="rib-split ${state.borderDrawMode ? "active" : ""}" title="${esc(t("borders_tip"))}">
              <button class="rib-split-main" data-cmd="home.border" data-arg-style="${esc(state.lastBorderStyle)}" data-arg-line-style="${esc(state.borderLineStyle)}" data-arg-color="${esc(state.borderLineColor)}"><span class="border-glyph ${BORDER_GLYPH_MAP[state.lastBorderStyle] || "g-all"}" style="width:12px;height:12px"></span></button>
              <button class="rib-split-caret" data-open-border="1" aria-label="${esc(t("borders_tip"))}">▾</button>
            </div>
            <div class="rib-split" title="${esc(t("fill_tip"))}">
              <button class="rib-split-main" data-cmd="home.bg_color" data-arg-color="${esc(state.lastBgColor)}">${ic("fill")}<span class="color-bar" style="background:${esc(state.lastBgColor)}"></span></button>
              <button class="rib-split-caret" data-open-color="bg" aria-label="${esc(t("fill_tip"))}">▾</button>
            </div>
            <div class="rib-split" title="${esc(t("fg_tip"))}">
              <button class="rib-split-main" data-cmd="home.fg_color" data-arg-color="${esc(state.lastFgColor)}"><b style="font-size:12px">A</b><span class="color-bar" style="background:${esc(state.lastFgColor)}"></span></button>
              <button class="rib-split-caret" data-open-color="fg" aria-label="${esc(t("fg_tip"))}">▾</button>
            </div>
          </div>
        </div>
      </div><div class="rib-group-foot">${esc(t("grp_font"))}<button class="rib-launcher" title="${esc(t("mod_fmt_title"))} — ${esc(t("mod_fmt_font"))}" data-open-fmt="Font">↘</button></div></div>

      <div class="rib-group"><div class="rib-group-body">
        <div class="rib-col">
          <div class="rib-row">
            <button class="rib-ico ${ac.vAlign === "top" ? "active" : ""}" title="${esc(t("align_top"))}" data-cmd="home.align_v" data-arg-value="top">${ic("alignTop")}</button>
            <button class="rib-ico ${ac.vAlign === "middle" ? "active" : ""}" title="${esc(t("align_mid"))}" data-cmd="home.align_v" data-arg-value="middle">${ic("alignMid")}</button>
            <button class="rib-ico ${ac.vAlign === "bottom" ? "active" : ""}" title="${esc(t("align_bot"))}" data-cmd="home.align_v" data-arg-value="bottom">${ic("alignBot")}</button>
            <div class="rib-sep-v"></div>
            <button class="rib-sm ${ac.wrap ? "active" : ""}" data-cmd="home.wrap">${ic("wrap")} ${esc(t("wrap_text"))}</button>
          </div>
          <div class="rib-row">
            <button class="rib-ico ${ac.hAlign === "left" ? "active" : ""}" title="${esc(t("align_left"))}" data-cmd="home.align_h" data-arg-value="left">${ic("alignL")}</button>
            <button class="rib-ico ${ac.hAlign === "center" ? "active" : ""}" title="${esc(t("align_center"))}" data-cmd="home.align_h" data-arg-value="center">${ic("alignC")}</button>
            <button class="rib-ico ${ac.hAlign === "right" ? "active" : ""}" title="${esc(t("align_right"))}" data-cmd="home.align_h" data-arg-value="right">${ic("alignR")}</button>
            <div class="rib-sep-v"></div>
            <div class="rib-split ${isCellInMerge(s, s.activeRow, s.activeCol) ? "active" : ""}">
              <button class="rib-split-main ${isCellInMerge(s, s.activeRow, s.activeCol) ? "active" : ""}" style="padding:0 5px" data-cmd="home.merge" data-arg-mode="${esc(state.lastMergeMode)}">${ic("merge")}<span>${esc(t("merge_center"))}</span></button>
              <button class="rib-split-caret" data-open-merge="1" aria-label="${esc(t("merge_center"))}">▾</button>
            </div>
          </div>
        </div>
      </div><div class="rib-group-foot">${esc(t("grp_alignment"))}<button class="rib-launcher" title="${esc(t("mod_fmt_title"))} — ${esc(t("mod_fmt_align"))}" data-open-fmt="Alignment">↘</button></div></div>

      <div class="rib-group"><div class="rib-group-body">
        <div class="rib-col">
          <div class="rib-row">
            <button class="numfmt-trigger" id="rib-num-fmt-btn" data-open-numfmt="1">
              <span>${esc(numFmtLabel(ac.numFmt || "general"))}</span><span style="font-size:8px;color:var(--text-muted)">▾</span>
            </button>
          </div>
          <div class="rib-row">
            <button class="rib-ico" title="${esc(t("currency_tip"))}" data-cmd="home.currency"><b>$</b></button>
            <button class="rib-ico" title="${esc(t("percent_tip"))}" data-cmd="home.percent"><b>%</b></button>
            <button class="rib-ico" title="${esc(t("comma_tip"))}" data-cmd="home.comma"><b>,</b></button>
            <button class="rib-sm" title="${esc(t("dec_inc_tip"))}" data-cmd="home.dec_inc">.00</button>
            <button class="rib-sm" title="${esc(t("dec_dec_tip"))}" data-cmd="home.dec_dec">.0</button>
          </div>
        </div>
      </div><div class="rib-group-foot">${esc(t("grp_number"))}<button class="rib-launcher" title="${esc(t("mod_fmt_title"))} — ${esc(t("mod_fmt_number"))}" data-open-fmt="Number">↘</button></div></div>

      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-open-modal="condfmt">${ic("condFmt")}<span>${brText(t("cond_fmt"))}</span></button>
        <button class="rib-big" data-cmd="home.format_table">${ic("table")}<span>${brText(t("format_table"))}</span></button>
        <button class="rib-big" data-cmd="home.cell_style" data-arg-style="good">${ic("styles")}<span>${brText(t("cell_styles"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_styles"))}</div></div>

      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-cmd="home.insert_row">${ic("insertRow")}<span>${esc(t("insert"))}</span></button>
        <button class="rib-big" data-cmd="home.delete_row">${ic("deleteRow")}<span>${esc(t("delete"))}</span></button>
        <button class="rib-big" data-open-fmt="Number">${ic("format")}<span>${esc(t("format"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_cells"))}</div></div>

      <div class="rib-group"><div class="rib-group-body">
        <div class="rib-col">
          <button class="rib-sm" data-cmd="home.autosum" data-arg-func="SUM">${ic("sum")} ${esc(t("autosum"))}</button>
          <button class="rib-sm" data-cmd="home.fill_down">↓ ${esc(t("fill_down"))}</button>
          <button class="rib-sm" data-cmd="home.clear_contents">${ic("x")} ${esc(t("clear"))}</button>
        </div>
        <button class="rib-big ${s.filterRange ? "active" : ""}" data-cmd="data.filter_toggle">${ic("filter")}<span>${brText(t("sort_filter"))}</span></button>
        <button class="rib-big" data-open-modal="find">${ic("search")}<span>${brText(t("find_select"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_editing"))}</div></div>`;
  }

  function accountingBorderRole(r, cell, rowSubtotal) {
    if (!cell || !cell.border || cell.border === "none") return "";
    if (cell.border === "top_bottom") return rowSubtotal ? "subtotal" : "total";
    if (cell.border === "bottom" && r === 0) return "header";
    return "";
  }

  function borderEdgeWeight(edge) {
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

  function borderEdgeMetrics(edge) {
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

  function borderEdgeToCss(edge) {
    const m = borderEdgeMetrics(edge);
    if (!m) return "";
    return `${m.w}px ${m.line} ${m.color}`;
  }

  function pickStrongerEdge(a, b) {
    if (!a) return b || null;
    if (!b) return a;
    return borderEdgeWeight(b) > borderEdgeWeight(a) ? b : a;
  }

  function parseBorderFull(key) {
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

  function borderSpecForCell(r, cell, rowSubtotal) {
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

  function diagBorderSvgHtml(spec) {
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

  // Strict allow-list for CSS color values interpolated into style attributes.
  function safeCssColor(value) {
    const s = String(value == null ? "" : value).trim();
    if (!s) return "";
    const ok = /^(?:#(?:[0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})|rgba?\(\s*\d{1,3}%?\s*,\s*\d{1,3}%?\s*,\s*\d{1,3}%?\s*(?:,\s*(?:0|1|0?\.\d+)\s*)?\)|hsla?\(\s*\d{1,3}(?:deg)?\s*,\s*\d{1,3}%\s*,\s*\d{1,3}%\s*(?:,\s*(?:0|1|0?\.\d+)\s*)?\)|[a-zA-Z]{3,20})$/.test(s);
    return ok ? s : "";
  }

  // Font family names are single-quoted in CSS, so reject quote/escape/declaration delimiters.
  function safeCssFontFamily(value) {
    const s = String(value == null ? "" : value).trim();
    if (!s || s.length > 128) return "";
    if (/["'`\\;{}<>()\r\n]/.test(s)) return "";
    return s;
  }

  function buildRowMetrics(s, hiddenRows, numRows, scale) {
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

  function computeColWindow(scrollLeft, viewW, colLeft, colWArr, numCols, freezeCols, overscanCols) {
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

  function buildGridColgroupHtml(showHeadings, freezeCols, colWArr, cStart, cEnd, leftSpacerW, rightSpacerW, hiddenCols) {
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

  function buildGridTheadHtml(s, freezeCols, colWArr, cStart, cEnd, leftSpacerW, rightSpacerW, hiddenCols) {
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

  function buildRulerTicksHtml(s, totalTableW, rowMetrics, scale, scrollLeft, scrollTop, viewW, viewH) {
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

  function buildGridRowsHtml(s, map, hiddenRows, hiddenCols, numRows, numCols, rStart, rEnd, cStart, cEnd, freezeCols, colWArr, leftSpacerW, rightSpacerW, scale, rowMetrics, hlRanges) {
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

  function renderGrid() {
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

  function renderModal() {
    if (!state.modal) return "";
    const s = state.snap;
    const ac = activeCell() || {};
    if (state.modal === "format") {
      if (!state.fmtDraft) initFmtDraft();
      const d = state.fmtDraft;
      const tabs = [["Number", t("mod_fmt_number")], ["Alignment", t("mod_fmt_align")], ["Font", t("mod_fmt_font")], ["Border", t("mod_fmt_border")], ["Fill", t("mod_fmt_fill")], ["Protection", t("mod_fmt_prot")]];
      const cats = Object.keys(FMT_PRESETS);
      const presets = FMT_PRESETS[d.numCat] || ["general"];
      const { hasNum, num, raw } = activeNumericValue();
      const liveSample = formatLiveSample(hasNum ? num : NaN, raw, d.customFmt || d.numFmt || "general");
      const fontSampleDeco = [d.underlineStyle && d.underlineStyle !== "none" ? "underline" : "", d.strikethrough ? "line-through" : ""].filter(Boolean).join(" ") || "none";
      const fontSampleStyle = `font-family:'${esc(safeCssFontFamily(d.fontFamily) || "Inter")}',var(--font-ui);font-size:${Math.min(28, d.fontSize || 11)}px;font-weight:${d.fontStyle === "bold" || d.fontStyle === "bold_italic" ? 700 : 400};font-style:${d.fontStyle === "italic" || d.fontStyle === "bold_italic" ? "italic" : "normal"};text-decoration:${fontSampleDeco};color:${esc(safeCssColor(d.fgColor) || "var(--text)")};${d.superscript ? "vertical-align:super;font-size:0.75em;" : ""}${d.subscript ? "vertical-align:sub;font-size:0.75em;" : ""}`;
      const fillPreviewBg = safeCssColor(d.bgColor) || "var(--grid-bg)";
      const fmtCatLabel = (c) => {
        const keyMap = { General: "fmt_general", Number: "fmt_number", Currency: "fmt_currency", Accounting: "fmt_accounting", Date: "fmt_date", Time: "fmt_time", Percentage: "fmt_percent", Fraction: "fmt_fraction", Scientific: "fmt_scientific", Text: "fmt_text", Special: "fmt_special", Custom: "fmt_custom" };
        return t(keyMap[c] || "fmt_general");
      };
      const edgeActive = (k) => !!(d.borderEdges && d.borderEdges[k]);
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card fmt-modal-card">
        <div class="modal-head"><span>${ic("format")} ${esc(t("mod_fmt_title"))} <span class="badge-pill gray" style="margin-left:6px">${esc(s.selRange || s.activeAddr)}</span></span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body">
          <div class="modal-tabs">${tabs.map(([id, lbl]) => `<button class="modal-tab ${state.fmtTab === id ? "active" : ""}" data-fmt-tab="${id}">${esc(lbl)}</button>`).join("")}</div>
          ${state.fmtTab === "Number" ? `
            <div style="display:grid;grid-template-columns:150px 1fr;gap:14px">
              <div style="border:1px solid var(--ribbon-border);border-radius:6px;padding:4px;max-height:260px;overflow:auto">${cats.map((c) => `<button class="list-row-btn ${d.numCat === c ? "active" : ""}" data-fmt-cat="${c}">${esc(fmtCatLabel(c))}</button>`).join("")}</div>
              <div>
                <div class="sample-box"><div><div style="font-size:10px;color:var(--text-muted)">${esc(t("mod_sample_prev"))}</div><div class="sample-pos">${esc(liveSample)}</div></div><div style="text-align:right"><div style="font-size:10px;color:var(--text-muted)">${esc(t("mod_neg_val"))}</div><div class="sample-neg">-230</div></div></div>
                <label style="font-size:11px;font-weight:600">${esc(t("mod_type"))}<input class="field-input" id="fmt-custom" value="${esc(d.customFmt)}" style="margin-top:4px;font-family:var(--font-mono)"></label>
                <div style="border:1px solid var(--ribbon-border);border-radius:6px;margin-top:8px;padding:4px;max-height:130px;overflow:auto">
                  ${presets.map((p) => `<button class="list-row-btn ${d.customFmt === p ? "active" : ""}" data-fmt-preset="${esc(p)}" style="font-family:var(--font-mono)">${esc(p)}</button>`).join("")}
                </div>
              </div>
            </div>` : state.fmtTab === "Alignment" ? `
            <div style="display:grid;grid-template-columns:1fr 176px;gap:14px;align-items:start">
              <div style="display:flex;flex-direction:column;gap:10px">
                <div style="display:grid;grid-template-columns:1fr 82px;gap:8px">
                  <label style="font-size:11px;font-weight:600">${esc(t("mod_halign"))}<select class="field-input" id="fmt-halign" style="margin-top:3px">${[["auto", "al_general"], ["left", "al_left"], ["center", "al_center"], ["right", "al_right"], ["fill", "al_fill"], ["justify", "al_justify"], ["distributed", "al_distributed"]].map(([v, lk]) => `<option value="${v}" ${d.hAlign === v ? "selected" : ""}>${esc(t(lk))}</option>`).join("")}</select></label>
                  <label style="font-size:11px;font-weight:600">${esc(t("fmt_indent"))}<input class="field-input" type="number" min="0" max="15" id="fmt-indent" value="${d.indent}" style="margin-top:3px"></label>
                </div>
                <label style="font-size:11px;font-weight:600">${esc(t("mod_valign"))}<select class="field-input" id="fmt-valign" style="margin-top:3px">${[["top", "al_top"], ["middle", "al_center"], ["bottom", "al_bottom"], ["justify", "al_justify"], ["distributed", "al_distributed"]].map(([v, lk]) => `<option value="${v}" ${d.vAlign === v ? "selected" : ""}>${esc(t(lk))}</option>`).join("")}</select></label>
                <div style="display:flex;flex-direction:column;gap:5px;padding-top:2px">
                  <label class="ps-radio-lbl"><input type="checkbox" id="fmt-wrap" ${d.wrap ? "checked" : ""}> ${esc(t("wrap_text"))}</label>
                  <label class="ps-radio-lbl"><input type="checkbox" id="fmt-shrink" ${d.shrinkToFit ? "checked" : ""}> ${esc(t("fmt_shrink"))}</label>
                  <label class="ps-radio-lbl"><input type="checkbox" id="fmt-merge" ${d.mergeCells ? "checked" : ""}> ${esc(t("fmt_merge_cells"))}</label>
                </div>
                <label style="font-size:11px;font-weight:600">${esc(t("fmt_text_dir"))}<select class="field-input" id="fmt-dir" style="margin-top:3px">${[["context", "dir_context"], ["ltr", "dir_ltr"], ["rtl", "dir_rtl"]].map(([v, lk]) => `<option value="${v}" ${d.readingOrder === v ? "selected" : ""}>${esc(t(lk))}</option>`).join("")}</select></label>
              </div>
              <div class="fmt-dial-wrap">
                <div style="font-size:11px;font-weight:700">${esc(t("fmt_orientation"))}</div>
                ${buildOrientationDialSvg(d.textRotation)}
                <div style="display:flex;align-items:center;gap:6px">
                  <input class="field-input" type="number" min="-90" max="90" id="fmt-rot-deg" value="${d.textRotation}" style="width:64px;text-align:center">
                  <span style="font-size:11px;color:var(--text-muted)">${esc(t("fmt_degrees"))}</span>
                </div>
              </div>
            </div>` : state.fmtTab === "Font" ? `
            <div style="display:grid;grid-template-columns:1.2fr 1fr 78px;gap:10px">
              <div>
                <div style="font-size:11px;font-weight:600;margin-bottom:3px">${esc(t("mod_font_fam"))}</div>
                <div class="fmt-font-list">${["Inter", "Segoe UI", "Calibri", "Arial", "Consolas", "Georgia", "Times New Roman", "Verdana"].map((f) => `<button class="fmt-opt-row ${d.fontFamily === f ? "active" : ""}" data-fmt-font="${f}" style="font-family:'${f}'">${f}</button>`).join("")}</div>
              </div>
              <div>
                <div style="font-size:11px;font-weight:600;margin-bottom:3px">${esc(t("fmt_font_style"))}</div>
                <div class="fmt-font-list">${[["regular", "fstyle_regular"], ["italic", "fstyle_italic"], ["bold", "fstyle_bold"], ["bold_italic", "fstyle_bold_italic"]].map(([v, lk]) => `<button class="fmt-opt-row ${d.fontStyle === v ? "active" : ""}" data-fmt-fstyle="${v}">${esc(t(lk))}</button>`).join("")}</div>
              </div>
              <div>
                <div style="font-size:11px;font-weight:600;margin-bottom:3px">${esc(t("opt_font_size"))}</div>
                <div class="fmt-font-list">${[8, 9, 10, 11, 12, 14, 16, 18, 20, 22, 24, 28, 36].map((z) => `<button class="fmt-opt-row ${d.fontSize === z ? "active" : ""}" data-fmt-fsize="${z}">${z}</button>`).join("")}</div>
              </div>
            </div>
            <div style="display:grid;grid-template-columns:1fr 1fr;gap:14px;margin-top:10px">
              <div style="display:flex;flex-direction:column;gap:8px">
                <label style="font-size:11px;font-weight:600">${esc(t("mod_under"))}<select class="field-input" id="fmt-under-style" style="margin-top:3px">${[["none", "ul_none"], ["single", "ul_single"], ["double", "ul_double"], ["single_accounting", "ul_single_acc"], ["double_accounting", "ul_double_acc"]].map(([v, lk]) => `<option value="${v}" ${d.underlineStyle === v ? "selected" : ""}>${esc(t(lk))}</option>`).join("")}</select></label>
                <div style="font-size:11px;font-weight:600">${esc(t("fmt_effects"))}</div>
                <label class="ps-radio-lbl"><input type="checkbox" id="fmt-strike" ${d.strikethrough ? "checked" : ""}> ${esc(t("mod_strike"))}</label>
                <label class="ps-radio-lbl"><input type="checkbox" id="fmt-super" ${d.superscript ? "checked" : ""}> ${esc(t("fmt_superscript"))}</label>
                <label class="ps-radio-lbl"><input type="checkbox" id="fmt-sub" ${d.subscript ? "checked" : ""}> ${esc(t("fmt_subscript"))}</label>
                <div class="fmt-sample-box" style="margin-top:4px;margin-bottom:0"><span style="${fontSampleStyle}">${esc(s.activeDisplay || "AaBbCcYyZz")}</span></div>
              </div>
              <div>
                <div style="font-size:11px;font-weight:600;margin-bottom:4px">${esc(t("fg_tip"))}</div>
                ${renderColorPaletteHtml({ kind: "fg", inline: true, selectedColor: d.fgColor })}
              </div>
            </div>` : state.fmtTab === "Border" ? `
            <div class="fmt-border-layout">
              <div>
                <div style="font-size:11px;font-weight:600;margin-bottom:4px">${esc(t("border_line_style"))}</div>
                <div style="max-height:175px;overflow:auto;border:1px solid var(--ribbon-border);border-radius:6px;padding:3px;background:var(--grid-bg)">${renderLineStyleListHtml(false)}</div>
                <div style="font-size:11px;font-weight:600;margin:8px 0 4px 0">${esc(t("border_line_color"))}</div>
                ${renderColorPaletteHtml({ kind: "border", inline: true, selectedColor: state.borderLineColor })}
              </div>
              <div>
                <div style="font-size:11px;font-weight:600;margin-bottom:4px">${esc(t("fmt_presets"))}</div>
                <div class="fmt-border-presets">
                  <button class="fmt-border-preset-btn" data-fmt-bpreset="none">${esc(t("border_none"))}</button>
                  <button class="fmt-border-preset-btn" data-fmt-bpreset="outline">${esc(t("fmt_outline"))}</button>
                  <button class="fmt-border-preset-btn" data-fmt-bpreset="inside">${esc(t("fmt_inside"))}</button>
                </div>
                <div style="font-size:11px;font-weight:600;margin-bottom:4px">${esc(t("fmt_border_preview"))}</div>
                <div class="fmt-border-stage">
                  ${buildBorderPreviewSvg(d.borderEdges)}
                  <button class="fmt-edge-btn ${edgeActive("t") ? "active" : ""}" style="left:6px;top:24px" data-fmt-edge="t" title="${esc(t("border_top"))}">▔</button>
                  <button class="fmt-edge-btn ${edgeActive("mh") ? "active" : ""}" style="left:6px;top:76px" data-fmt-edge="mh" title="${esc(t("border_inside_h"))}">―</button>
                  <button class="fmt-edge-btn ${edgeActive("b") ? "active" : ""}" style="left:6px;top:128px" data-fmt-edge="b" title="${esc(t("border_bottom"))}">▁</button>
                  <button class="fmt-edge-btn ${edgeActive("l") ? "active" : ""}" style="left:36px;top:148px" data-fmt-edge="l" title="${esc(t("border_left"))}">▏</button>
                  <button class="fmt-edge-btn ${edgeActive("mv") ? "active" : ""}" style="left:92px;top:148px" data-fmt-edge="mv" title="${esc(t("border_inside_v"))}">│</button>
                  <button class="fmt-edge-btn ${edgeActive("r") ? "active" : ""}" style="left:148px;top:148px" data-fmt-edge="r" title="${esc(t("border_right"))}">▕</button>
                  <button class="fmt-edge-btn ${edgeActive("dd") ? "active" : ""}" style="right:6px;top:128px" data-fmt-edge="dd" title="${esc(t("border_diag_down"))}">╲</button>
                  <button class="fmt-edge-btn ${edgeActive("du") ? "active" : ""}" style="right:6px;top:24px" data-fmt-edge="du" title="${esc(t("border_diag_up"))}">╱</button>
                </div>
                <div style="font-size:10px;color:var(--text-muted);text-align:center;margin-top:6px">${esc(t("fmt_border_hint"))}</div>
              </div>
            </div>` : state.fmtTab === "Fill" ? `
            <div style="display:grid;grid-template-columns:1fr 1fr;gap:14px">
              <div>
                <div style="font-size:11px;font-weight:600;margin-bottom:4px">${esc(t("fmt_bg_color"))}</div>
                ${renderColorPaletteHtml({ kind: "bg", inline: true, selectedColor: d.bgColor })}
              </div>
              <div style="display:flex;flex-direction:column;gap:8px">
                <label style="font-size:11px;font-weight:600">${esc(t("fmt_pattern_style"))}<select class="field-input" id="fmt-pattern-type" style="margin-top:3px">${PATTERN_STYLES.map(([v, lk]) => `<option value="${v}" ${d.patternType === v ? "selected" : ""}>${esc(t(lk))}</option>`).join("")}</select></label>
                <label style="font-size:11px;font-weight:600">${esc(t("fmt_pattern_color"))}<div style="display:flex;align-items:center;gap:8px;margin-top:3px"><input type="color" id="fmt-pattern-color" value="${esc(/^#[0-9a-fA-F]{6}$/.test(d.patternColor) ? d.patternColor : "#94A3B8")}" style="width:42px;height:26px;border:1px solid var(--input-border);border-radius:4px;padding:1px;background:var(--grid-bg)"><span style="font-family:var(--font-mono);font-size:11px">${esc(d.patternColor || "#94A3B8")}</span></div></label>
                <div style="font-size:11px;font-weight:600">${esc(t("mod_sample_prev"))}</div>
                <div class="fmt-fill-preview" style="background:${esc(fillPreviewBg)}"><svg class="fmt-pattern-swatch" id="fmt-pattern-svg">${buildPatternDefSvg("fmtPatPreview", d.patternType, d.patternColor, d.bgColor)}</svg></div>
              </div>
            </div>` : `
            <div style="display:flex;flex-direction:column;gap:10px;padding:6px 0">
              <label class="ps-radio-lbl"><input type="checkbox" id="fmt-locked" ${d.locked ? "checked" : ""}> <span><b>${esc(t("fmt_locked"))}</b></span></label>
              <label class="ps-radio-lbl"><input type="checkbox" id="fmt-hidden-fn" ${d.hiddenFormula ? "checked" : ""}> <span><b>${esc(t("fmt_hidden_fn"))}</b></span></label>
              <div style="font-size:11px;color:var(--text-muted);background:var(--header-bg);padding:8px 10px;border-radius:6px;border:1px solid var(--ribbon-border)">${esc(t("fmt_prot_note"))}</div>
              <div class="ctx-sep"></div>
              <label class="ps-radio-lbl"><input type="checkbox" ${s.protected ? "checked" : ""} data-toggle-cmd="review.protect_toggle"> ${esc(t("mod_protect_lbl", { s: s.activeSheet }))}</label>
            </div>`}
        </div>
        <div class="modal-foot"><button class="btn-secondary" data-close-modal="1">${esc(t("opt_cancel"))}</button><button class="btn-primary" id="btn-apply-fmt">${esc(t("opt_ok"))}</button></div>
      </div></div>`;
    }

    if (state.modal === "fn") {
      const cats = ["All", "Recommended", "Financial", "Logical", "Lookup", "Math", "Stats", "Text", "Date", "Engineering"];
      const sel = state.fnResults.find((f) => f.name === state.fnSelected) || state.fnResults[0];
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card wide">
        <div class="modal-head"><span>${ic("fx")} ${esc(t("mod_fn_title"))} <span class="badge-pill gray" style="margin-left:6px">${esc(t("mod_fn_count", { n: s.fnCount }))}</span></span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body">
          <input class="field-input" id="fn-search-inp" placeholder="${esc(t("mod_fn_search"))}" value="${esc(state.fnQuery)}">
          <div class="chip-row">${cats.map((c) => `<button class="chip ${state.fnCat === c ? "active" : ""}" data-fn-cat="${c}">${c}</button>`).join("")}</div>
          <div class="fn-list">${state.fnResults.map((f) => `<button class="fn-item ${sel && sel.name === f.name ? "active" : ""}" data-fn-pick="${esc(f.name)}"><b>${esc(f.name)}</b><span style="color:var(--text-muted);font-size:11px;text-align:right">${esc(f.category)} · ${esc(f.description.slice(0, 56))}</span></button>`).join("") || `<div style="padding:12px;color:var(--text-muted)">${esc(t("mod_fn_none"))}</div>`}</div>
          ${sel ? `<div class="fn-doc-box"><div class="fn-sig">${esc(sel.signature)}</div><div style="font-size:11.5px;margin-top:4px">${esc(sel.description)}</div></div>` : ""}
        </div>
        <div class="modal-foot"><button class="btn-secondary" data-close-modal="1">${esc(t("opt_cancel"))}</button><button class="btn-primary" id="btn-insert-fn" ${sel ? "" : "disabled"}>${esc(t("mod_insert_btn"))}</button></div>
      </div></div>`;
    }

    if (state.modal === "palette") {
      const q = state.paletteQuery.toLowerCase();
      const list = state.commands.filter((c) => !q || c.label.toLowerCase().includes(q) || c.id.toLowerCase().includes(q)).slice(0, 30);
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card">
        <div class="modal-head"><span>${ic("search")} ${esc(t("mod_pal_title"))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body">
          <input class="field-input" id="pal-inp" placeholder="${esc(t("mod_pal_ph"))}" value="${esc(state.paletteQuery)}" autofocus>
          <div class="fn-list" style="margin-top:10px;max-height:300px">
            ${list.map((c) => `<button class="fn-item" data-pal-cmd="${esc(c.id)}"><span><b>${esc(c.label)}</b> <span style="color:var(--text-muted);font-size:10.5px">${esc(c.tab)}</span></span><span style="color:var(--text-muted);font-size:10.5px">${esc(c.shortcut)}</span></button>`).join("")}
          </div>
        </div>
      </div></div>`;
    }

    if (state.modal === "find") {
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card">
        <div class="modal-head"><span>${ic("search")} ${esc(t("mod_find_title"))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body" style="display:flex;flex-direction:column;gap:8px">
          <input class="field-input" id="find-inp" placeholder="${esc(t("mod_find_ph"))}" value="${esc(state.findQuery)}">
          <input class="field-input" id="repl-inp" placeholder="${esc(t("mod_repl_ph"))}">
          <div style="display:flex;gap:6px">
            <button class="btn-secondary" id="btn-find-go">${esc(t("mod_find_all"))}</button>
            <button class="btn-secondary" id="btn-repl-one">${esc(t("mod_replace"))}</button>
            <button class="btn-primary" id="btn-repl-all">${esc(t("mod_replace_all"))}</button>
          </div>
          <div class="fn-list" style="max-height:180px">
            ${state.findMatches.map((m) => `<button class="fn-item" data-jump-cell="${esc(m.sheet)}!${esc(m.addr)}"><b>${esc(m.sheet)}!${esc(m.addr)}</b><span style="color:var(--text-muted)">${esc(m.display)}</span></button>`).join("") || `<div style="padding:10px;color:var(--text-muted)">${esc(t("mod_find_empty"))}</div>`}
          </div>
        </div>
      </div></div>`;
    }

    if (state.modal === "comment") {
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:420px">
        <div class="modal-head"><span>${ic("comment")} ${esc(t("mod_comment_title", { a: s.activeAddr }))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body"><textarea class="field-input" id="comment-txt" style="height:90px;padding:8px;resize:vertical" placeholder="${esc(t("mod_comment_ph"))}">${esc(ac.comment || "")}</textarea></div>
        <div class="modal-foot">
          ${ac.comment ? `<button class="btn-danger-outline" data-cmd="review.comment_delete" data-close-modal="1">${esc(t("delete"))}</button>` : ""}
          <button class="btn-secondary" data-close-modal="1">${esc(t("opt_cancel"))}</button>
          <button class="btn-primary" id="btn-save-comment">${esc(t("mod_save"))}</button>
        </div>
      </div></div>`;
    }

    if (state.modal === "link") {
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:420px">
        <div class="modal-head"><span>${ic("link")} ${esc(t("mod_link_title"))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body" style="display:flex;flex-direction:column;gap:8px">
          <label>${esc(t("mod_link_text"))}<input class="field-input" id="link-text" value="${esc(ac.raw || "")}" placeholder="ClearGrid Docs"></label>
          <label>${esc(t("mod_link_url"))}<input class="field-input" id="link-url" value="${esc(ac.hyperlink || "https://")}" placeholder="https://example.com"></label>
        </div>
        <div class="modal-foot"><button class="btn-secondary" data-close-modal="1">${esc(t("opt_cancel"))}</button><button class="btn-primary" id="btn-save-link">${esc(t("mod_insert_btn"))}</button></div>
      </div></div>`;
    }

    if (state.modal === "symbol") {
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:420px">
        <div class="modal-head"><span>${ic("symbol")} ${esc(t("mod_sym_title"))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body"><div class="sym-grid">${SYMBOLS.map((sym) => `<button class="sym-btn" data-cmd="insert.symbol" data-arg-symbol="${esc(sym)}" data-close-modal="1">${esc(sym)}</button>`).join("")}</div></div>
      </div></div>`;
    }

    if (state.modal === "condfmt") {
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:440px">
        <div class="modal-head"><span>${ic("condFmt")} ${esc(t("mod_cf_title", { r: s.selRange }))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body" style="display:flex;flex-direction:column;gap:6px">
          <button class="list-row-btn" data-cmd="home.cond_fmt_add" data-arg-preset="data_bar_blue" data-close-modal="1"><span>${esc(t("cf_blue"))}</span><span class="badge-pill blue">${esc(t("cf_range"))}</span></button>
          <button class="list-row-btn" data-cmd="home.cond_fmt_add" data-arg-preset="data_bar_green" data-close-modal="1"><span>${esc(t("cf_green"))}</span><span class="badge-pill green">${esc(t("cf_range"))}</span></button>
          <button class="list-row-btn" data-cmd="home.cond_fmt_add" data-arg-preset="icon_set_arrows" data-close-modal="1"><span>${esc(t("cf_arrows"))}</span><span class="badge-pill amber">${esc(t("cf_3tier"))}</span></button>
          <button class="list-row-btn" data-cmd="home.cond_fmt_add" data-arg-preset="negative_red" data-close-modal="1"><span>${esc(t("cf_neg"))}</span><span class="badge-pill red">&lt; 0</span></button>
          <button class="list-row-btn" data-cmd="home.cond_fmt_add" data-arg-preset="greater_than" data-close-modal="1"><span>${esc(t("cf_gt"))}</span></button>
          <div class="ctx-sep"></div>
          <button class="btn-danger-outline" data-cmd="home.cond_fmt_clear" data-close-modal="1">${esc(t("cf_clear"))}</button>
        </div>
      </div></div>`;
    }

    if (state.modal === "names") {
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card">
        <div class="modal-head"><span>${esc(t("mod_names_title"))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body" style="display:flex;flex-direction:column;gap:8px">
          <div style="display:grid;grid-template-columns:1fr 1.4fr auto;gap:6px">
            <input class="field-input" id="nr-name" placeholder="${esc(t("mod_names_ph"))}">
            <input class="field-input" id="nr-ref" value="${esc(s.activeSheet)}!${esc(s.selRange)}">
            <button class="btn-primary" id="btn-add-name">${esc(t("mod_add"))}</button>
          </div>
          <div class="fn-list">${s.namedRanges.map((n) => `<div class="fn-item"><b>${esc(n.name)}</b><span style="font-family:var(--font-mono);color:var(--text-muted)">${esc(n.refersTo)}</span><button class="qat-btn" data-cmd="formulas.delete_name" data-arg-name="${esc(n.name)}">${ic("trash")}</button></div>`).join("")}</div>
        </div>
      </div></div>`;
    }

    if (state.modal === "goalseek") {
      const defTarget = s.activeAddr || "A1";
      const defChange = (s.tracePrecedents && s.tracePrecedents[0]) || defTarget;
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:400px">
        <div class="modal-head"><span>${ic("goalSeek")} ${esc(t("mod_gs_title"))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body" style="display:flex;flex-direction:column;gap:8px">
          <label>${esc(t("mod_gs_set"))}<input class="field-input" id="gs-target" value="${esc(defTarget)}"></label>
          <label>${esc(t("mod_gs_to"))}<input class="field-input" type="number" id="gs-value" value="${esc(parseFloat(String(s.activeDisplay || "0").replace(/[^0-9.-]/g, "")) || 0)}"></label>
          <label>${esc(t("mod_gs_by"))}<input class="field-input" id="gs-change" value="${esc(defChange)}"></label>
        </div>
        <div class="modal-foot"><button class="btn-secondary" data-close-modal="1">${esc(t("opt_cancel"))}</button><button class="btn-primary" id="btn-run-gs">${esc(t("mod_gs_solve"))}</button></div>
      </div></div>`;
    }

    if (state.modal === "paste_special") {
      const ps = state.psDraft || { mode: "all", operation: "none", skipBlanks: false, transpose: false };
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:430px">
        <div class="modal-head"><span>${ic("paste")} ${esc(t("mod_ps_title"))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body" style="display:flex;flex-direction:column;gap:10px">
          <div class="ps-classic-grid">
            <fieldset class="ps-fieldset"><legend>${esc(t("ps_grp_paste"))}</legend>
              ${[["all", "ps_all"], ["formulas", "ps_form"], ["values", "ps_val"], ["format", "ps_fmt"], ["formulas_numfmt", "ps_form_num"], ["values_numfmt", "ps_val_num"], ["no_borders", "ps_no_borders"], ["keep_col_widths", "ps_col_widths"], ["link", "ps_link"]].map(([v, lk]) => `<label class="ps-radio-lbl"><input type="radio" name="ps-mode" value="${v}" ${ps.mode === v ? "checked" : ""}> ${esc(t(lk))}</label>`).join("")}
            </fieldset>
            <fieldset class="ps-fieldset"><legend>${esc(t("ps_grp_op"))}</legend>
              ${[["none", "ps_op_none"], ["add", "ps_op_add"], ["sub", "ps_op_sub"], ["mul", "ps_op_mul"], ["div", "ps_op_div"]].map(([v, lk]) => `<label class="ps-radio-lbl"><input type="radio" name="ps-op" value="${v}" ${ps.operation === v ? "checked" : ""}> ${esc(t(lk))}</label>`).join("")}
            </fieldset>
          </div>
          <div style="display:flex;gap:18px;padding:0 4px">
            <label class="ps-radio-lbl"><input type="checkbox" id="ps-skip-blanks" ${ps.skipBlanks ? "checked" : ""}> ${esc(t("ps_skip_blanks"))}</label>
            <label class="ps-radio-lbl"><input type="checkbox" id="ps-transpose" ${ps.transpose ? "checked" : ""}> ${esc(t("ps_trans"))}</label>
          </div>
        </div>
        <div class="modal-foot">
          <button class="btn-secondary" data-close-modal="1">${esc(t("opt_cancel"))}</button>
          <button class="btn-primary" id="btn-apply-ps">${esc(t("opt_ok"))}</button>
        </div>
      </div></div>`;
    }

    if (state.modal === "dv_config") {
      const existing = findDvRule(s, s.activeRow, s.activeCol);
      const kind = existing ? existing.kind : "list";
      const op = existing ? existing.operator : "between";
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:440px">
        <div class="modal-head"><span>${ic("validation")} ${esc(t("dv_title"))} <span class="badge-pill gray" style="margin-left:6px">${esc(s.selRange)}</span></span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body" style="display:flex;flex-direction:column;gap:8px">
          <label style="font-size:11px;font-weight:600">${esc(t("dv_allow"))}<select class="field-input" id="dv-kind" style="margin-top:3px">
            ${[["list", "dv_k_list"], ["whole", "dv_k_whole"], ["decimal", "dv_k_decimal"], ["date", "dv_k_date"], ["text_length", "dv_k_len"]].map(([v, lk]) => `<option value="${v}" ${kind === v ? "selected" : ""}>${esc(t(lk))}</option>`).join("")}
          </select></label>
          <label style="font-size:11px;font-weight:600;${kind === "list" ? "display:none" : ""}" id="dv-op-wrap">${esc(t("dv_data_op"))}<select class="field-input" id="dv-op" style="margin-top:3px">
            ${[["between", "dv_op_between"], ["not_between", "dv_op_not_between"], ["equal", "flt_op_eq"], ["not_equal", "flt_op_neq"], ["greater_than", "flt_op_gt"], ["greater_or_equal", "flt_op_gte"], ["less_than", "flt_op_lt"], ["less_or_equal", "flt_op_lte"]].map(([v, lk]) => `<option value="${v}" ${op === v ? "selected" : ""}>${esc(t(lk))}</option>`).join("")}
          </select></label>
          <label style="font-size:11px;font-weight:600">${esc(t("dv_source_min"))}<input class="field-input" id="dv-f1" value="${esc(existing ? existing.formula1 : "Approved,Pending,Review")}" style="margin-top:3px"></label>
          <label style="font-size:11px;font-weight:600;${kind === "list" ? "display:none" : ""}" id="dv-f2-wrap">${esc(t("dv_max"))}<input class="field-input" id="dv-f2" value="${esc(existing ? existing.formula2 : "")}" style="margin-top:3px"></label>
          <label class="ps-radio-lbl"><input type="checkbox" id="dv-dropdown" ${!existing || existing.showDropdown !== false ? "checked" : ""}> ${esc(t("dv_in_cell_dd"))}</label>
          <label style="font-size:11px;font-weight:600">${esc(t("dv_err_msg"))}<input class="field-input" id="dv-err-msg" value="${esc(existing ? existing.errorMessage : "")}" placeholder="${esc(t("dv_err_ph"))}" style="margin-top:3px"></label>
        </div>
        <div class="modal-foot">
          <button class="btn-danger-outline" data-cmd="data.validation_clear" data-close-modal="1">${esc(t("clear"))}</button>
          <button class="btn-secondary" data-close-modal="1">${esc(t("opt_cancel"))}</button>
          <button class="btn-primary" id="btn-save-dv">${esc(t("opt_ok"))}</button>
        </div>
      </div></div>`;
    }

    if (state.modal === "dv_error" && state.dvError) {
      const ev = state.dvError;
      return `<div class="modal-backdrop"><div class="modal-card dv-err-card">
        <div class="modal-head"><span>${esc((ev.rule && ev.rule.errorTitle) || t("dv_err_title"))}</span><button class="qat-btn" id="btn-dv-cancel-x">${ic("x")}</button></div>
        <div class="modal-body">
          <div class="dv-err-row">
            <div class="dv-err-icon">×</div>
            <div style="font-size:12px;line-height:1.45">
              <div><b>${esc(ev.addr)}</b>: ${esc(ev.message)}</div>
              ${state.dvHelpOpen ? `<div style="margin-top:8px;padding:7px 9px;border-radius:5px;background:var(--header-bg);border:1px solid var(--ribbon-border);font-size:11px;color:var(--text-muted)">${esc(t("dv_help_text"))} <code>${esc(ev.rule.kind)}</code> (${esc(ev.rule.formula1)}${ev.rule.formula2 ? ` .. ${esc(ev.rule.formula2)}` : ""})</div>` : ""}
            </div>
          </div>
        </div>
        <div class="modal-foot">
          <button class="btn-primary" id="btn-dv-retry">${esc(t("dv_retry"))}</button>
          <button class="btn-secondary" id="btn-dv-cancel">${esc(t("opt_cancel"))}</button>
          <button class="btn-secondary" id="btn-dv-help">${esc(t("dv_help"))}</button>
        </div>
      </div></div>`;
    }

    if (state.modal === "textcols") {
      const delims = [["tab", t("tc_delim_tab")], ["comma", t("tc_delim_comma")], ["semicolon", t("tc_delim_semicolon")], ["space", t("tc_delim_space")]];
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:380px">
        <div class="modal-head"><span>${ic("table")} ${esc(t("mod_textcols_title"))} <span class="badge-pill gray" style="margin-left:6px">${esc(s.selRange)}</span></span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body">
          <label style="font-size:11px;font-weight:600">${esc(t("mod_textcols_delim"))}<select class="field-input" id="textcols-delim" style="margin-top:4px">${delims.map(([v, l]) => `<option value="${v}" ${v === "comma" ? "selected" : ""}>${esc(l)}</option>`).join("")}</select></label>
        </div>
        <div class="modal-foot"><button class="btn-secondary" data-close-modal="1">${esc(t("opt_cancel"))}</button><button class="btn-primary" id="btn-apply-textcols">${esc(t("opt_ok"))}</button></div>
      </div></div>`;
    }

    if (state.modal === "help") {
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:460px">
        <div class="modal-head"><span>${esc(t("mod_help_title"))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body" style="display:flex;flex-direction:column;gap:6px;font-size:12px">
          <div><b>${esc(t("mod_help_engine"))}</b> ${esc(t("mod_help_engine_v", { n: s.fnCount }))}</div>
          <div><b>${esc(t("mod_help_clean"))}</b> ${esc(t("mod_help_clean_v"))}</div>
          <div class="ctx-sep"></div>
          <div style="display:grid;grid-template-columns:1fr 1fr;gap:4px">
            <span><code>F2</code> ${esc(t("hk_edit"))}</span><span><code>Ctrl+K</code> ${esc(t("hk_pal"))}</span>
            <span><code>Ctrl+Z / Y</code> ${esc(t("hk_undo"))}</span><span><code>Ctrl+C / X / V</code> ${esc(t("hk_clip"))}</span>
            <span><code>Ctrl+B / I / U</code> ${esc(t("hk_style"))}</span><span><code>Ctrl+1</code> ${esc(t("hk_fmt"))}</span>
            <span><code>Ctrl+F</code> ${esc(t("hk_find"))}</span><span><code>F9</code> ${esc(t("hk_recalc"))}</span>
            <span><code>Ctrl+S / O</code> ${esc(t("hk_save"))}</span><span><code>Alt+=</code> ${esc(t("hk_sum"))}</span>
          </div>
        </div>
        <div class="modal-foot"><button class="btn-primary" data-close-modal="1">${esc(t("mod_close"))}</button></div>
      </div></div>`;
    }
    return "";
  }

  function renderContextMenu() {
    if (!state.ctxMenu) return "";
    const { x, y, kind, index } = state.ctxMenu;
    if (kind === "row") {
      const pos = clampPopupPos(x, y, 228, 128);
      return `<div class="ctx-wrap" style="left:${pos.left}px;top:${pos.top}px">
        <div class="ctx-menu">
          <button class="ctx-item" data-cmd="home.insert_row" data-arg-row="${index}" data-close-ctx="1"><span>${esc(t("ctx_insert_row"))}</span></button>
          <button class="ctx-item" data-cmd="home.delete_row" data-arg-row="${index}" data-close-ctx="1"><span>${esc(t("ctx_delete_row"))}</span></button>
          <button class="ctx-item" data-cmd="home.hide_row" data-arg-row="${index}" data-close-ctx="1"><span>${esc(t("ctx_hide_row"))}</span></button>
          <button class="ctx-item" data-ctx-row-height="${index}"><span>${esc(t("ctx_row_height"))}</span></button>
        </div>
      </div>`;
    }
    if (kind === "col") {
      const pos = clampPopupPos(x, y, 228, 128);
      return `<div class="ctx-wrap" style="left:${pos.left}px;top:${pos.top}px">
        <div class="ctx-menu">
          <button class="ctx-item" data-cmd="home.insert_col" data-arg-col="${index}" data-close-ctx="1"><span>${esc(t("ctx_insert_col"))}</span></button>
          <button class="ctx-item" data-cmd="home.delete_col" data-arg-col="${index}" data-close-ctx="1"><span>${esc(t("ctx_delete_col"))}</span></button>
          <button class="ctx-item" data-cmd="home.hide_col" data-arg-col="${index}" data-close-ctx="1"><span>${esc(t("ctx_hide_col"))}</span></button>
          <button class="ctx-item" data-ctx-col-width="${index}"><span>${esc(t("ctx_col_width"))}</span></button>
        </div>
      </div>`;
    }
    const ac = activeCell() || {};
    const s = state.snap;
    const showMini = s.settings.showMiniToolbar !== false;
    const pos = clampPopupPos(x, y, showMini ? 336 : 228, showMini ? 390 : 320);
    const inMerge = isCellInMerge(s, s.activeRow, s.activeCol);
    return `<div class="ctx-wrap" style="left:${pos.left}px;top:${pos.top}px">
      ${showMini ? `<div class="mini-tb">
        <div class="rib-row">
          <select class="rib-select" id="ctx-font" style="width:88px">${["Inter", "Segoe UI", "Calibri", "Arial", "Consolas"].map((f) => `<option ${(ac.fontFamily || "Inter") === f ? "selected" : ""}>${f}</option>`).join("")}</select>
          <select class="rib-select" id="ctx-font-sz" style="width:44px">${[9, 10, 11, 12, 13, 14, 16, 18, 20, 24].map((z) => `<option value="${z}" ${(ac.fontSize || 11) === z ? "selected" : ""}>${z}</option>`).join("")}</select>
          <button class="rib-ico" title="${esc(t("font_inc_tip"))}" data-cmd="home.font_inc"><b>A⁺</b></button>
          <button class="rib-ico" title="${esc(t("font_dec_tip"))}" data-cmd="home.font_dec"><b>A⁻</b></button>
          <div class="rib-sep-v"></div>
          <button class="rib-ico ${ac.bold ? "active" : ""}" title="${esc(t("bold_tip"))}" data-cmd="home.bold"><b>B</b></button>
          <button class="rib-ico ${ac.italic ? "active" : ""}" title="${esc(t("italic_tip"))}" data-cmd="home.italic"><i>I</i></button>
          <button class="rib-ico ${ac.underline ? "active" : ""}" title="${esc(t("underline_tip"))}" data-cmd="home.underline"><u>U</u></button>
          <button class="rib-ico ${ac.strikethrough ? "active" : ""}" title="${esc(t("strike_tip"))}" data-cmd="home.strike"><s>S</s></button>
        </div>
        <div class="rib-row">
          <button class="rib-ico" title="${esc(t("currency_tip"))}" data-cmd="home.currency"><b>$</b></button>
          <button class="rib-ico" title="${esc(t("percent_tip"))}" data-cmd="home.percent"><b>%</b></button>
          <button class="rib-ico" title="${esc(t("comma_tip"))}" data-cmd="home.comma"><b>,</b></button>
          <div class="rib-sep-v"></div>
          <div class="rib-split" title="${esc(t("borders_tip"))}">
            <button class="rib-split-main" data-cmd="home.border" data-arg-style="${esc(state.lastBorderStyle)}" data-arg-line-style="${esc(state.borderLineStyle)}" data-arg-color="${esc(state.borderLineColor)}"><span class="border-glyph ${BORDER_GLYPH_MAP[state.lastBorderStyle] || "g-all"}" style="width:11px;height:11px"></span></button>
            <button class="rib-split-caret" data-open-border="1">▾</button>
          </div>
          <div class="rib-split" title="${esc(t("fill_tip"))}">
            <button class="rib-split-main" data-cmd="home.bg_color" data-arg-color="${esc(state.lastBgColor)}">${ic("fill")}<span class="color-bar" style="background:${esc(state.lastBgColor)}"></span></button>
            <button class="rib-split-caret" data-open-color="bg">▾</button>
          </div>
          <div class="rib-split" title="${esc(t("fg_tip"))}">
            <button class="rib-split-main" data-cmd="home.fg_color" data-arg-color="${esc(state.lastFgColor)}"><b style="font-size:11.5px">A</b><span class="color-bar" style="background:${esc(state.lastFgColor)}"></span></button>
            <button class="rib-split-caret" data-open-color="fg">▾</button>
          </div>
          <div class="rib-sep-v"></div>
          <button class="rib-ico ${inMerge ? "active" : ""}" title="${esc(t("merge_center"))}" data-cmd="home.merge" data-arg-mode="${esc(state.lastMergeMode)}">${ic("merge")}</button>
          <button class="rib-ico ${ac.hAlign === "left" ? "active" : ""}" title="${esc(t("align_left"))}" data-cmd="home.align_h" data-arg-value="left">${ic("alignL")}</button>
          <button class="rib-ico ${ac.hAlign === "center" ? "active" : ""}" title="${esc(t("align_center"))}" data-cmd="home.align_h" data-arg-value="center">${ic("alignC")}</button>
          <button class="rib-ico ${ac.hAlign === "right" ? "active" : ""}" title="${esc(t("align_right"))}" data-cmd="home.align_h" data-arg-value="right">${ic("alignR")}</button>
          <button class="rib-ico ${s.formatPainterActive ? "active" : ""}" title="${esc(t("format_painter"))}" data-cmd="home.format_painter">${ic("brush")}</button>
        </div>
      </div>` : ""}
      <div class="ctx-menu">
        <button class="ctx-item" data-cmd="home.cut" data-close-ctx="1"><span>${esc(t("ctx_cut"))}</span><span class="k">Ctrl+X</span></button>
        <button class="ctx-item" data-cmd="home.copy" data-close-ctx="1"><span>${esc(t("ctx_copy"))}</span><span class="k">Ctrl+C</span></button>
        <button class="ctx-item" data-cmd="home.paste" data-close-ctx="1"><span>${esc(t("paste"))}</span><span class="k">Ctrl+V</span></button>
        <button class="ctx-item ${state.ctxPasteSub ? "active" : ""}" id="btn-ctx-paste-sub"><span>${esc(t("ctx_paste_spec"))}</span><span class="k">▸</span></button>
        <div class="ctx-sep"></div>
        <button class="ctx-item" data-cmd="home.insert_row" data-close-ctx="1"><span>${esc(t("ctx_insert_row"))}</span></button>
        <button class="ctx-item" data-cmd="home.delete_row" data-close-ctx="1"><span>${esc(t("ctx_delete_row"))}</span></button>
        <button class="ctx-item" data-cmd="home.clear_contents" data-close-ctx="1"><span>${esc(t("ctx_clear_contents"))}</span><span class="k">Del</span></button>
        <div class="ctx-sep"></div>
        <button class="ctx-item" data-cmd="data.filter_toggle" data-close-ctx="1"><span>${esc(t("ctx_filter"))}</span><span class="k">›</span></button>
        <button class="ctx-item" data-cmd="data.sort_asc" data-close-ctx="1"><span>${esc(t("ctx_sort_az"))}</span></button>
        <div class="ctx-sep"></div>
        <button class="ctx-item" data-open-modal="comment" data-close-ctx="1"><span>${esc(t("ctx_new_comment"))}</span></button>
        <button class="ctx-item" data-open-fmt="Number" data-close-ctx="1"><span>${esc(t("ctx_format_cells"))}</span><span class="k">Ctrl+1</span></button>
        <button class="ctx-item" data-open-xray="trace" data-close-ctx="1"><span>${esc(t("ctx_xray"))}</span><span class="k">F9</span></button>
      </div>
      ${state.ctxPasteSub ? `<div class="paste-gallery-pop" style="left:${pos.left + 242 <= (window.innerWidth || 1280) ? pos.left + 242 : Math.max(8, pos.left - 246)}px;top:${Math.min(pos.top + 120, Math.max(8, (window.innerHeight || 800) - 290))}px">${renderPasteGalleryInnerHtml()}</div>` : ""}
    </div>`;
  }

  function renderPasteGalleryInnerHtml() {
    const tile = (cmd, ico, lbl) => `<button class="paste-tile" data-cmd="${cmd}" data-close-paste="1" data-close-ctx="1" title="${esc(lbl)}">${ico}</button>`;
    return `
      <div class="paste-group-lbl">${esc(t("ps_grp_paste"))}</div>
      <div class="paste-gallery-grid">
        ${tile("home.paste", ic("paste"), t("ps_all"))}
        ${tile("home.paste_formulas", ic("pasteFormulas"), t("ps_form"))}
        ${tile("home.paste_formulas_numfmt", ic("fx"), t("ps_form_num"))}
        ${tile("home.paste_keep_source_fmt", ic("styles"), t("ps_keep_src"))}
        ${tile("home.paste_no_borders", ic("pasteNoBorder"), t("ps_no_borders"))}
        ${tile("home.paste_keep_col_widths", ic("pasteColW"), t("ps_col_widths"))}
        ${tile("home.paste_transpose", ic("pasteTranspose"), t("ps_trans"))}
      </div>
      <div class="border-sep"></div>
      <div class="paste-group-lbl">${esc(t("ps_grp_values"))}</div>
      <div class="paste-gallery-grid">
        ${tile("home.paste_values", ic("pasteValues"), t("ps_val"))}
        ${tile("home.paste_values_numfmt", ic("sum"), t("ps_val_num"))}
        ${tile("home.paste_values_source_fmt", ic("format"), t("ps_val_src"))}
      </div>
      <div class="border-sep"></div>
      <div class="paste-group-lbl">${esc(t("ps_grp_other"))}</div>
      <div class="paste-gallery-grid">
        ${tile("home.paste_format", ic("brush"), t("ps_fmt"))}
        ${tile("home.paste_link", ic("pasteLink"), t("ps_link"))}
      </div>
      <div class="border-sep"></div>
      <button class="border-opt" data-open-modal="paste_special" data-close-paste="1" data-close-ctx="1"><span class="border-opt-left">${ic("paste")}<span>${esc(t("ctx_paste_spec"))}</span></span></button>`;
  }

  function renderPasteGalleryPopover() {
    if (!state.pastePop) return "";
    const pos = clampPopupPos(state.pastePop.x, state.pastePop.y, 244, 290);
    return `<div class="paste-gallery-pop" style="left:${pos.left}px;top:${pos.top}px">${renderPasteGalleryInnerHtml()}</div>`;
  }

  function renderDvDropdown() {
    if (!state.dvPop || !state.snap) return "";
    const { row, col, x, y, items } = state.dvPop;
    const ac = state.snap.cells.find((c) => c.row === row && c.col === col);
    const curVal = ac ? ac.raw : "";
    const pos = clampPopupPos(x, y, 160, Math.min(210, (items.length || 1) * 26 + 12));
    return `<div class="dv-dropdown" style="left:${pos.left}px;top:${pos.top}px">
      ${items.map((item) => `<button class="dv-opt ${curVal === item ? "active" : ""}" data-dv-pick="${esc(item)}" data-dv-r="${row}" data-dv-c="${col}">${esc(item)}</button>`).join("")}
    </div>`;
  }

  // Unified 4-tier color palette reused across Fill, Font Color, Border Line Color, and Format Cells.
  function renderColorPaletteHtml({ kind, inline, selectedColor, closePop }) {
    const resetLabel = kind === "bg" ? t("pal_no_fill") : t("pal_auto");
    const sel = String(selectedColor || "").toUpperCase();
    const closeAttr = closePop ? ` data-close-color="1"` : "";
    const themeHtml = THEME_COLORS_GRID.map((c, idx) => {
      const isBase = idx < 10;
      const isSel = sel && sel === c.toUpperCase();
      return `<button class="swatch ${isBase ? "base-row" : ""} ${isSel ? "selected" : ""}" style="background:${c}" title="${c}" data-pick-color="${c}" data-color-kind="${kind}"${closeAttr}></button>`;
    }).join("");
    const stdHtml = STANDARD_COLORS.map((c) => {
      const isSel = sel && sel === c.toUpperCase();
      return `<button class="swatch ${isSel ? "selected" : ""}" style="background:${c}" title="${c}" data-pick-color="${c}" data-color-kind="${kind}"${closeAttr}></button>`;
    }).join("");
    const hexVal = /^#[0-9a-fA-F]{6}$/.test(state.palHexValue) ? state.palHexValue : "#0F7643";
    return `<div class="${inline ? "color-pop inline-palette" : "color-pop-inner"}">
      <button class="pal-reset-btn" data-pick-color="" data-color-kind="${kind}"${closeAttr}>
        <span class="pal-reset-box ${kind === "bg" ? "" : "auto"}"></span>
        <span>${esc(resetLabel)}</span>
      </button>
      <div class="pal-tier-lbl">${esc(t("pal_theme_colors"))}</div>
      <div class="swatch-theme-grid">${themeHtml}</div>
      <div class="pal-tier-lbl">${esc(t("pal_std_colors"))}</div>
      <div class="swatch-grid">${stdHtml}</div>
      <div class="pal-more-row">
        ${state.palHexOpen ? `
          <input type="color" class="pal-native-color" id="pal-native-inp" value="${esc(hexVal)}">
          <input type="text" class="pal-hex-inp" id="pal-hex-inp" value="${esc(hexVal)}" maxlength="7" placeholder="#0F7643">
          <button class="pal-apply-btn" data-apply-hex="${kind}"${closeAttr}>${esc(t("opt_ok"))}</button>
        ` : `<button class="pal-more-btn" data-open-hex="1"><span class="border-color-chip" style="background:conic-gradient(#ef4444,#eab308,#22c55e,#3b82f6,#a855f7,#ef4444)"></span><span>${esc(t("pal_more_colors"))}</span></button>`}
      </div>
    </div>`;
  }

  function renderColorPopover() {
    if (!state.colorPop) return "";
    const { kind, x, y } = state.colorPop;
    const pos = clampPopupPos(x, y, 214, state.palHexOpen ? 290 : 270);
    return `<div class="color-pop" style="left:${pos.left}px;top:${pos.top}px">${renderColorPaletteHtml({ kind, inline: false, selectedColor: kind === "bg" ? state.lastBgColor : state.lastFgColor, closePop: true })}</div>`;
  }

  function renderLineStyleListHtml(closeOnPick) {
    const col = safeCssColor(state.borderLineColor) || "#1E293B";
    return LINE_STYLES.map((ls) => {
      const active = state.borderLineStyle === ls.id;
      let prev = "";
      if (ls.id === "none") {
        prev = `<span style="display:block;width:100%;height:1px;border-bottom:1px dashed var(--grid-line)"></span>`;
      } else if (ls.dbl) {
        prev = `<svg viewBox="0 0 110 12" preserveAspectRatio="none"><line x1="0" y1="3.5" x2="110" y2="3.5" stroke="${esc(col)}" stroke-width="1"/><line x1="0" y1="8.5" x2="110" y2="8.5" stroke="${esc(col)}" stroke-width="1"/></svg>`;
      } else {
        const dash = ls.dash ? ` stroke-dasharray="${ls.dash}"` : "";
        prev = `<svg viewBox="0 0 110 12" preserveAspectRatio="none"><line x1="0" y1="6" x2="110" y2="6" stroke="${esc(col)}" stroke-width="${ls.width}"${dash}/></svg>`;
      }
      return `<button class="line-style-opt ${active ? "active" : ""}" data-pick-line-style="${ls.id}"${closeOnPick ? ` data-auto-pencil="1"` : ""}>
        <span class="line-style-chk">${active ? "✓" : ""}</span>
        <span class="line-style-prev">${prev}</span>
        <span class="line-style-lbl">${esc(t(ls.labelKey))}</span>
      </button>`;
    }).join("");
  }

  function renderBorderPopover() {
    if (!state.borderPop) return "";
    // 19 items across 5 sections matching classic spreadsheet workflow:
    // Sec 1 (4): Bottom, Top, Left, Right
    // Sec 2 (4): No Border, All Borders, Outside Borders, Thick Outside Borders
    // Sec 3 (5): Bottom Double, Thick Bottom, Top and Bottom, Top and Thick Bottom, Top and Double Bottom
    // Sec 4 (3): Draw Border, Draw Border Grid, Erase Border
    // Sec 5 (3): Line Color ▸, Line Style ▸, More Borders…
    const presetRow = (k, cls, lbl) => `<button class="border-opt" data-border-preset="${k}"><span class="border-opt-left"><span class="border-glyph ${cls}"></span><span>${esc(lbl)}</span></span></button>`;
    const pos = clampPopupPos(state.borderPop.x, state.borderPop.y, 224, 520);
    let submenuHtml = "";
    if (state.borderSubmenu === "color") {
      const subX = pos.left + 226 + 214 <= (window.innerWidth || 1280) ? pos.left + 226 : Math.max(8, pos.left - 216);
      const subPos = clampPopupPos(subX, pos.top + 360, 214, 290);
      submenuHtml = `<div class="border-submenu color-pop" style="left:${subPos.left}px;top:${subPos.top}px">${renderColorPaletteHtml({ kind: "border", inline: false, selectedColor: state.borderLineColor, closePop: false })}</div>`;
    } else if (state.borderSubmenu === "style") {
      const subX = pos.left + 226 + 252 <= (window.innerWidth || 1280) ? pos.left + 226 : Math.max(8, pos.left - 254);
      const subPos = clampPopupPos(subX, pos.top + 220, 252, 330);
      submenuHtml = `<div class="border-submenu line-style-pop" style="left:${subPos.left}px;top:${subPos.top}px">${renderLineStyleListHtml(true)}</div>`;
    }
    return `<div class="border-pop" style="left:${pos.left}px;top:${pos.top}px">
      ${presetRow("bottom", "g-bottom", t("border_bottom"))}
      ${presetRow("top", "g-top", t("border_top"))}
      ${presetRow("left", "g-left", t("border_left"))}
      ${presetRow("right", "g-right", t("border_right"))}
      <div class="border-sep"></div>
      ${presetRow("none", "g-none", t("border_none"))}
      ${presetRow("all", "g-all", t("border_all"))}
      ${presetRow("outside", "g-outside", t("border_outside"))}
      ${presetRow("thick_box", "g-thick", t("border_thick_box"))}
      <div class="border-sep"></div>
      ${presetRow("double_bottom", "g-double-bottom", t("border_double_bottom"))}
      ${presetRow("thick_bottom", "g-thick-bottom", t("border_thick_bottom"))}
      ${presetRow("top_thin_bottom_thin", "g-top-thin-bottom", t("border_top_thin_bottom"))}
      ${presetRow("top_thick_bottom", "g-top-thick-bottom", t("border_top_thick_bottom"))}
      ${presetRow("top_bottom", "g-tb", t("border_top_double_bottom"))}
      <div class="border-sep"></div>
      <div class="border-sec-lbl">${esc(t("border_sec_draw"))}</div>
      <button class="border-opt ${state.borderDrawMode === "pencil" ? "active" : ""}" data-border-mode="pencil"><span class="border-opt-left">${ic("pencil")}<span>${esc(t("border_draw_pencil"))}</span></span></button>
      <button class="border-opt ${state.borderDrawMode === "grid" ? "active" : ""}" data-border-mode="grid"><span class="border-opt-left">${ic("pencilGrid")}<span>${esc(t("border_draw_grid"))}</span></span></button>
      <button class="border-opt ${state.borderDrawMode === "eraser" ? "active" : ""}" data-border-mode="eraser"><span class="border-opt-left">${ic("eraser")}<span>${esc(t("border_erase"))}</span></span></button>
      <div class="border-sep"></div>
      <button class="border-opt ${state.borderSubmenu === "color" ? "active" : ""}" data-border-sub="color"><span class="border-opt-left"><span class="border-color-chip" style="background:${esc(state.borderLineColor)}"></span><span>${esc(t("border_line_color"))}</span></span><span class="sub-arr">▸</span></button>
      <button class="border-opt ${state.borderSubmenu === "style" ? "active" : ""}" data-border-sub="style"><span class="border-opt-left">${ic("borders")}<span>${esc(t("border_line_style"))}</span></span><span class="sub-arr">▸</span></button>
      <button class="border-opt" data-open-fmt="Border" data-close-border="1"><span class="border-opt-left">${ic("format")}<span>${esc(t("border_more"))}</span></span></button>
    </div>${submenuHtml}`;
  }

  function renderNumFmtPopover() {
    if (!state.numFmtPop) return "";
    const ac = activeCell() || {};
    const curFmt = ac.numFmt || "general";
    const { hasNum, num, raw } = activeNumericValue();
    const items = [
      ["general", t("fmt_general")],
      ["number2", t("fmt_number")],
      ["currency", t("fmt_currency")],
      ["accounting", t("fmt_accounting")],
      ["date", t("fmt_short_date")],
      ["long_date", t("fmt_long_date")],
      ["time", t("fmt_time")],
      ["percent", t("fmt_percent")],
      ["fraction", t("fmt_fraction")],
      ["scientific", t("fmt_scientific")],
      ["text", t("fmt_text")],
    ];
    const pos = clampPopupPos(state.numFmtPop.x, state.numFmtPop.y, 238, 490);
    return `<div class="numfmt-pop" style="left:${pos.left}px;top:${pos.top}px">
      ${items.map(([id, lbl]) => {
        const sample = formatLiveSample(hasNum ? num : NaN, raw, id);
        const isActive = curFmt === id || (id === "date" && curFmt === "short_date");
        return `<button class="numfmt-opt ${isActive ? "active" : ""}" data-cmd="home.num_fmt" data-arg-value="${id}" data-close-numfmt="1">
          <div class="numfmt-opt-top"><span>${esc(lbl)}</span>${isActive ? "<span>✓</span>" : ""}</div>
          <div class="numfmt-opt-sample">${esc(sample)}</div>
        </button>`;
      }).join("")}
      <div class="border-sep"></div>
      <button class="border-opt" data-open-fmt="Number" data-close-numfmt="1"><span class="border-opt-left">${ic("format")}<span>${esc(t("fmt_more"))}</span></span></button>
    </div>`;
  }

  function renderFreezePopover() {
    if (!state.freezePop) return "";
    const s = state.snap;
    const isFrozen = s.freezeRows > 0 || s.freezeCols > 0;
    const isTopRow = s.freezeRows === 1 && s.freezeCols === 0;
    const isFirstCol = s.freezeRows === 0 && s.freezeCols === 1;
    const isCustom = isFrozen && !isTopRow && !isFirstCol;
    const pos = clampPopupPos(state.freezePop.x, state.freezePop.y, 250, isFrozen ? 230 : 170);
    return `<div class="menu-pop" style="left:${pos.left}px;top:${pos.top}px;width:250px">
      ${isFrozen ? `<button class="menu-pop-item" data-cmd="view.unfreeze" data-close-freeze="1">${ic("x")}<div><div class="menu-pop-title">${esc(t("unfreeze_panes"))}</div><div class="menu-pop-desc">${esc(t("unfreeze_desc"))}</div></div></button><div class="border-sep"></div>` : ""}
      <button class="menu-pop-item ${isCustom ? "active" : ""}" data-cmd="view.freeze_panes" data-close-freeze="1">${ic("freeze")}<div><div class="menu-pop-title">${esc(t("freeze_panes_opt"))}${isCustom ? " ✓" : ""}</div><div class="menu-pop-desc">${esc(t("freeze_panes_desc"))}</div></div></button>
      <button class="menu-pop-item ${isTopRow ? "active" : ""}" data-cmd="view.freeze_top_row" data-close-freeze="1">${ic("freeze")}<div><div class="menu-pop-title">${esc(t("freeze_top_opt"))}${isTopRow ? " ✓" : ""}</div><div class="menu-pop-desc">${esc(t("freeze_top_desc"))}</div></div></button>
      <button class="menu-pop-item ${isFirstCol ? "active" : ""}" data-cmd="view.freeze_first_col" data-close-freeze="1">${ic("freeze")}<div><div class="menu-pop-title">${esc(t("freeze_col_opt"))}${isFirstCol ? " ✓" : ""}</div><div class="menu-pop-desc">${esc(t("freeze_col_desc"))}</div></div></button>
    </div>`;
  }

  function renderMergePopover() {
    if (!state.mergePop) return "";
    const pos = clampPopupPos(state.mergePop.x, state.mergePop.y, 210, 150);
    return `<div class="menu-pop" style="left:${pos.left}px;top:${pos.top}px;width:210px">
      <button class="menu-pop-item" data-pick-merge="merge_center">${ic("merge")}<div><div class="menu-pop-title">${esc(t("merge_center"))}</div></div></button>
      <button class="menu-pop-item" data-pick-merge="merge_across">${ic("merge")}<div><div class="menu-pop-title">${esc(t("merge_across"))}</div></div></button>
      <button class="menu-pop-item" data-pick-merge="merge_cells">${ic("merge")}<div><div class="menu-pop-title">${esc(t("merge_cells"))}</div></div></button>
      <div class="border-sep"></div>
      <button class="menu-pop-item" data-pick-merge="unmerge">${ic("x")}<div><div class="menu-pop-title">${esc(t("unmerge_cells"))}</div></div></button>
    </div>`;
  }

  function renderFilterPopover() {
    if (!state.filterPop || !state.snap) return "";
    const colDef = (state.snap.filterColumns || []).find((f) => f.col === state.filterPop.col);
    if (!colDef) return "";
    const isNum = colDef.dataType === "number";
    const hiddenSet = state.fltDraftHidden || new Set(colDef.hiddenValues || []);
    const qLower = String(state.fltSearch || "").trim().toLowerCase();
    const visibleVals = (colDef.uniqueValues || []).filter((v) => !qLower || String(v || t("flt_blanks")).toLowerCase().includes(qLower));
    const checkedCount = visibleVals.filter((v) => !hiddenSet.has(v)).length;
    const allChecked = visibleVals.length > 0 && checkedCount === visibleVals.length;
    const isIndet = checkedCount > 0 && checkedCount < visibleVals.length;
    const pos = clampPopupPos(state.filterPop.x, state.filterPop.y, 254, 410);
    const ops = isNum
      ? [["eq", "flt_op_eq"], ["neq", "flt_op_neq"], ["gt", "flt_op_gt"], ["gte", "flt_op_gte"], ["lt", "flt_op_lt"], ["lte", "flt_op_lte"], ["between", "flt_op_between"], ["top10", "flt_op_top10"], ["above_avg", "flt_op_above_avg"], ["below_avg", "flt_op_below_avg"]]
      : [["eq", "flt_op_eq"], ["neq", "flt_op_neq"], ["begins", "flt_op_begins"], ["ends", "flt_op_ends"], ["contains", "flt_op_contains"], ["not_contains", "flt_op_not_contains"]];
    const condDraft = state.fltCondDraft;
    const noValOp = condDraft && (condDraft.op === "top10" || condDraft.op === "above_avg" || condDraft.op === "below_avg");
    let subHtml = "";
    if (state.fltSubmenu) {
      const subX = pos.left + 258 + 214 <= (window.innerWidth || 1280) ? pos.left + 258 : Math.max(8, pos.left - 218);
      const subPos = clampPopupPos(subX, pos.top + 88, 214, ops.length * 25 + 14);
      subHtml = `<div class="flt-submenu" style="left:${subPos.left}px;top:${subPos.top}px">
        ${ops.map(([op, lk]) => `<button class="flt-action-btn ${colDef.condition && colDef.condition.op === op ? "active" : ""}" data-flt-op="${op}"><span>${esc(t(lk))}</span></button>`).join("")}
      </div>`;
    }
    return `<div class="filter-pop" style="left:${pos.left}px;top:${pos.top}px">
      <div style="display:flex;align-items:center;justify-content:space-between;padding:1px 4px 3px 4px">
        <b style="font-size:11.5px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(colDef.label)}</b>
        <span class="flt-type-pill">${esc(t(isNum ? "flt_type_num" : "flt_type_text"))}</span>
      </div>
      <button class="flt-action-btn" data-cmd="data.sort_asc" data-arg-col="${colDef.col}" id="btn-flt-sort-asc"><span class="flt-left"><span class="flt-ico">↑</span><span>${esc(t(isNum ? "flt_sort_num_asc" : "flt_sort_txt_asc"))}</span></span></button>
      <button class="flt-action-btn" data-cmd="data.sort_desc" data-arg-col="${colDef.col}" id="btn-flt-sort-desc"><span class="flt-left"><span class="flt-ico">↓</span><span>${esc(t(isNum ? "flt_sort_num_desc" : "flt_sort_txt_desc"))}</span></span></button>
      <div class="border-sep"></div>
      <button class="flt-action-btn" id="btn-flt-clear-col" data-col="${colDef.col}" ${colDef.active ? "" : "disabled"}><span class="flt-left"><span class="flt-ico">${ic("filterFunnel")}</span><span>${esc(t("flt_clear_from", { col: colDef.label }))}</span></span></button>
      <button class="flt-action-btn ${state.fltSubmenu ? "active" : ""}" id="btn-flt-sub-toggle"><span class="flt-left"><span class="flt-ico">≡</span><span>${esc(t(isNum ? "flt_num_filters" : "flt_text_filters"))}</span></span><span>▸</span></button>
      ${condDraft ? `<div class="flt-cond-box">
        <div style="font-size:10.5px;font-weight:700;color:var(--accent)">${esc(t(`flt_op_${condDraft.op}`))}</div>
        ${noValOp ? "" : `<input class="field-input" id="flt-cond-v1" style="height:24px" value="${esc(condDraft.value || "")}" placeholder="${esc(t("flt_cond_val_ph"))}">`}
        ${condDraft.op === "between" ? `<input class="field-input" id="flt-cond-v2" style="height:24px" value="${esc(condDraft.value2 || "")}" placeholder="${esc(t("flt_cond_val2_ph"))}">` : ""}
        <div style="display:flex;gap:5px">
          <button class="btn-secondary" style="flex:1;height:22px" id="btn-flt-cond-cancel">${esc(t("opt_cancel"))}</button>
          <button class="btn-primary" style="flex:1;height:22px" id="btn-flt-cond-apply" data-col="${colDef.col}">${esc(t("flt_apply"))}</button>
        </div>
      </div>` : ""}
      <div class="border-sep"></div>
      <input class="flt-search" id="flt-search-inp" placeholder="${esc(t("flt_search_ph"))}" value="${esc(state.fltSearch || "")}">
      <div class="flt-list">
        <label class="field-check" style="font-weight:600"><input type="checkbox" id="flt-select-all" ${allChecked ? "checked" : ""} data-indet="${isIndet ? "1" : "0"}"><span>${esc(t("flt_select_all"))}</span></label>
        ${visibleVals.map((v) => `<label class="field-check"><input type="checkbox" class="flt-chk" value="${esc(v)}" ${hiddenSet.has(v) ? "" : "checked"}><span>${esc(v || t("flt_blanks"))}</span></label>`).join("") || `<div style="padding:6px;font-size:11px;color:var(--text-muted)">${esc(t("flt_no_matches"))}</div>`}
      </div>
      <div style="display:flex;gap:6px;margin-top:6px">
        <button class="btn-secondary" style="flex:1;height:24px" id="btn-flt-cancel">${esc(t("opt_cancel"))}</button>
        <button class="btn-primary" style="flex:1;height:24px" id="btn-flt-apply" data-col="${colDef.col}">${esc(t("flt_apply"))}</button>
      </div>
    </div>${subHtml}`;
  }

  function render() {
    if (!state.snap) return;
    const s = state.snap;
    const isDark = document.documentElement.classList.contains("dark");
    const hiddenTabs = new Set(s.settings.hiddenRibbonTabs || []);
    const hiddenQat = new Set(s.settings.hiddenQatItems || []);
    const tabButtons = [
      `<button class="tab-btn" id="btn-file-bs">${esc(t("tab_file"))}</button>`,
      ...TABS.filter((tb) => !hiddenTabs.has(tb)).map((tb) => `<button class="tab-btn ${state.tab === tb ? "active" : ""}" data-tab="${tb}">${esc(t(TAB_KEYS[tb] || tb))}</button>`),
      s.pivot.open ? `<button class="tab-btn contextual" data-tab="Data">${esc(t("tab_pivot_analyze"))}</button>` : "",
    ].join("");

    const html = `
      <header class="title-bar">
        <div class="title-left">
          <div class="brand-badge">${ic("logo")}</div>
          ${hiddenQat.has("autosave") ? "" : `<label class="autosave-wrap">${esc(t("autosave"))} <button class="pill-switch ${s.settings.autosave ? "on" : ""}" data-cmd="file.toggle_autosave" aria-label="${esc(t("autosave"))}"></button></label>`}
          ${hiddenQat.has("save") ? "" : `<button class="qat-btn" title="${esc(t("save_tip"))}" data-cmd="file.save">${ic("save")}</button>`}
          ${hiddenQat.has("undo") ? "" : `<button class="qat-btn" title="${esc(t("undo_tip"))}" data-cmd="home.undo" ${s.canUndo ? "" : "disabled"}>${ic("undo")}</button>`}
          ${hiddenQat.has("redo") ? "" : `<button class="qat-btn" title="${esc(t("redo_tip"))}" data-cmd="home.redo" ${s.canRedo ? "" : "disabled"}>${ic("redo")}</button>`}
        </div>
        <div class="title-center">${esc(s.fileName)}${s.dirty ? " *" : ""}</div>
        <div class="title-right">
          ${hiddenQat.has("search") ? "" : `<button class="cmd-search-trigger" data-open-modal="palette">${ic("search")}<span>${esc(t("search_cmd_placeholder"))}</span></button>`}
          ${s.settings.riskBadgeEnabled ? `<button class="risk-pill ${s.riskCount ? "" : "clean"}" data-open-xray="trace" title="${esc(t("open_risk_tip"))}">${ic("risk")}<span>${esc(t("risk_prefix"))} ${s.riskCount}</span></button>` : ""}
          ${hiddenQat.has("theme") ? "" : `<button class="qat-btn" title="${esc(t("toggle_theme"))}" data-cmd="view.theme">${ic(isDark ? "sun" : "moon")}</button>`}
        </div>
      </header>
      <nav class="tab-strip">${tabButtons}</nav>
      <div class="ribbon-wrap"><div class="ribbon-card">${renderRibbon()}</div></div>
      ${s.settings.showFormulaBar ? `
        <div class="formula-bar">
          <input class="name-box" id="name-box" value="${esc(s.activeAddr)}" title="${esc(t("name_box_tip"))}">
          <div class="fx-actions">
            <button class="fx-btn cancel" title="${esc(t("cancel_edit_tip"))}" id="fx-cancel">${ic("x")}</button>
            <button class="fx-btn ok" title="${esc(t("commit_edit_tip"))}" id="fx-ok">${ic("check")}</button>
            <button class="fx-btn fx" title="${esc(t("insert_fn_tip"))}" data-open-modal="fn">fx</button>
          </div>
          <div class="formula-hl-wrap ${state.formulaFocused && String(s.activeFormula || "").startsWith("=") ? "hl-active" : ""}" id="formula-hl-wrap">
            <div class="formula-hl-mirror" id="formula-hl-mirror">${highlightFormulaHtml(s.activeFormula || "")}</div>
            <input class="formula-input" id="formula-input" autocomplete="off" autocorrect="off" autocapitalize="off" spellcheck="false" value="${esc(s.activeFormula)}" placeholder="${esc(t("formula_placeholder"))}">
          </div>
          ${state.drawer === "xray" ? `<span class="eval-badge">${s.activeEvalMs.toFixed(2)} ms</span>` : ""}
          ${s.prBranch && s.prBranch.conflicts > 0 && state.drawer === "pr" ? `<span class="pr-conflict-tag">${esc(t("pr_conflict_tag"))}</span>` : ""}
        </div>` : ""}
      <div class="workspace">${renderGrid()}${renderPivotPane(state)}</div>
      ${renderBottomDrawer(state)}
      <div class="sheet-bar">
        <div class="sheet-nav">
          <button class="qat-btn" style="width:18px;height:18px" id="btn-sheet-prev">${ic("chevL")}</button>
          <button class="qat-btn" style="width:18px;height:18px" id="btn-sheet-next">${ic("chevR")}</button>
          <button class="qat-btn" style="width:18px;height:18px" id="btn-sheet-list" title="${esc(t("all_sheets_tip"))}">${ic("menu")}</button>
        </div>
        <div class="sheet-tabs">
          ${s.sheets.map((sh) => `<button class="sheet-tab ${sh.name === s.activeSheet ? "active" : ""}" data-sheet="${esc(sh.name)}" title="${esc(t("rename_sheet_tip"))}">${esc(sh.name)}</button>`).join("")}
          <button class="qat-btn" style="width:20px;height:20px" title="${esc(t("add_sheet_tip"))}" data-cmd="insert.sheet">${ic("plus")}</button>
        </div>
        <div class="sheet-spacer">
          <div class="h-scroll-track" id="h-scroll-sync"><div class="h-scroll-thumb" id="h-scroll-thumb"></div></div>
        </div>
      </div>
      <footer class="status-bar">
        <div class="status-left"><span>${esc(localizedStatus(s.statusMessage))}</span>${s.protected ? `<span class="badge-pill amber">${esc(t("protected_badge"))}</span>` : ""}${state.borderDrawMode ? `<span class="draw-mode-badge ${state.borderDrawMode === "eraser" ? "eraser" : ""}">${esc(t(state.borderDrawMode === "pencil" ? "border_mode_pencil" : state.borderDrawMode === "grid" ? "border_mode_grid" : "border_mode_eraser"))} · Esc</span>` : ""}</div>
        <div class="status-right">
          ${s.stats.numCount > 0 ? `<span>${esc(t("avg_lbl"))}: <b>${s.stats.average.toFixed(2)}</b></span><span>${esc(t("count_lbl"))}: <b>${s.stats.count}</b></span><span>${esc(t("sum_lbl"))}: <b>${s.stats.sum.toFixed(2)}</b></span>` : ""}
          <button class="view-mode-btn ${s.settings.viewMode === "normal" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="normal" title="${esc(t("view_normal"))}">${ic("normalView")}</button>
          <button class="view-mode-btn ${s.settings.viewMode === "break" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="break" title="${esc(t("view_break"))}">${ic("pageBreak")}</button>
          <button class="view-mode-btn ${s.settings.viewMode === "layout" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="layout" title="${esc(t("view_layout"))}">${ic("pageLayout")}</button>
          <input type="range" class="zoom-slider" id="zoom-slider" min="50" max="200" step="10" value="${s.zoom}">
          <span style="min-width:34px;text-align:right">${s.zoom}%</span>
        </div>
      </footer>
      ${state.backstage ? renderBackstage(state) : ""}
      ${renderModal()}
      ${renderContextMenu()}
      ${renderColorPopover()}
      ${renderBorderPopover()}
      ${renderNumFmtPopover()}
      ${renderFreezePopover()}
      ${renderMergePopover()}
      ${renderPasteGalleryPopover()}
      ${renderDvDropdown()}
      ${renderFilterPopover()}
      ${state.sheetListOpen ? `<div class="color-pop" style="left:48px;bottom:52px">${s.sheets.map((sh) => `<button class="list-row-btn ${sh.name === s.activeSheet ? "active" : ""}" data-sheet="${esc(sh.name)}">${esc(sh.name)}</button>`).join("")}</div>` : ""}`;

    const activeBefore = document.activeElement;
    const focusSnap = activeBefore && (activeBefore.id === "inline-editor" || activeBefore.id === "formula-input")
      ? {
          id: activeBefore.id,
          value: activeBefore.value,
          start: activeBefore.selectionStart,
          end: activeBefore.selectionEnd,
          editing: state.editing,
          formulaCell: state.formulaCell,
          fxOriginal: state.fxOriginal,
        }
      : null;
    const app = document.getElementById("app");
    app.innerHTML = html;
    bindEvents();
    // Re-renders triggered by async IPC (e.g. cell.select after dblclick) must
    // not steal focus or the caret from an open inline editor / formula bar.
    if (focusSnap) {
      const el = document.getElementById(focusSnap.id);
      if (el) {
        if (focusSnap.id === "inline-editor") {
          if (state.editing === focusSnap.editing && state.editing) {
            if (el.value !== state.editing.text) el.value = state.editing.text;
            el.focus();
            const len = el.value.length;
            const s = Math.min(focusSnap.start == null ? len : focusSnap.start, len);
            const e = Math.min(focusSnap.end == null ? len : focusSnap.end, len);
            el.setSelectionRange(s, e);
          }
        } else if (state.formulaFocused) {
          el.value = focusSnap.value;
          state.formulaCell = focusSnap.formulaCell;
          state.fxOriginal = focusSnap.fxOriginal;
          el.focus();
          const len = el.value.length;
          const s = Math.min(focusSnap.start == null ? len : focusSnap.start, len);
          const e = Math.min(focusSnap.end == null ? len : focusSnap.end, len);
          el.setSelectionRange(s, e);
        }
      }
    }
  }

  function bindEvents() {
    const q = (id) => document.getElementById(id);

    // Tab switches
    const fileBtn = q("btn-file-bs");
    if (fileBtn) fileBtn.onclick = () => { closePopups(); state.backstage = true; state.backstagePage = "home"; render(); };
    document.querySelectorAll("[data-tab]").forEach((el) => {
      el.onclick = () => { closePopups(); state.tab = el.dataset.tab; render(); };
    });

    // Generic commands
    document.querySelectorAll("[data-cmd]").forEach((el) => {
      el.onclick = async (e) => {
        e.stopPropagation();
        const cmd = el.dataset.cmd;
        const payload = {};
        for (const [k, v] of Object.entries(el.dataset)) {
          if (k.startsWith("arg")) {
            const pk = k.slice(3, 4).toLowerCase() + k.slice(4);
            payload[pk] = /^\d+(\.\d+)?$/.test(v) ? Number(v) : v;
          }
        }
        if (el.dataset.closeBs) state.backstage = false;
        if (el.dataset.closeModal) state.modal = null;
        if (el.dataset.closeCtx) state.ctxMenu = null;
        if (el.dataset.closeColor) state.colorPop = null;
        if (el.dataset.closeBorder) { state.borderPop = null; state.borderSubmenu = null; }
        if (el.dataset.closeNumfmt) state.numFmtPop = null;
        if (el.dataset.closeFreeze) state.freezePop = null;
        if (el.dataset.closeMerge) state.mergePop = null;
        if (cmd === "home.border" && payload.style) state.lastBorderStyle = payload.style;
        if (cmd === "home.bg_color" && payload.color) state.lastBgColor = payload.color;
        if (cmd === "home.fg_color" && payload.color) state.lastFgColor = payload.color;
        await runCmd(cmd, payload, { openXray: !!el.dataset.openXray });
      };
    });

    document.querySelectorAll("[data-toggle-cmd]").forEach((el) => {
      el.onchange = () => runCmd(el.dataset.toggleCmd, {});
    });

    // Modals / Drawers / Backstage navigation
    document.querySelectorAll("[data-open-bs]").forEach((el) => el.onclick = () => { state.backstage = true; state.backstagePage = el.dataset.openBs; render(); });
    document.querySelectorAll("[data-bs-page]").forEach((el) => el.onclick = () => { state.backstagePage = el.dataset.bsPage; render(); });
    document.querySelectorAll("[data-close-bs]:not([data-cmd])").forEach((el) => el.onclick = () => { state.backstage = false; render(); });
    document.querySelectorAll("[data-opt-cat]").forEach((el) => el.onclick = () => { state.optionsCat = Number(el.dataset.optCat); render(); });
    document.querySelectorAll("[data-recent-tab]").forEach((el) => el.onclick = () => { state.recentTab = el.dataset.recentTab; render(); });
    document.querySelectorAll("[data-open-pr]").forEach((el) => el.onclick = () => { state.drawer = state.drawer === "pr" ? null : "pr"; render(); });
    document.querySelectorAll("[data-open-xray]").forEach((el) => {
      el.onclick = async (e) => {
        if (e) e.stopPropagation();
        if (el.dataset.closeCtx) state.ctxMenu = null;
        if (el.dataset.closeModal) state.modal = null;
        if (el.dataset.closeColor) state.colorPop = null;
        if (el.dataset.closeBorder) state.borderPop = null;
        if (el.dataset.cmd) {
          const payload = {};
          for (const [k, v] of Object.entries(el.dataset)) {
            if (k.startsWith("arg")) {
              const pk = k.slice(3, 4).toLowerCase() + k.slice(4);
              payload[pk] = /^\d+(\.\d+)?$/.test(v) ? Number(v) : v;
            }
          }
          await runCmd(el.dataset.cmd, payload, {});
          state.backstage = false;
        } else {
          state.backstage = false;
        }
        const tab = el.dataset.openXray === "heatmap" ? "heatmap" : "trace";
        await openXray(tab);
      };
    });
    document.querySelectorAll("[data-ctx-row-height]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const row = Number(el.dataset.ctxRowHeight);
        const cur = (state.snap.rowHeights && state.snap.rowHeights[row]) || 20;
        state.ctxMenu = null;
        const raw = window.prompt(t("row_height_prompt"), String(cur));
        if (raw == null) { render(); return; }
        const h = Number(raw);
        if (Number.isFinite(h) && h > 0) runCmd("home.set_row_height", { row, height: Math.round(h) });
        else render();
      };
    });
    document.querySelectorAll("[data-ctx-col-width]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const col = Number(el.dataset.ctxColWidth);
        const cur = (state.snap.colWidths && state.snap.colWidths[col]) || 92;
        state.ctxMenu = null;
        const raw = window.prompt(t("col_width_prompt"), String(cur));
        if (raw == null) { render(); return; }
        const w = Number(raw);
        if (Number.isFinite(w) && w > 0) runCmd("home.set_col_width", { col, width: Math.round(w) });
        else render();
      };
    });
    document.querySelectorAll("[data-xray-tab]").forEach((el) => el.onclick = () => { state.xrayTab = el.dataset.xrayTab; render(); });
    document.querySelectorAll("[data-refresh-xray]").forEach((el) => el.onclick = () => openXray(state.xrayTab));
    document.querySelectorAll("[data-close-drawer]").forEach((el) => el.onclick = () => { state.drawer = null; render(); });

    document.querySelectorAll("[data-open-modal]").forEach((el) => {
      el.onclick = async (e) => {
        e.stopPropagation();
        state.ctxMenu = null;
        state.ctxPasteSub = false;
        state.filterPop = null;
        state.pastePop = null;
        state.dvPop = null;
        state.colorPop = null;
        state.borderPop = null;
        state.borderSubmenu = null;
        state.numFmtPop = null;
        state.freezePop = null;
        state.mergePop = null;
        state.modal = el.dataset.openModal;
        if (state.modal === "palette" && !state.commands.length) state.commands = await invoke("list_commands");
        if (state.modal === "fn") { await loadFunctions(); return; }
        render();
      };
    });
    document.querySelectorAll("[data-open-fmt]").forEach((el) => { el.onclick = (e) => { e.stopPropagation(); openFormatCellsModal(el.dataset.openFmt); }; });
    document.querySelectorAll("[data-open-paste]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const r = el.getBoundingClientRect();
        const was = !!state.pastePop;
        closePopups();
        state.pastePop = was ? null : { x: r.left, y: r.bottom + 4 };
        render();
      };
    });
    document.querySelectorAll("[data-close-paste]").forEach((el) => {
      el.addEventListener("click", () => { state.pastePop = null; state.ctxPasteSub = false; });
    });
    if (q("btn-ctx-paste-sub")) {
      q("btn-ctx-paste-sub").onclick = (e) => {
        e.stopPropagation();
        state.ctxPasteSub = !state.ctxPasteSub;
        render();
      };
    }
    document.querySelectorAll("[data-dv-open]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const [r, c] = el.dataset.dvOpen.split(":").map(Number);
        const rule = findDvRule(state.snap, r, c);
        if (!rule) return;
        const items = resolveDvItems(state.snap, rule);
        const rect = el.getBoundingClientRect();
        const was = state.dvPop && state.dvPop.row === r && state.dvPop.col === c;
        closePopups();
        state.dvPop = was ? null : { row: r, col: c, x: rect.left - 104, y: rect.bottom + 2, items };
        render();
      };
    });
    document.querySelectorAll("[data-dv-pick]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const r = Number(el.dataset.dvR), c = Number(el.dataset.dvC);
        const val = el.dataset.dvPick;
        state.dvPop = null;
        runCmd("cell.set", { row: r, col: c, value: val });
      };
    });
    document.querySelectorAll("[data-open-fn-cat]").forEach((el) => { el.onclick = async () => { state.modal = "fn"; state.fnCat = el.dataset.openFnCat; state.fnQuery = ""; await loadFunctions(); }; });
    document.querySelectorAll("[data-close-modal]:not([data-cmd])").forEach((el) => {
      el.onclick = (e) => { if (e.target === el || el.tagName === "BUTTON") { state.modal = null; render(); } };
    });

    // Borders dropdown popover + submenus + draw modes
    document.querySelectorAll("[data-open-border]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const r = el.getBoundingClientRect();
        const wasOpen = !!state.borderPop;
        state.colorPop = null; state.filterPop = null; state.numFmtPop = null; state.freezePop = null; state.mergePop = null;
        state.borderSubmenu = null; state.palHexOpen = false;
        state.borderPop = wasOpen ? null : { x: r.left, y: r.bottom + 4 };
        render();
      };
    });
    document.querySelectorAll("[data-border-sub]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const sub = el.dataset.borderSub;
        state.palHexOpen = false;
        state.borderSubmenu = state.borderSubmenu === sub ? null : sub;
        render();
      };
    });
    document.querySelectorAll("[data-border-preset]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const style = el.dataset.borderPreset;
        state.lastBorderStyle = style;
        const noClose = !!el.dataset.borderNoClose;
        if (!noClose) { state.borderPop = null; state.borderSubmenu = null; }
        runCmd("home.border", { style, lineStyle: state.borderLineStyle, color: state.borderLineColor });
      };
    });
    document.querySelectorAll("[data-border-mode]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const mode = el.dataset.borderMode;
        state.borderDrawMode = state.borderDrawMode === mode ? null : mode;
        state.borderPop = null; state.borderSubmenu = null;
        render();
      };
    });
    document.querySelectorAll("[data-pick-line-style]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const st = el.dataset.pickLineStyle;
        state.borderLineStyle = st;
        if (el.dataset.autoPencil) {
          state.borderDrawMode = st === "none" ? "eraser" : "pencil";
          state.borderPop = null; state.borderSubmenu = null;
        }
        render();
      };
    });
    document.querySelectorAll("[data-close-border]").forEach((el) => {
      el.addEventListener("click", () => { state.borderPop = null; state.borderSubmenu = null; });
    });

    // Live Number Format / Freeze / Merge dropdowns
    document.querySelectorAll("[data-open-numfmt]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const r = el.getBoundingClientRect();
        const was = !!state.numFmtPop;
        closePopups();
        state.numFmtPop = was ? null : { x: r.left, y: r.bottom + 4 };
        render();
      };
    });
    document.querySelectorAll("[data-open-freeze]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const r = el.getBoundingClientRect();
        const was = !!state.freezePop;
        closePopups();
        state.freezePop = was ? null : { x: r.left, y: r.bottom + 4 };
        render();
      };
    });
    document.querySelectorAll("[data-open-merge]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const r = el.getBoundingClientRect();
        const was = !!state.mergePop;
        closePopups();
        state.mergePop = was ? null : { x: r.left, y: r.bottom + 4 };
        render();
      };
    });
    document.querySelectorAll("[data-pick-merge]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const mode = el.dataset.pickMerge;
        if (mode !== "unmerge") state.lastMergeMode = mode;
        state.mergePop = null;
        runCmd("home.merge", { mode });
      };
    });
    document.querySelectorAll("[data-close-numfmt]").forEach((el) => {
      el.addEventListener("click", () => { state.numFmtPop = null; });
    });
    document.querySelectorAll("[data-close-freeze]").forEach((el) => {
      el.addEventListener("click", () => { state.freezePop = null; });
    });

    // Unified 4-tier color picker popover & inline palettes
    document.querySelectorAll("[data-open-color]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const r = el.getBoundingClientRect();
        const kind = el.dataset.openColor;
        const was = state.colorPop && state.colorPop.kind === kind;
        state.borderPop = null; state.borderSubmenu = null; state.numFmtPop = null; state.freezePop = null; state.mergePop = null; state.filterPop = null;
        state.palHexOpen = false;
        state.colorPop = was ? null : { kind, x: r.left, y: r.bottom + 4 };
        render();
      };
    });
    const applyPickedColor = (kind, color, closePop) => {
      if (state.modal === "format" && state.fmtDraft) {
        if (kind === "border") {
          state.borderLineColor = color || "#1E293B";
          render();
          return;
        }
        if (kind === "bg") {
          state.fmtDraft.bgColor = color || "";
          render();
          return;
        }
        if (kind === "fg") {
          state.fmtDraft.fgColor = color || "";
          render();
          return;
        }
      }
      if (kind === "border") {
        if (color) state.borderLineColor = color;
        else state.borderLineColor = "#1E293B";
        // Auto-activate pencil mode when choosing border line color from Borders menu
        if (state.borderPop) {
          state.borderDrawMode = "pencil";
          state.borderPop = null;
          state.borderSubmenu = null;
        }
        state.palHexOpen = false;
        render();
        return;
      }
      if (color) {
        if (kind === "bg") state.lastBgColor = color;
        if (kind === "fg") state.lastFgColor = color;
      }
      if (closePop) state.colorPop = null;
      state.palHexOpen = false;
      runCmd(kind === "bg" ? "home.bg_color" : "home.fg_color", { color });
    };
    document.querySelectorAll("[data-pick-color]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        applyPickedColor(el.dataset.colorKind, el.dataset.pickColor, !!el.dataset.closeColor);
      };
    });
    document.querySelectorAll("[data-open-hex]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        state.palHexOpen = true;
        render();
        const hi = q("pal-hex-inp");
        if (hi) hi.focus();
      };
    });
    if (q("pal-native-inp")) {
      q("pal-native-inp").oninput = (e) => {
        state.palHexValue = e.target.value.toUpperCase();
        if (q("pal-hex-inp")) q("pal-hex-inp").value = state.palHexValue;
      };
    }
    if (q("pal-hex-inp")) {
      q("pal-hex-inp").oninput = (e) => {
        state.palHexValue = e.target.value.trim();
        if (/^#[0-9a-fA-F]{6}$/.test(state.palHexValue) && q("pal-native-inp")) {
          q("pal-native-inp").value = state.palHexValue;
        }
      };
    }
    document.querySelectorAll("[data-apply-hex]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const raw = (q("pal-hex-inp") ? q("pal-hex-inp").value : state.palHexValue).trim();
        const hex = raw.startsWith("#") ? raw : "#" + raw;
        if (!/^#[0-9a-fA-F]{6}$/.test(hex)) { showToast("Invalid hex color (#RRGGBB)"); return; }
        state.palHexValue = hex.toUpperCase();
        applyPickedColor(el.dataset.applyHex, state.palHexValue, !!el.dataset.closeColor);
      };
    });

    // Filter popover (Wave 2: type-aware, live search, indeterminate Select All, condition editor)
    const fltSelAll = q("flt-select-all");
    if (fltSelAll) {
      fltSelAll.indeterminate = fltSelAll.dataset.indet === "1";
      fltSelAll.onchange = () => {
        if (!state.filterPop || !state.snap) return;
        const colDef = (state.snap.filterColumns || []).find((f) => f.col === state.filterPop.col);
        if (!colDef) return;
        if (!state.fltDraftHidden) state.fltDraftHidden = new Set(colDef.hiddenValues || []);
        const ql = String(state.fltSearch || "").trim().toLowerCase();
        const vis = (colDef.uniqueValues || []).filter((v) => !ql || String(v || t("flt_blanks")).toLowerCase().includes(ql));
        for (const v of vis) {
          if (fltSelAll.checked) state.fltDraftHidden.delete(v);
          else state.fltDraftHidden.add(v);
        }
        render();
      };
    }
    const fltSearch = q("flt-search-inp");
    if (fltSearch) {
      fltSearch.oninput = (e) => {
        state.fltSearch = e.target.value;
        const curPos = e.target.selectionStart;
        render();
        const nextInp = q("flt-search-inp");
        if (nextInp) { nextInp.focus(); try { nextInp.setSelectionRange(curPos, curPos); } catch (_) {} }
      };
    }
    document.querySelectorAll(".flt-chk").forEach((ch) => {
      ch.onchange = () => {
        if (!state.filterPop || !state.snap) return;
        const colDef = (state.snap.filterColumns || []).find((f) => f.col === state.filterPop.col);
        if (!colDef) return;
        if (!state.fltDraftHidden) state.fltDraftHidden = new Set(colDef.hiddenValues || []);
        if (ch.checked) state.fltDraftHidden.delete(ch.value);
        else state.fltDraftHidden.add(ch.value);
        render();
      };
    });
    if (q("btn-flt-sub-toggle")) q("btn-flt-sub-toggle").onclick = (e) => { e.stopPropagation(); state.fltSubmenu = !state.fltSubmenu; render(); };
    document.querySelectorAll("[data-flt-op]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const op = el.dataset.fltOp;
        state.fltSubmenu = false;
        if (op === "top10" || op === "above_avg" || op === "below_avg") {
          const col = state.filterPop.col;
          closePopups();
          runCmd("data.filter_apply", { col, condition: { op, value: "", value2: "" } });
          return;
        }
        const colDef = (state.snap.filterColumns || []).find((f) => f.col === state.filterPop.col);
        const prev = colDef && colDef.condition && colDef.condition.op === op ? colDef.condition : null;
        state.fltCondDraft = { op, value: prev ? prev.value : "", value2: prev ? prev.value2 : "" };
        render();
        const v1 = q("flt-cond-v1");
        if (v1) v1.focus();
      };
    });
    if (q("flt-cond-v1")) q("flt-cond-v1").oninput = (e) => { if (state.fltCondDraft) state.fltCondDraft.value = e.target.value; };
    if (q("flt-cond-v2")) q("flt-cond-v2").oninput = (e) => { if (state.fltCondDraft) state.fltCondDraft.value2 = e.target.value; };
    if (q("btn-flt-cond-cancel")) q("btn-flt-cond-cancel").onclick = () => { state.fltCondDraft = null; render(); };
    if (q("btn-flt-cond-apply")) q("btn-flt-cond-apply").onclick = () => {
      const col = Number(q("btn-flt-cond-apply").dataset.col);
      const cond = {
        op: state.fltCondDraft.op,
        value: q("flt-cond-v1") ? q("flt-cond-v1").value : "",
        value2: q("flt-cond-v2") ? q("flt-cond-v2").value : "",
      };
      closePopups();
      runCmd("data.filter_apply", { col, condition: cond });
    };
    if (q("btn-flt-clear-col")) q("btn-flt-clear-col").onclick = () => {
      const col = Number(q("btn-flt-clear-col").dataset.col);
      closePopups();
      runCmd("data.filter_clear", { col });
    };
    if (q("btn-flt-cancel")) q("btn-flt-cancel").onclick = () => { closePopups(); render(); };
    if (q("btn-flt-apply")) q("btn-flt-apply").onclick = () => {
      const col = Number(q("btn-flt-apply").dataset.col);
      const colDef = (state.snap.filterColumns || []).find((f) => f.col === col);
      const hidden = state.fltDraftHidden
        ? Array.from(state.fltDraftHidden)
        : (colDef ? (colDef.hiddenValues || []) : []);
      closePopups();
      runCmd("data.filter_apply", { col, hidden });
    };

    // Ribbon & mini-toolbar selects
    if (q("rib-font-fam")) q("rib-font-fam").onchange = (e) => runCmd("home.font_family", { value: e.target.value });
    if (q("rib-font-sz")) q("rib-font-sz").onchange = (e) => runCmd("home.font_size", { value: Number(e.target.value) });
    if (q("ctx-font")) q("ctx-font").onchange = (e) => runCmd("home.font_family", { value: e.target.value });
    if (q("ctx-font-sz")) q("ctx-font-sz").onchange = (e) => runCmd("home.font_size", { value: Number(e.target.value) });
    if (q("rib-page-size")) q("rib-page-size").onchange = (e) => runCmd("page.size", { value: e.target.value });
    if (q("rib-page-margins")) q("rib-page-margins").onchange = (e) => runCmd("page.margins", { value: e.target.value });
    if (q("zoom-slider")) q("zoom-slider").oninput = (e) => runCmd("view.zoom", { value: Number(e.target.value) }, { silent: true });

    // Formula bar & Name box
    const fInp = q("formula-input");
    if (fInp) {
      const fWrap = q("formula-hl-wrap");
      const fMirror = q("formula-hl-mirror");
      const syncFormulaHl = () => {
        const isFormula = String(fInp.value || "").startsWith("=");
        if (fWrap) fWrap.classList.toggle("hl-active", state.formulaFocused && isFormula);
        if (fMirror) fMirror.innerHTML = highlightFormulaHtml(fInp.value);
        updateRefHighlightsOnGrid(state.formulaFocused ? fInp.value : activeFormulaHighlightText());
      };
      const clearFormulaPending = (commit) => {
        if (state.formulaBlurTimer) { clearTimeout(state.formulaBlurTimer); state.formulaBlurTimer = null; }
        const pend = state.formulaPending;
        state.formulaPending = null;
        if (commit && pend && pend.value !== pend.original) {
          trackPendingCommit((async () => {
            await runCmd("cell.set", { row: pend.target.row, col: pend.target.col, value: pend.value });
          })());
        }
        return pend;
      };
      const commitFormulaBar = (nav) => {
        clearFormulaPending(false);
        const target = state.formulaCell || { row: state.snap.activeRow, col: state.snap.activeCol };
        const value = fInp.value;
        state.formulaCell = null;
        state.fxOriginal = null;
        state.formulaFocused = false;
        cancelFnAc();
        if (nav) optimisticActive(nav.row, nav.col);
        fInp.blur();
        const p = (async () => {
          await runCmd("cell.set", { row: target.row, col: target.col, value });
          if (nav) await runCmd("cell.select", { row: nav.row, col: nav.col }, { silent: true });
        })();
        return trackPendingCommit(p);
      };
      const cancelFormulaBar = () => {
        clearFormulaPending(false);
        const restore = state.fxOriginal != null ? state.fxOriginal : state.snap.activeFormula;
        state.formulaCell = null;
        state.fxOriginal = null;
        state.formulaFocused = false;
        cancelFnAc();
        fInp.value = restore;
        syncFormulaHl();
        fInp.blur();
      };
      fInp.onfocus = () => {
        // Focus restored by render()/focusSnap: keep the in-progress edit.
        if (state.formulaFocused && state.formulaCell) { syncFormulaHl(); return; }
        clearFormulaPending(true);
        if (state.editing) {
          // Seamlessly continue an inline edit in the formula bar.
          const edit = state.editing;
          const edEl = document.getElementById("inline-editor");
          const txt = edEl ? edEl.value : String(edit.text == null ? "" : edit.text);
          state.editing = null;
          cancelFnAc();
          const origCell = state.snap.cells.find((x) => x.row === edit.row && x.col === edit.col);
          state.formulaFocused = true;
          state.formulaCell = { row: edit.row, col: edit.col };
          state.fxOriginal = origCell ? origCell.raw : "";
          if (edEl) edEl.remove();
          fInp.value = txt;
          syncFormulaHl();
          updateFnAutocomplete(fInp, txt);
          updateRefHighlightsOnGrid(txt);
          return;
        }
        state.formulaFocused = true;
        state.formulaCell = { row: state.snap.activeRow, col: state.snap.activeCol };
        state.fxOriginal = fInp.value;
        syncFormulaHl();
      };
      fInp.onblur = () => {
        const target = state.formulaCell;
        const value = fInp.value;
        const original = state.fxOriginal;
        state.formulaFocused = false;
        state.formulaCell = null;
        state.fxOriginal = null;
        if (!target) { syncFormulaHl(); return; }
        // Clicking another cell/control commits the formula bar value to the
        // cell that was active when editing started (never silently drops it).
        clearTimeout(state.formulaBlurTimer);
        const rec = { target, value, original };
        state.formulaPending = rec;
        state.formulaBlurTimer = setTimeout(() => {
          if (state.formulaPending !== rec) return;
          state.formulaPending = null;
          state.formulaBlurTimer = null;
          cancelFnAc();
          if (rec.value !== rec.original) {
            trackPendingCommit((async () => {
              await runCmd("cell.set", { row: target.row, col: target.col, value: rec.value });
            })());
          }
        }, 120);
        syncFormulaHl();
      };
      fInp.oninput = () => {
        syncFormulaHl();
        updateFnAutocomplete(fInp, fInp.value);
      };
      fInp.onkeydown = (e) => {
        if (e.isComposing || e.keyCode === 229) return;
        if (e.key === "F4") {
          e.preventDefault();
          if (cycleRefAbsMode(fInp)) syncFormulaHl();
          return;
        }
        const ac = currentFnAc(fInp);
        if (ac && ac.items && ac.items.length) {
          if (e.key === "ArrowDown") { e.preventDefault(); e.stopPropagation(); ac.idx = (ac.idx + 1) % ac.items.length; renderFnAc(); return; }
          if (e.key === "ArrowUp") { e.preventDefault(); e.stopPropagation(); ac.idx = (ac.idx - 1 + ac.items.length) % ac.items.length; renderFnAc(); return; }
          if (e.key === "Tab" || e.key === "Enter") { e.preventDefault(); e.stopPropagation(); applyFnAutocomplete(ac.items[ac.idx].name); return; }
          if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); cancelFnAc(); return; }
        }
        const target = state.formulaCell || { row: state.snap.activeRow, col: state.snap.activeCol };
        if (e.key === "Enter") {
          e.preventDefault();
          e.stopPropagation();
          commitFormulaBar({ row: e.shiftKey ? Math.max(0, target.row - 1) : target.row + 1, col: target.col });
        } else if (e.key === "Tab") {
          e.preventDefault();
          e.stopPropagation();
          commitFormulaBar({ row: target.row, col: e.shiftKey ? Math.max(0, target.col - 1) : target.col + 1 });
        } else if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          cancelFormulaBar();
        }
      };
      if (q("fx-ok")) q("fx-ok").onclick = () => commitFormulaBar(null);
      if (q("fx-cancel")) q("fx-cancel").onclick = () => cancelFormulaBar();
    }
    if (q("name-box")) q("name-box").onkeydown = (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        const m = q("name-box").value.trim().match(/^([A-Za-z]+)(\d+)$/);
        if (m) {
          let c = 0;
          for (const ch of m[1].toUpperCase()) c = c * 26 + (ch.charCodeAt(0) - 64);
          optimisticActive(Number(m[2]) - 1, c - 1);
          runCmd("cell.select", { row: Number(m[2]) - 1, col: c - 1 }, { silent: true });
        }
      }
    };

    function bindGridCellHandlers() {
      const tbodyEl = document.getElementById("grid-tbody");
      if (!tbodyEl || tbodyEl.dataset.delegated === "1") return;
      tbodyEl.dataset.delegated = "1";
      const cellFromEvent = (e) => {
        const td = e.target && e.target.closest ? e.target.closest("td.cell") : null;
        if (!td || !tbodyEl.contains(td)) return null;
        return { td, r: Number(td.dataset.r), c: Number(td.dataset.c) };
      };
      tbodyEl.addEventListener("mousedown", (e) => {
        const fh = e.target && e.target.closest ? e.target.closest("[data-fill-handle]") : null;
        if (fh) {
          e.stopPropagation();
          e.preventDefault();
          const sr0 = state.snap.selR0, sc0 = state.snap.selC0;
          const sr1 = state.snap.selR1, sc1 = state.snap.selC1;
          let tr1 = sr1, tc1 = sc1;
          const mv = (ev) => {
            const el = document.elementFromPoint(ev.clientX, ev.clientY);
            const td = el && el.closest("td.cell");
            if (!td) return;
            tr1 = Math.max(sr1, Number(td.dataset.r));
            tc1 = Math.max(sc1, Number(td.dataset.c));
            tbodyEl.querySelectorAll("td.cell").forEach((cell) => {
              const cr = Number(cell.dataset.r), cc = Number(cell.dataset.c);
              const inPreview = cr >= sr0 && cr <= tr1 && cc >= sc0 && cc <= tc1;
              cell.classList.toggle("fill-preview", inPreview && (cr > sr1 || cc > sc1));
            });
          };
          const up = () => {
            window.removeEventListener("mousemove", mv);
            window.removeEventListener("mouseup", up);
            tbodyEl.querySelectorAll("td.cell.fill-preview").forEach((c) => c.classList.remove("fill-preview"));
            if (tr1 > sr1 || tc1 > sc1) {
              runCmd("home.fill_series", { sr0, sc0, sr1, sc1, tr1, tc1 });
            }
          };
          window.addEventListener("mousemove", mv);
          window.addEventListener("mouseup", up);
          return;
        }
        if (e.button !== 0) return;
        if (e.target.closest("[data-filter-col]") || e.target.closest("[data-cb-cell]") || e.target.closest("#inline-editor")) return;
        const hit = cellFromEvent(e);
        if (!hit) return;
        const { r, c } = hit;
        if (state.borderDrawMode) {
          closePopups();
          const td = e.target.closest("td.cell");
          if (td && (state.borderDrawMode === "pencil" || state.borderDrawMode === "eraser")) {
            const rect = td.getBoundingClientRect();
            const dt = Math.abs(e.clientY - rect.top);
            const db = Math.abs(rect.bottom - e.clientY);
            const dl = Math.abs(e.clientX - rect.left);
            const dr = Math.abs(rect.right - e.clientX);
            const mn = Math.min(dt, db, dl, dr);
            if (mn <= 8) {
              const edge = mn === dt ? "t" : mn === db ? "b" : mn === dl ? "l" : "r";
              runCmd("home.border_edge", {
                row: r, col: c, edge,
                erase: state.borderDrawMode === "eraser",
                lineStyle: state.borderLineStyle,
                color: state.borderLineColor,
              });
              return;
            }
          }
          state.borderDrawDrag = { r0: r, c0: c, r1: r, c1: c };
          return;
        }
        closePopups();
        if (e.shiftKey) {
          runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol, rowEnd: r, colEnd: c }, { silent: true });
        } else {
          if (state.editing && (state.editing.row !== r || state.editing.col !== c)) {
            commitInlineEdit(null, false);
          }
          state.tabAnchorCol = null;
          state.draggingSel = { r0: r, c0: c, r1: r, c1: c };
          optimisticActive(r, c);
        }
      });
      tbodyEl.addEventListener("mouseover", (e) => {
        if (state.borderDrawDrag) {
          const hit = cellFromEvent(e);
          if (!hit) return;
          state.borderDrawDrag.r1 = hit.r;
          state.borderDrawDrag.c1 = hit.c;
          const sr0 = Math.min(state.borderDrawDrag.r0, hit.r), sr1 = Math.max(state.borderDrawDrag.r0, hit.r);
          const sc0 = Math.min(state.borderDrawDrag.c0, hit.c), sc1 = Math.max(state.borderDrawDrag.c0, hit.c);
          tbodyEl.querySelectorAll("td.cell").forEach((el) => {
            const er = Number(el.dataset.r), ec = Number(el.dataset.c);
            const inside = er >= sr0 && er <= sr1 && ec >= sc0 && ec <= sc1;
            el.classList.toggle("fill-preview", inside);
          });
          return;
        }
        if (!state.draggingSel) return;
        const hit = cellFromEvent(e);
        if (!hit) return;
        const { r, c } = hit;
        if (state.draggingSel.r1 === r && state.draggingSel.c1 === c) return;
        state.draggingSel.r1 = r;
        state.draggingSel.c1 = c;
        const sr0 = Math.min(state.draggingSel.r0, r), sr1 = Math.max(state.draggingSel.r0, r);
        const sc0 = Math.min(state.draggingSel.c0, c), sc1 = Math.max(state.draggingSel.c0, c);
        tbodyEl.querySelectorAll("td.cell").forEach((el) => {
          const er = Number(el.dataset.r), ec = Number(el.dataset.c);
          const inside = er >= sr0 && er <= sr1 && ec >= sc0 && ec <= sc1;
          el.classList.toggle("in-sel", inside && !(er === state.draggingSel.r0 && ec === state.draggingSel.c0));
          el.classList.toggle("sel-top", inside && er === sr0);
          el.classList.toggle("sel-bot", inside && er === sr1);
          el.classList.toggle("sel-left", inside && ec === sc0);
          el.classList.toggle("sel-right", inside && ec === sc1);
        });
      });
      tbodyEl.addEventListener("click", (e) => {
        const fa = e.target && e.target.closest ? e.target.closest("[data-filter-col]") : null;
        if (fa) {
          e.stopPropagation();
          const rect = fa.getBoundingClientRect();
          const col = Number(fa.dataset.filterCol);
          const colDef = (state.snap.filterColumns || []).find((f) => f.col === col);
          closePopups();
          state.fltSearch = "";
          state.fltDraftHidden = new Set((colDef && colDef.hiddenValues) || []);
          state.filterPop = { col, x: rect.left, y: rect.bottom + 2 };
          render();
          return;
        }
        if (e.target.closest("[data-cb-cell]") || e.target.closest("#inline-editor") || e.target.closest("[data-fill-handle]")) return;
        const hit = cellFromEvent(e);
        if (!hit) return;
        const { r, c } = hit;
        if (state.borderDrawMode) return;
        if (state.draggingSel && (state.draggingSel.r0 !== state.draggingSel.r1 || state.draggingSel.c0 !== state.draggingSel.c1)) return;
        if (e.shiftKey || e.detail > 1) return;
        if (!(state.editing && state.editing.row === r && state.editing.col === c)) {
          if (state.editing) commitInlineEdit(null, false);
          else state.editing = null;
        }
        optimisticActive(r, c);
        runCmd("cell.select", { row: r, col: c }, { silent: true });
      });
      tbodyEl.addEventListener("dblclick", (e) => {
        const hit = cellFromEvent(e);
        if (!hit) return;
        const { r, c } = hit;
        if (state.editing) commitInlineEdit(null, false);
        const cell = state.snap.cells.find((x) => x.row === r && x.col === c);
        if (cell && cell.spillOrigin) {
          optimisticActive(r, c);
          showToast(t("spill_readonly", { origin: cell.spillOrigin }));
          return;
        }
        optimisticActive(r, c);
        state.tabAnchorCol = null;
        state.editing = { row: r, col: c, text: cell ? cell.raw : "" };
        cancelFnAc();
        render();
        const ed = q("inline-editor");
        if (ed) {
          ed.focus();
          ed.setSelectionRange(ed.value.length, ed.value.length);
          updateRefHighlightsOnGrid(ed.value);
        }
      });
      tbodyEl.addEventListener("contextmenu", (e) => {
        const rowHdr = e.target && e.target.closest ? e.target.closest("th.row-hdr[data-row-hdr]") : null;
        if (rowHdr) {
          e.preventDefault();
          state.ctxMenu = { x: e.clientX, y: e.clientY, kind: "row", index: Number(rowHdr.dataset.rowHdr) };
          render();
          return;
        }
        const hit = cellFromEvent(e);
        if (!hit) return;
        const { r, c } = hit;
        e.preventDefault();
        const snap = state.snap;
        const insideSel = snap && r >= snap.selR0 && r <= snap.selR1 && c >= snap.selC0 && c <= snap.selC1;
        if (insideSel) {
          state.ctxMenu = { x: e.clientX, y: e.clientY };
          render();
          return;
        }
        optimisticActive(r, c);
        runCmd("cell.select", { row: r, col: c }, { silent: true }).then(() => {
          state.ctxMenu = { x: e.clientX, y: e.clientY };
          render();
        });
      });
      tbodyEl.addEventListener("change", (e) => {
        const cb = e.target && e.target.closest ? e.target.closest("[data-cb-cell]") : null;
        if (!cb) return;
        const [r, c] = cb.dataset.cbCell.split(":").map(Number);
        runCmd("cell.toggle_checkbox", { row: r, col: c });
      });
    }
    bindGridCellHandlers();
    const theadElForCtx = q("grid-thead");
    if (theadElForCtx) {
      theadElForCtx.addEventListener("contextmenu", (e) => {
        const colHdr = e.target && e.target.closest ? e.target.closest("th.col-hdr[data-col-hdr]") : null;
        if (!colHdr) return;
        e.preventDefault();
        state.ctxMenu = { x: e.clientX, y: e.clientY, kind: "col", index: Number(colHdr.dataset.colHdr) };
        render();
      });
    }

    const ed = q("inline-editor");
    if (ed) {
      ed.oninput = () => {
        if (state.editing) state.editing.text = ed.value;
        updateFnAutocomplete(ed, ed.value);
        updateRefHighlightsOnGrid(ed.value);
      };
      ed.onkeydown = (e) => {
        e.stopPropagation();
        if (e.isComposing || e.keyCode === 229) return;
        if (e.key === "F4") {
          e.preventDefault();
          cycleRefAbsMode(ed);
          return;
        }
        const ac = currentFnAc(ed);
        if (ac && ac.items && ac.items.length) {
          if (e.key === "ArrowDown") { e.preventDefault(); ac.idx = (ac.idx + 1) % ac.items.length; renderFnAc(); return; }
          if (e.key === "ArrowUp") { e.preventDefault(); ac.idx = (ac.idx - 1 + ac.items.length) % ac.items.length; renderFnAc(); return; }
          if (e.key === "Tab" || e.key === "Enter") { e.preventDefault(); applyFnAutocomplete(ac.items[ac.idx].name); return; }
          if (e.key === "Escape") { e.preventDefault(); cancelFnAc(); return; }
        }
        const edit = state.editing;
        if (!edit) return;
        if (e.key === "Enter") {
          e.preventDefault();
          const { row, col } = edit;
          const nextCol = e.shiftKey ? col : (state.tabAnchorCol != null ? state.tabAnchorCol : col);
          const nextRow = e.shiftKey ? Math.max(0, row - 1) : row + 1;
          state.tabAnchorCol = null;
          commitInlineEdit({ row: nextRow, col: nextCol }, true);
        } else if (e.key === "Tab") {
          e.preventDefault();
          const { row, col } = edit;
          if (state.tabAnchorCol == null) state.tabAnchorCol = col;
          const nextCol = e.shiftKey ? Math.max(0, col - 1) : col + 1;
          commitInlineEdit({ row, col: nextCol }, true);
        } else if (e.key === "Escape") {
          e.preventDefault();
          cancelInlineEdit();
        }
      };
      ed.onblur = () => {
        const edit = state.editing;
        if (!edit) return;
        setTimeout(() => {
          if (state.editing !== edit) return;
          if (!ed.isConnected || document.getElementById("inline-editor") !== ed) return;
          const ae = document.activeElement;
          if (ae && (ae.id === "inline-editor" || ae.id === "formula-input")) return;
          commitInlineEdit(null, true);
          cancelFnAc();
        }, 120);
      };
    }

    // Column drag-to-resize + double-click AutoFit (UX5)
    document.querySelectorAll("[data-resize-col]").forEach((el) => {
      const col = Number(el.dataset.resizeCol);
      el.ondblclick = (e) => { e.stopPropagation(); runCmd("home.autofit_col", { col }); };
      el.onmousedown = (e) => {
        e.stopPropagation();
        e.preventDefault();
        const startX = e.clientX;
        const startW = state.snap.colWidths[col] || 96;
        const cols = document.querySelectorAll(".grid-table colgroup col");
        const colEl = cols[col + 1];
        let lastW = startW;
        const mv = (ev) => {
          lastW = Math.max(42, Math.min(480, Math.round(startW + (ev.clientX - startX))));
          if (colEl) colEl.style.width = `${lastW}px`;
        };
        const up = () => {
          window.removeEventListener("mousemove", mv);
          window.removeEventListener("mouseup", up);
          if (lastW !== startW) runCmd("home.set_col_width", { col, width: lastW }, { silent: true });
        };
        window.addEventListener("mousemove", mv);
        window.addEventListener("mouseup", up);
      };
    });

    // Sheet tabs
    document.querySelectorAll("[data-sheet]").forEach((el) => {
      el.onclick = () => { state.sheetListOpen = false; runCmd("sheet.select", { name: el.dataset.sheet }, { silent: true }); };
      el.ondblclick = () => {
        const next = window.prompt(t("rename_prompt"), el.dataset.sheet);
        if (next && next.trim()) runCmd("sheet.rename", { oldName: el.dataset.sheet, newName: next.trim() });
      };
    });
    if (q("btn-sheet-list")) q("btn-sheet-list").onclick = (e) => { e.stopPropagation(); state.sheetListOpen = !state.sheetListOpen; render(); };
    if (q("btn-sheet-prev")) q("btn-sheet-prev").onclick = () => {
      const idx = state.snap.sheets.findIndex((x) => x.name === state.snap.activeSheet);
      if (idx > 0) runCmd("sheet.select", { name: state.snap.sheets[idx - 1].name }, { silent: true });
    };
    if (q("btn-sheet-next")) q("btn-sheet-next").onclick = () => {
      const idx = state.snap.sheets.findIndex((x) => x.name === state.snap.activeSheet);
      if (idx >= 0 && idx < state.snap.sheets.length - 1) runCmd("sheet.select", { name: state.snap.sheets[idx + 1].name }, { silent: true });
    };

    // PR diff per-cell buttons
    document.querySelectorAll("[data-pr-accept]").forEach((el) => el.onclick = () => { const [sheet, addr] = el.dataset.prAccept.split("|"); runCmd("review.pr_accept_cell", { sheet, addr }); });
    document.querySelectorAll("[data-pr-reject]").forEach((el) => el.onclick = () => { const [sheet, addr] = el.dataset.prReject.split("|"); runCmd("review.pr_reject_cell", { sheet, addr }); });

    // Jump to cell
    document.querySelectorAll("[data-jump-cell]").forEach((el) => el.onclick = () => {
      const [sheet, addr] = el.dataset.jumpCell.split("!");
      const m = addr.match(/^([A-Za-z]+)(\d+)$/);
      if (m) {
        let c = 0;
        for (const ch of m[1].toUpperCase()) c = c * 26 + (ch.charCodeAt(0) - 64);
        state.modal = null;
        optimisticActive(Number(m[2]) - 1, c - 1);
        runCmd("cell.select", { sheet, row: Number(m[2]) - 1, col: c - 1 });
      }
    });

    // Backstage controls
    if (q("bs-search")) q("bs-search").oninput = (e) => { state.recentQuery = e.target.value; render(); q("bs-search").focus(); };
    document.querySelectorAll("[data-pin-path]").forEach((el) => el.onclick = () => runCmd("file.pin_recent", { path: el.dataset.pinPath }));
    document.querySelectorAll("[data-open-recent]").forEach((el) => el.onclick = () => { state.backstage = false; runCmd("file.open", { path: el.dataset.openRecent }); });
    document.querySelectorAll("[data-set-theme]").forEach((el) => el.onclick = () => runCmd("view.theme", { theme: el.dataset.setTheme }));
    document.querySelectorAll("[data-set-lang]").forEach((el) => el.onclick = () => runCmd("settings.language", { code: el.dataset.setLang }));
    // Live Options persistence (never resets when switching categories)
    document.querySelectorAll("[data-opt-field]").forEach((el) => {
      el.onchange = () => {
        const field = el.dataset.optField;
        let val;
        if (el.type === "checkbox") val = el.checked;
        else if (el.dataset.optType === "num") val = Math.round(Number(el.value) || 0);
        else if (el.dataset.optType === "float") val = Number(el.value) || 0.001;
        else val = el.value;
        runCmd("settings.save", { [field]: val }, { silent: true });
      };
    });
    document.querySelectorAll("[data-opt-ribbon]").forEach((el) => {
      el.onchange = () => {
        const cur = new Set(state.snap.settings.hiddenRibbonTabs || []);
        if (el.checked) cur.delete(el.dataset.optRibbon);
        else cur.add(el.dataset.optRibbon);
        runCmd("settings.save", { hiddenRibbonTabs: Array.from(cur) }, { silent: true });
      };
    });
    document.querySelectorAll("[data-opt-qat]").forEach((el) => {
      el.onchange = () => {
        const cur = new Set(state.snap.settings.hiddenQatItems || []);
        if (el.checked) cur.delete(el.dataset.optQat);
        else cur.add(el.dataset.optQat);
        runCmd("settings.save", { hiddenQatItems: Array.from(cur) }, { silent: true });
      };
    });
    if (q("btn-save-options")) q("btn-save-options").onclick = () => {
      const payload = {};
      document.querySelectorAll("[data-opt-field]").forEach((el) => {
        const field = el.dataset.optField;
        if (el.type === "checkbox") payload[field] = el.checked;
        else if (el.dataset.optType === "num") payload[field] = Math.round(Number(el.value) || 0);
        else if (el.dataset.optType === "float") payload[field] = Number(el.value) || 0.001;
        else payload[field] = el.value;
      });
      if (Object.keys(payload).length) {
        runCmd("settings.save", payload);
      } else {
        showToast(t("opt_saved"));
      }
      state.backstage = false;
      render();
    };
    if (q("btn-apply-print")) q("btn-apply-print").onclick = async () => {
      await runCmd("page.orientation", { value: q("pr-orient").value }, { silent: true });
      await runCmd("page.size", { value: q("pr-size").value }, { silent: true });
      await runCmd("page.margins", { value: q("pr-margins").value }, { silent: true });
      await runCmd("page.scale", { value: Number(q("pr-scale").value) }, { silent: true });
      await runCmd("insert.header_footer", { header: q("pr-header").value, footer: q("pr-footer").value });
      window.print();
    };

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
    if (q("fmt-pattern-color")) q("fmt-pattern-color").oninput = (e) => { if (state.fmtDraft) { state.fmtDraft.patternColor = e.target.value.toUpperCase(); render(); } };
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

    // Classic Paste Special dialog
    document.querySelectorAll("input[name='ps-mode']").forEach((el) => el.onchange = () => { state.psDraft.mode = el.value; });
    document.querySelectorAll("input[name='ps-op']").forEach((el) => el.onchange = () => { state.psDraft.operation = el.value; });
    if (q("ps-skip-blanks")) q("ps-skip-blanks").onchange = (e) => { state.psDraft.skipBlanks = e.target.checked; };
    if (q("ps-transpose")) q("ps-transpose").onchange = (e) => { state.psDraft.transpose = e.target.checked; };
    if (q("btn-apply-ps")) q("btn-apply-ps").onclick = () => {
      const ps = { ...state.psDraft };
      state.modal = null;
      state.copyRange = null;
      runCmd("home.paste", ps);
    };

    // Data Validation config & error dialogs
    if (q("dv-kind")) {
      const syncDvFields = () => {
        const isList = q("dv-kind").value === "list";
        if (q("dv-op-wrap")) q("dv-op-wrap").style.display = isList ? "none" : "";
        if (q("dv-f2-wrap")) q("dv-f2-wrap").style.display = isList ? "none" : "";
      };
      q("dv-kind").onchange = syncDvFields;
      syncDvFields();
    }
    if (q("btn-save-dv")) q("btn-save-dv").onclick = () => {
      const kind = q("dv-kind").value;
      const p = {
        kind,
        operator: kind === "list" ? "" : q("dv-op").value,
        formula1: q("dv-f1").value,
        formula2: kind === "list" ? "" : q("dv-f2").value,
        showDropdown: q("dv-dropdown").checked,
        errorMessage: q("dv-err-msg").value,
      };
      state.modal = null;
      runCmd("data.validation_set", p);
    };
    if (q("btn-dv-retry")) q("btn-dv-retry").onclick = () => {
      const ev = state.dvError;
      state.modal = null;
      state.dvError = null;
      if (ev) {
        state.editing = { row: ev.row, col: ev.col, text: ev.attempted };
        render();
        const ed = q("inline-editor");
        if (ed) { ed.focus(); ed.select(); }
      } else {
        render();
      }
    };
    const cancelDvErr = () => {
      state.modal = null;
      state.dvError = null;
      state.dvHelpOpen = false;
      render();
    };
    if (q("btn-dv-cancel")) q("btn-dv-cancel").onclick = cancelDvErr;
    if (q("btn-dv-cancel-x")) q("btn-dv-cancel-x").onclick = cancelDvErr;
    if (q("btn-dv-help")) q("btn-dv-help").onclick = () => { state.dvHelpOpen = !state.dvHelpOpen; render(); };

    // Insert Function modal
    if (q("fn-search-inp")) q("fn-search-inp").oninput = (e) => { state.fnQuery = e.target.value; loadFunctions(); };
    document.querySelectorAll("[data-fn-cat]").forEach((el) => el.onclick = () => { state.fnCat = el.dataset.fnCat; loadFunctions(); });
    document.querySelectorAll("[data-fn-pick]").forEach((el) => el.onclick = () => { state.fnSelected = el.dataset.fnPick; render(); });
    if (q("btn-insert-fn")) q("btn-insert-fn").onclick = () => {
      const name = state.fnSelected;
      state.modal = null;
      runCmd("formulas.insert_fn", { formula: `=${name}()` });
    };

    // Command Search palette
    if (q("pal-inp")) q("pal-inp").oninput = (e) => { state.paletteQuery = e.target.value; render(); q("pal-inp").focus(); };
    document.querySelectorAll("[data-pal-cmd]").forEach((el) => el.onclick = () => { state.modal = null; runCmd(el.dataset.palCmd, {}); });

    // Find & Replace
    if (q("btn-find-go")) q("btn-find-go").onclick = async () => {
      state.findQuery = q("find-inp").value;
      state.findMatches = await invoke("find_in_workbook", { query: state.findQuery, caseSensitive: false });
      render();
    };
    if (q("btn-repl-one")) q("btn-repl-one").onclick = async () => {
      const res = await invoke("replace_in_workbook", { find: q("find-inp").value, replace: q("repl-inp").value, all: false });
      state.snap = res.snapshot; showToast(res.message); render();
    };
    if (q("btn-repl-all")) q("btn-repl-all").onclick = async () => {
      const res = await invoke("replace_in_workbook", { find: q("find-inp").value, replace: q("repl-inp").value, all: true });
      state.snap = res.snapshot; showToast(res.message); render();
    };

    // Comment / Link / Names / Goal Seek
    if (q("btn-save-comment")) q("btn-save-comment").onclick = () => { const t = q("comment-txt").value; state.modal = null; runCmd("review.comment_add", { text: t }); };
    if (q("btn-apply-textcols")) q("btn-apply-textcols").onclick = () => {
      const choice = q("textcols-delim") ? q("textcols-delim").value : "comma";
      const delimiter = { tab: "\t", comma: ",", semicolon: ";", space: " " }[choice] || ",";
      state.modal = null;
      runCmd("data.text_to_columns", { delimiter }, {});
    };
    if (q("btn-save-link")) q("btn-save-link").onclick = () => { const text = q("link-text").value, url = q("link-url").value; state.modal = null; runCmd("insert.link", { text, url }); };
    if (q("btn-add-name")) q("btn-add-name").onclick = () => runCmd("formulas.define_name", { name: q("nr-name").value, refersTo: q("nr-ref").value });
    if (q("btn-run-gs")) q("btn-run-gs").onclick = () => {
      const p = { targetCell: q("gs-target").value, targetValue: Number(q("gs-value").value), changingCell: q("gs-change").value };
      state.modal = null;
      runCmd("data.goal_seek", p);
    };

    // Pivot pane controls
    if (q("btn-rebuild-pivot")) q("btn-rebuild-pivot").onclick = () => {
      runCmd("insert.pivot", { rowField: q("pv-row-field").value, aggregation: q("pv-agg").value, valueFields: state.snap.pivot.valueFields });
    };
    document.querySelectorAll("[data-pv-remove]").forEach((el) => el.onclick = () => {
      const vf = state.snap.pivot.valueFields.filter((v) => v !== el.dataset.pvRemove);
      runCmd("data.pivot_config", { valueFields: vf });
    });
    document.querySelectorAll("[data-pv-toggle]").forEach((el) => {
      el.onchange = () => {
        const pv = state.snap.pivot;
        const field = el.dataset.pvToggle;
        const checked = [...document.querySelectorAll("[data-pv-toggle]")].filter((x) => x.checked).map((x) => x.dataset.pvToggle);
        let rowField = pv.rowField;
        let valueFields = (pv.valueFields || []).filter((v) => v !== field);
        if (el.checked) {
          if (field !== rowField && !valueFields.includes(field)) valueFields.push(field);
        } else if (field === rowField) {
          const candidates = checked.filter((f) => f !== field);
          if (candidates.length) {
            rowField = candidates[0];
            valueFields = valueFields.filter((v) => v !== rowField);
          } else {
            rowField = field;
          }
        }
        runCmd("data.pivot_config", { rowField, valueFields, aggregation: pv.aggregation });
      };
    });

    // Scroll sync + live virtualized row windowing
    const gs = q("grid-scroll"), thumb = q("h-scroll-thumb");
    if (gs) {
      if (state.gridScrollTop && gs.scrollTop !== state.gridScrollTop) gs.scrollTop = state.gridScrollTop;
      if (state.gridScrollLeft && gs.scrollLeft !== state.gridScrollLeft) gs.scrollLeft = state.gridScrollLeft;
      let scrollRaf = 0;
      const sync = () => {
        if (thumb) {
          const max = Math.max(1, gs.scrollWidth - gs.clientWidth);
          const pct = Math.min(1, gs.scrollLeft / max);
          thumb.style.left = `${pct * 68}%`;
        }
        state.gridScrollTop = gs.scrollTop;
        state.gridScrollLeft = gs.scrollLeft;
        const rulerTopMove = document.getElementById("ruler-top-inner");
        if (rulerTopMove) rulerTopMove.style.transform = `translateX(-${gs.scrollLeft}px)`;
        const rulerLeftMove = document.getElementById("ruler-left-inner");
        if (rulerLeftMove) rulerLeftMove.style.transform = `translateY(-${gs.scrollTop}px)`;
        if (!scrollRaf && state.virtualMeta && state.snap) {
          scrollRaf = requestAnimationFrame(() => {
            scrollRaf = 0;
            const vm = state.virtualMeta;
            const viewH = gs.clientHeight || 640;
            const viewW = gs.clientWidth || 1280;
            const rw = vm.rowMetrics
              ? vm.rowMetrics.rowWindow(gs.scrollTop, viewH, vm.overscanRows)
              : { rStart: Math.max(0, Math.floor(gs.scrollTop / vm.rowH) - vm.overscanRows), rEnd: Math.min(vm.numRows - 1, Math.ceil((gs.scrollTop + viewH) / vm.rowH) + vm.overscanRows) };
            const newStart = rw.rStart;
            const newEnd = rw.rEnd;
            const cw = computeColWindow(gs.scrollLeft, viewW, vm.colLeft, vm.colWArr, vm.numCols, vm.freezeCols, vm.overscanCols);
            const rowMoved = Math.abs(newStart - state.lastRStart) >= 2 || Math.abs(newEnd - state.lastREnd) >= 2;
            const colMoved = cw.cStart !== state.lastCStart || cw.cEnd !== state.lastCEnd;
            const s = state.snap;
            const hiddenRows = new Set(s.hiddenRows || []);
            const hiddenCols = new Set(s.hiddenCols || []);
            if (rowMoved || colMoved) {
              state.lastRStart = newStart;
              state.lastREnd = newEnd;
              state.lastCStart = cw.cStart;
              state.lastCEnd = cw.cEnd;
              if (colMoved) {
                const colgroupEl = document.getElementById("grid-colgroup");
                const theadEl = document.getElementById("grid-thead");
                if (colgroupEl) colgroupEl.innerHTML = buildGridColgroupHtml(s.settings.showHeadings, vm.freezeCols, vm.colWArr, cw.cStart, cw.cEnd, cw.leftSpacerW, cw.rightSpacerW, hiddenCols);
                if (theadEl) theadEl.innerHTML = buildGridTheadHtml(s, vm.freezeCols, vm.colWArr, cw.cStart, cw.cEnd, cw.leftSpacerW, cw.rightSpacerW, hiddenCols);
              }
              const tbodyEl = document.getElementById("grid-tbody");
              if (tbodyEl) {
                const map = cellMap();
                const hlRanges = extractFormulaRefRanges(activeFormulaHighlightText());
                tbodyEl.innerHTML = buildGridRowsHtml(s, map, hiddenRows, hiddenCols, vm.numRows, vm.numCols, newStart, newEnd, cw.cStart, cw.cEnd, vm.freezeCols, vm.colWArr, cw.leftSpacerW, cw.rightSpacerW, vm.scale, vm.rowMetrics, hlRanges);
              }
              const rulerTopInner = document.getElementById("ruler-top-inner");
              const rulerLeftInner = document.getElementById("ruler-left-inner");
              if (rulerTopInner || rulerLeftInner) {
                const ticks = buildRulerTicksHtml(s, vm.totalTableW, vm.rowMetrics, vm.scale, gs.scrollLeft, gs.scrollTop, viewW, viewH);
                if (rulerTopInner) {
                  rulerTopInner.innerHTML = ticks.top;
                  rulerTopInner.style.transform = `translateX(-${gs.scrollLeft}px)`;
                }
                if (rulerLeftInner) {
                  rulerLeftInner.innerHTML = ticks.left;
                  rulerLeftInner.style.transform = `translateY(-${gs.scrollTop}px)`;
                }
              }
            }
            const traceActive = s.traceMode && s.traceMode !== "none";
            const copyActive = !!(state.copyRange && state.copyRange.sheet === s.activeSheet);
            if (traceActive || copyActive) drawTraceArrows();
          });
        }
      };
      gs.onscroll = sync;
      if (thumb) {
        const max = Math.max(1, gs.scrollWidth - gs.clientWidth);
        thumb.style.left = `${Math.min(1, gs.scrollLeft / max) * 68}%`;
      }
    }

    // Chart selection, live move and 8-way resize
    const MIN_CHART_W = 240, MIN_CHART_H = 150;
    const clampVal = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
    const selectChart = (id) => {
      state.selectedChart = id;
      document.querySelectorAll(".chart-card").forEach((el) => {
        el.classList.toggle("selected", Number(el.dataset.chartId) === id);
      });
    };
    document.querySelectorAll("[data-chart-move]").forEach((card) => {
      card.onmousedown = (e) => {
        if (e.button !== 0) return;
        const id = Number(card.dataset.chartMove);
        selectChart(id);
        if (e.target.closest("[data-chart-resize], select, button, input, textarea, option")) return;
        const ch = state.snap.charts.find((x) => x.id === id);
        if (!ch) return;
        e.preventDefault();
        const sx = e.clientX, sy = e.clientY, ox = ch.x, oy = ch.y;
        let moved = false, nx = ox, ny = oy;
        card.classList.add("chart-moving");
        const mv = (ev) => {
          const dx = ev.clientX - sx, dy = ev.clientY - sy;
          if (!moved && Math.abs(dx) <= 1 && Math.abs(dy) <= 1) return;
          moved = true;
          nx = Math.max(0, ox + dx);
          ny = Math.max(0, oy + dy);
          card.style.left = `${nx}px`;
          card.style.top = `${ny}px`;
        };
        const up = () => {
          window.removeEventListener("mousemove", mv);
          window.removeEventListener("mouseup", up);
          card.classList.remove("chart-moving");
          if (!moved) return;
          const fx = Math.round(nx), fy = Math.round(ny);
          if (fx !== Math.round(ox) || fy !== Math.round(oy)) {
            runCmd("insert.chart_move", { id, x: fx, y: fy }, { silent: true });
          } else {
            card.style.left = `${ox}px`;
            card.style.top = `${oy}px`;
          }
        };
        window.addEventListener("mousemove", mv);
        window.addEventListener("mouseup", up);
      };
    });
    document.querySelectorAll("[data-chart-resize]").forEach((handle) => {
      handle.onmousedown = (e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        e.stopPropagation();
        const id = Number(handle.dataset.chartResize);
        const dir = String(handle.dataset.resizeDir || "se");
        const card = document.querySelector(`[data-chart-id="${id}"]`);
        const ch = state.snap.charts.find((x) => x.id === id);
        if (!card || !ch) return;
        selectChart(id);
        const sx = e.clientX, sy = e.clientY;
        const ox = ch.x, oy = ch.y, ow = ch.w, oh = ch.h;
        const right = ox + ow, bottom = oy + oh;
        const cursor = (handle.style.cursor || "nwse-resize");
        let changed = false;
        let next = { x: ox, y: oy, w: ow, h: oh };
        document.body.style.cursor = cursor;
        card.style.cursor = cursor;
        card.classList.add("chart-resizing");
        const mv = (ev) => {
          const dx = ev.clientX - sx, dy = ev.clientY - sy;
          if (!changed && Math.abs(dx) <= 1 && Math.abs(dy) <= 1) return;
          changed = true;
          let x = ox, y = oy, w = ow, h = oh;
          if (dir.includes("e")) w = Math.max(MIN_CHART_W, ow + dx);
          if (dir.includes("s")) h = Math.max(MIN_CHART_H, oh + dy);
          if (dir.includes("w")) {
            x = clampVal(ox + dx, 0, right - MIN_CHART_W);
            w = right - x;
          }
          if (dir.includes("n")) {
            y = clampVal(oy + dy, 0, bottom - MIN_CHART_H);
            h = bottom - y;
          }
          next = { x, y, w, h };
          card.style.left = `${x}px`;
          card.style.top = `${y}px`;
          card.style.width = `${w}px`;
          card.style.height = `${h}px`;
        };
        const up = () => {
          window.removeEventListener("mousemove", mv);
          window.removeEventListener("mouseup", up);
          document.body.style.cursor = "";
          card.style.cursor = "";
          card.classList.remove("chart-resizing");
          if (!changed) return;
          runCmd("insert.chart_move", {
            id,
            x: Math.round(next.x),
            y: Math.round(next.y),
            w: Math.round(next.w),
            h: Math.round(next.h),
          }, { silent: true });
        };
        window.addEventListener("mousemove", mv);
        window.addEventListener("mouseup", up);
      };
    });

    // Chart type switcher
    document.querySelectorAll("[data-chart-type]").forEach((sel) => {
      sel.onchange = (e) => {
        e.stopPropagation();
        const id = Number(sel.dataset.chartType);
        runCmd("insert.chart_move", { id, chartType: sel.value }, { silent: true });
      };
    });

    // Chart inline title rename on double-click
    document.querySelectorAll("[data-chart-title]").forEach((sp) => {
      sp.ondblclick = (e) => {
        e.stopPropagation();
        const id = Number(sp.dataset.chartTitle);
        const cur = sp.textContent || "";
        const inp = document.createElement("input");
        inp.className = "chart-title-inp";
        inp.value = cur;
        sp.replaceWith(inp);
        inp.focus();
        inp.select();
        let committed = false;
        const commit = () => {
          if (committed) return;
          committed = true;
          const v = inp.value.trim();
          if (v && v !== cur) runCmd("insert.chart_move", { id, title: v }, { silent: true });
          else render();
        };
        inp.onkeydown = (ev) => {
          if (ev.key === "Enter") { ev.preventDefault(); commit(); }
          if (ev.key === "Escape") { committed = true; render(); }
        };
        inp.onblur = commit;
      };
    });

    // Draw freehand strokes
    const ov = q("draw-overlay");
    if (ov && ov.classList.contains("active")) {
      ov.onmousedown = (e) => {
        const rect = ov.getBoundingClientRect();
        const pts = [[e.clientX - rect.left, e.clientY - rect.top]];
        const line = document.createElementNS("http://www.w3.org/2000/svg", "polyline");
        line.setAttribute("fill", "none");
        line.setAttribute("stroke", state.snap.drawColor);
        line.setAttribute("stroke-width", state.snap.drawTool === "highlighter" ? "10" : "2.4");
        line.setAttribute("opacity", state.snap.drawTool === "highlighter" ? "0.35" : "0.95");
        ov.appendChild(line);
        const mv = (ev) => {
          pts.push([ev.clientX - rect.left, ev.clientY - rect.top]);
          line.setAttribute("points", pts.map((p) => `${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(" "));
        };
        const up = () => {
          window.removeEventListener("mousemove", mv);
          window.removeEventListener("mouseup", up);
          runCmd("draw.stroke_add", { points: pts, width: state.snap.drawTool === "highlighter" ? 10 : 2.4 }, { silent: true });
        };
        window.addEventListener("mousemove", mv);
        window.addEventListener("mouseup", up);
      };
    }

    // Expose hook for automated E2E verification
    window.__CG_APP__ = { state, runCmd, openXray, render, openFormatCellsModal };
    drawTraceArrows();
  }

  function drawTraceArrows() {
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

  document.addEventListener("mousedown", (e) => {
    if (state.selectedChart == null) return;
    if (e.target && e.target.closest && e.target.closest(".chart-card")) return;
    state.selectedChart = null;
    document.querySelectorAll(".chart-card.selected").forEach((el) => el.classList.remove("selected"));
  });

  document.addEventListener("click", (e) => {
    if ((state.filterPop || state.ctxMenu || state.colorPop || state.borderPop || state.numFmtPop || state.freezePop || state.mergePop || state.pastePop || state.dvPop || state.sheetListOpen) &&
        !e.target.closest(".color-pop") &&
        !e.target.closest(".filter-pop") &&
        !e.target.closest(".flt-submenu") &&
        !e.target.closest(".paste-gallery-pop") &&
        !e.target.closest(".dv-dropdown") &&
        !e.target.closest("[data-dv-open]") &&
        !e.target.closest(".border-pop") &&
        !e.target.closest(".border-submenu") &&
        !e.target.closest(".numfmt-pop") &&
        !e.target.closest(".menu-pop") &&
        !e.target.closest(".ctx-wrap") &&
        !e.target.closest("[data-filter-col]") &&
        !e.target.closest("[data-open-color]") &&
        !e.target.closest("[data-open-border]") &&
        !e.target.closest("[data-open-numfmt]") &&
        !e.target.closest("[data-open-freeze]") &&
        !e.target.closest("[data-open-merge]") &&
        !e.target.closest("[data-open-paste]") &&
        !e.target.closest("#btn-sheet-list")) {
      closePopups();
      render();
    }
  });

  // Global keyboard shortcuts
  window.addEventListener("keydown", async (e) => {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === "Escape") {
      if (state.editing) { cancelInlineEdit(); return; }
      if (state.fnAc) { cancelFnAc(); return; }
      if (state.ctxMenu || state.colorPop || state.borderPop || state.borderSubmenu || state.numFmtPop || state.freezePop || state.mergePop || state.pastePop || state.dvPop || state.filterPop || state.sheetListOpen) { closePopups(); render(); return; }
      if (state.borderDrawMode) { state.borderDrawMode = null; state.borderDrawDrag = null; render(); return; }
      if (state.copyRange) { state.copyRange = null; drawTraceArrows(); return; }
      if (state.modal) { state.modal = null; render(); return; }
      if (state.backstage) { state.backstage = false; render(); return; }
    }
    const tag = (e.target && e.target.tagName) || "";
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
    if (state.backstage || state.modal) return;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") { e.preventDefault(); state.modal = "palette"; state.commands = await invoke("list_commands"); render(); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") { e.preventDefault(); state.modal = "find"; render(); return; }
    if ((e.ctrlKey || e.metaKey) && e.key === "1") { e.preventDefault(); openFormatCellsModal("Number"); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
      e.preventDefault();
      runCmd("cell.select", { row: 0, col: 0, rowEnd: 31, colEnd: 15 }, { silent: true });
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") { e.preventDefault(); runCmd("file.save", {}); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "o") { e.preventDefault(); runCmd("file.open", {}); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") { e.preventDefault(); runCmd("home.undo", {}); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "y") { e.preventDefault(); runCmd("home.redo", {}); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "c") {
      e.preventDefault();
      state.copyRange = { sheet: state.snap.activeSheet, r0: state.snap.selR0, c0: state.snap.selC0, r1: state.snap.selR1, c1: state.snap.selC1 };
      const syncTsv = buildSelectionTsv();
      if (syncTsv) { state.lastCopyTsv = normalizeTsv(syncTsv); writeOsClipboard(syncTsv); }
      runCmd("home.copy", {});
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "x") {
      e.preventDefault();
      state.copyRange = { sheet: state.snap.activeSheet, r0: state.snap.selR0, c0: state.snap.selC0, r1: state.snap.selR1, c1: state.snap.selC1 };
      const syncTsv = buildSelectionTsv();
      if (syncTsv) { state.lastCopyTsv = normalizeTsv(syncTsv); writeOsClipboard(syncTsv); }
      runCmd("home.cut", {});
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "v") {
      e.preventDefault();
      state.copyRange = null;
      runCmd("home.paste", {});
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "b") { e.preventDefault(); runCmd("home.bold", {}); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "i") { e.preventDefault(); runCmd("home.italic", {}); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "u") { e.preventDefault(); runCmd("home.underline", {}); return; }
    if (e.key === "F2") {
      e.preventDefault();
      const ac = activeCell();
      if (ac && ac.spillOrigin) { showToast(t("spill_readonly", { origin: ac.spillOrigin })); return; }
      state.tabAnchorCol = null;
      state.editing = { row: state.snap.activeRow, col: state.snap.activeCol, text: ac ? ac.raw : "" };
      cancelFnAc();
      render();
      const ed = document.getElementById("inline-editor");
      if (ed) { ed.focus(); ed.setSelectionRange(ed.value.length, ed.value.length); updateRefHighlightsOnGrid(ed.value); }
      return;
    }
    if (e.key === "F9") { e.preventDefault(); openXray("trace"); return; }
    if (e.key === "Delete") { e.preventDefault(); runCmd("home.clear_contents", {}); return; }
    if (e.key === "Enter") {
      e.preventDefault();
      const nextRow = e.shiftKey ? Math.max(0, state.snap.activeRow - 1) : state.snap.activeRow + 1;
      const nextCol = e.shiftKey ? state.snap.activeCol : (state.tabAnchorCol != null ? state.tabAnchorCol : state.snap.activeCol);
      state.tabAnchorCol = null;
      optimisticActive(nextRow, nextCol);
      runCmd("cell.select", { row: nextRow, col: nextCol }, { silent: true });
      return;
    }
    if (e.key === "Tab") {
      e.preventDefault();
      if (state.tabAnchorCol == null) state.tabAnchorCol = state.snap.activeCol;
      const nextCol = e.shiftKey ? Math.max(0, state.snap.activeCol - 1) : state.snap.activeCol + 1;
      optimisticActive(state.snap.activeRow, nextCol);
      runCmd("cell.select", { row: state.snap.activeRow, col: nextCol }, { silent: true });
      return;
    }
    if (e.key === "Home") { e.preventDefault(); state.tabAnchorCol = null; const r = e.ctrlKey ? 0 : state.snap.activeRow; optimisticActive(r, 0); runCmd("cell.select", { row: r, col: 0 }, { silent: true }); return; }
    if (e.key === "End") { e.preventDefault(); state.tabAnchorCol = null; optimisticActive(state.snap.activeRow, 15); runCmd("cell.select", { row: state.snap.activeRow, col: 15 }, { silent: true }); return; }
    if (e.shiftKey && e.key === "ArrowDown") { e.preventDefault(); runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol, rowEnd: Math.min(31, state.snap.selR1 + 1), colEnd: state.snap.selC1 }, { silent: true }); return; }
    if (e.shiftKey && e.key === "ArrowUp") { e.preventDefault(); runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol, rowEnd: Math.max(0, state.snap.selR1 - 1), colEnd: state.snap.selC1 }, { silent: true }); return; }
    if (e.shiftKey && e.key === "ArrowRight") { e.preventDefault(); runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol, rowEnd: state.snap.selR1, colEnd: Math.min(15, state.snap.selC1 + 1) }, { silent: true }); return; }
    if (e.shiftKey && e.key === "ArrowLeft") { e.preventDefault(); runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol, rowEnd: state.snap.selR1, colEnd: Math.max(0, state.snap.selC1 - 1) }, { silent: true }); return; }
    if (e.key === "ArrowDown") { e.preventDefault(); state.tabAnchorCol = null; const r = state.snap.activeRow + 1, c = state.snap.activeCol; optimisticActive(r, c); runCmd("cell.select", { row: r, col: c }, { silent: true }); return; }
    if (e.key === "ArrowUp") { e.preventDefault(); state.tabAnchorCol = null; const r = Math.max(0, state.snap.activeRow - 1), c = state.snap.activeCol; optimisticActive(r, c); runCmd("cell.select", { row: r, col: c }, { silent: true }); return; }
    if (e.key === "ArrowRight") { e.preventDefault(); state.tabAnchorCol = null; const r = state.snap.activeRow, c = state.snap.activeCol + 1; optimisticActive(r, c); runCmd("cell.select", { row: r, col: c }, { silent: true }); return; }
    if (e.key === "ArrowLeft") { e.preventDefault(); state.tabAnchorCol = null; const r = state.snap.activeRow, c = Math.max(0, state.snap.activeCol - 1); optimisticActive(r, c); runCmd("cell.select", { row: r, col: c }, { silent: true }); return; }
    const altGraph = !!(e.getModifierState && e.getModifierState("AltGraph"));
    if (e.key.length === 1 && ((!e.ctrlKey && !e.metaKey && !e.altKey) || altGraph) && !e.metaKey) {
      e.preventDefault();
      if (state.editing) {
        // Focus was lost while editing: append the character to the same edit.
        state.editing.text = String(state.editing.text == null ? "" : state.editing.text) + e.key;
        if (state.snap) {
          state.snap.activeRow = state.editing.row;
          state.snap.activeCol = state.editing.col;
        }
        render();
        const ed = document.getElementById("inline-editor");
        if (ed) {
          ed.focus();
          ed.setSelectionRange(ed.value.length, ed.value.length);
          updateFnAutocomplete(ed, ed.value);
          updateRefHighlightsOnGrid(ed.value);
        }
        return;
      }
      const ac = activeCell();
      if (ac && ac.spillOrigin) { showToast(t("spill_readonly", { origin: ac.spillOrigin })); return; }
      state.tabAnchorCol = null;
      state.editing = { row: state.snap.activeRow, col: state.snap.activeCol, text: e.key };
      cancelFnAc();
      render();
      const ed = document.getElementById("inline-editor");
      if (ed) {
        ed.focus();
        ed.setSelectionRange(ed.value.length, ed.value.length);
        updateFnAutocomplete(ed, ed.value);
        updateRefHighlightsOnGrid(ed.value);
      }
    }
  });

  window.addEventListener("paste", (e) => {
    const tag = (e.target && e.target.tagName) || "";
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
    if (state.backstage || state.modal) return;
    const text = e.clipboardData && e.clipboardData.getData("text/plain");
    if (text != null && text !== "") {
      e.preventDefault();
      state.copyRange = null;
      runCmd("home.paste", { externalText: text });
    }
  });

  async function boot() {
    state.snap = await invoke("get_snapshot");
    applyThemeAndLocale();
    render();
  }
  boot().catch((err) => {
    document.getElementById("app").innerHTML = `<div style="padding:24px;color:#DC2626;font-family:monospace">Failed to initialize ClearGrid Studio: ${esc(err)}</div>`;
  });
})();
