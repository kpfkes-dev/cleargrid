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
  const SWATCHES = [
    "#000000", "#191C1E", "#4B5563", "#9CA3AF", "#E5E7EB", "#FFFFFF",
    "#0F7643", "#16A34A", "#DCFCE7", "#2563EB", "#60A5FA", "#DBEAFE",
    "#D97706", "#F59E0B", "#FEF3C7", "#DC2626", "#F87171", "#FEE2E2",
    "#7C3AED", "#A78BFA", "#EDE9FE", "#0D9488", "#F97316", "#EC4899",
  ];
  const SYMBOLS = ["±", "×", "÷", "≈", "≠", "≤", "≥", "∞", "√", "∑", "∏", "π", "Δ", "α", "β", "γ", "€", "£", "¥", "₴", "$", "¢", "©", "®", "™", "°", "→", "←", "↑", "↓", "✓", "★"];
  const FMT_PRESETS = {
    General: ["general"],
    Number: ["0.00", "#,##0", "#,##0.00"],
    Currency: ["$#,##0.00", "#,##0;[Red]-#,##0"],
    Accounting: ["$#,##0.00", "$#,##0.00;($#,##0.00)"],
    Percentage: ["0%", "0.00%", "+0.0%;-0.0%;0.0%"],
    Date: ["d-mmm-yy"],
    Time: ["hh:mm"],
    Scientific: ["0.00E+00"],
    Custom: ["#,##0;[Red]-#,##0", "0.00", "#,##0.00", "$#,##0.00;($#,##0.00)", "0.0%"],
  };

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
    colorPop: null, // { kind: "bg"|"fg", x, y }
    filterPop: null, // { col, x, y }
    borderPop: null, // { x, y }
    sheetListOpen: false,
    gridScrollTop: 0,
    gridScrollLeft: 0,
    lastRStart: -1,
    lastREnd: -1,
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
    state.ctxMenu = null;
    state.colorPop = null;
    state.borderPop = null;
    state.sheetListOpen = false;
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

  let cmdQueue = Promise.resolve();
  function runCmd(cmd, payload, opts) {
    const callToken = state.optimisticSeq;
    const exec = () => executeCmd(cmd, payload, opts, callToken);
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
      if (opts && opts.silent !== true && res.message) showToast(localizedStatus(res.message));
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
          <button class="rib-big" data-cmd="view.freeze_top_row">${ic("freeze")}<span>${brText(t("freeze_top"))}</span></button>
          <button class="rib-big" data-cmd="view.freeze_first_col">${ic("freeze")}<span>${brText(t("freeze_col"))}</span></button>
          <button class="rib-big" data-cmd="view.freeze_panes">${ic("freeze")}<span>${brText(t("freeze_sel"))}</span></button>
          <button class="rib-sm" style="align-self:center" data-cmd="view.unfreeze">${esc(t("unfreeze"))}</button>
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
        <button class="rib-big" data-cmd="home.paste">${ic("paste")}<span>${esc(t("paste"))}</span></button>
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
            <button class="rib-ico" title="${esc(t("borders_tip"))}" data-open-border="1">${ic("borders")}<span style="font-size:8px;margin-left:1px">▾</span></button>
            <button class="rib-ico" title="${esc(t("fill_tip"))}" data-open-color="bg">${ic("fill")}<span class="color-bar" style="background:${ac.bgColor || "#FEF08A"}"></span></button>
            <button class="rib-ico" title="${esc(t("fg_tip"))}" data-open-color="fg"><b style="font-size:12px">A</b><span class="color-bar" style="background:${ac.fgColor || "#DC2626"}"></span></button>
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
            <button class="rib-sm" data-cmd="home.merge">${ic("merge")} ${esc(t("merge_center"))}</button>
          </div>
        </div>
      </div><div class="rib-group-foot">${esc(t("grp_alignment"))}<button class="rib-launcher" title="${esc(t("mod_fmt_title"))} — ${esc(t("mod_fmt_align"))}" data-open-fmt="Alignment">↘</button></div></div>

      <div class="rib-group"><div class="rib-group-body">
        <div class="rib-col">
          <div class="rib-row">
            <select class="rib-select" id="rib-num-fmt" style="width:108px">
              ${[["general", t("fmt_general")], ["currency", t("fmt_accounting")], ["number2", t("fmt_number")], ["percent", t("fmt_percent")], ["comma", t("fmt_comma")], ["date", t("fmt_date")], ["time", t("fmt_time")]].map(([k, l]) => `<option value="${k}" ${(ac.numFmt || "general") === k ? "selected" : ""}>${esc(l)}</option>`).join("")}
            </select>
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
        <button class="rib-big" data-cmd="data.filter_toggle">${ic("filter")}<span>${brText(t("sort_filter"))}</span></button>
        <button class="rib-big" data-open-modal="find">${ic("search")}<span>${brText(t("find_select"))}</span></button>
      </div><div class="rib-group-foot">${esc(t("grp_editing"))}</div></div>`;
  }

  function borderInlineStyle(key) {
    if (!key || key === "none") return "";
    const edgeCss = (side, v) => {
      if (v === 1) return `border-${side}:1px solid var(--text) !important;`;
      if (v === 2) return `border-${side}:2px solid var(--text) !important;`;
      if (v === 3) return `border-${side}:3px double var(--text) !important;`;
      return "";
    };
    let t = 0, r = 0, b = 0, l = 0;
    if (key === "all") { t = r = b = l = 1; }
    else if (key === "thick_box") { t = r = b = l = 2; }
    else if (key === "top") t = 1;
    else if (key === "bottom") b = 1;
    else if (key === "left") l = 1;
    else if (key === "right") r = 1;
    else if (key === "top_bottom") { t = 1; b = 3; }
    else if (key.startsWith("e:")) {
      const spec = key.slice(2);
      for (let i = 0; i < spec.length; i++) {
        const ch = spec[i];
        if (ch === "t") t = 1;
        else if (ch === "T") t = 2;
        else if (ch === "r") r = 1;
        else if (ch === "R") r = 2;
        else if (ch === "b") { if (spec[i + 1] === "d") { b = 3; i++; } else b = 1; }
        else if (ch === "B") b = 2;
        else if (ch === "l") l = 1;
        else if (ch === "L") l = 2;
      }
    }
    return edgeCss("top", t) + edgeCss("right", r) + edgeCss("bottom", b) + edgeCss("left", l);
  }

  function buildGridRowsHtml(s, map, hiddenRows, numRows, numCols, rStart, rEnd, scale, hlRanges) {
    const rowH = Math.max(16, Math.round(20 * scale));
    const topSpacerH = rStart * rowH;
    const botSpacerH = Math.max(0, (numRows - 1 - rEnd) * rowH);
    let tbody = "";
    if (topSpacerH > 0) {
      tbody += `<tr style="height:${topSpacerH}px" aria-hidden="true"><td colspan="${numCols + (s.settings.showHeadings ? 1 : 0)}" style="padding:0;border:none;background:transparent"></td></tr>`;
    }
    const multiSel = s.selR1 > s.selR0 || s.selC1 > s.selC0;
    for (let r = rStart; r <= rEnd; r++) {
      if (hiddenRows.has(r)) continue;
      const rh = Math.round((s.rowHeights[r] || 20) * scale);
      const isRowAct = r >= s.selR0 && r <= s.selR1;
      tbody += `<tr style="height:${rh}px">`;
      if (s.settings.showHeadings) {
        tbody += `<th class="row-hdr ${isRowAct ? "active" : ""}" data-row-hdr="${r}">${r + 1}</th>`;
      }
      for (let c = 0; c < numCols; c++) {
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
        if (cell) {
          if (cell.wrap) classes.push("wrap");
          if (cell.isError) classes.push("is-error");
          if (cell.traceRole === "precedent") classes.push("trace-prec");
          if (cell.traceRole === "dependent") classes.push("trace-dep");
          if (cell.prStatus) classes.push("pr-cell");
        }
        let style = "";
        if (cell) {
          if (cell.bgColor) style += `background:${cell.bgColor};`;
          else if (cell.condBg) style += `background:${cell.condBg};`;
          if (cell.fgColor) style += `color:${cell.fgColor};`;
          else if (cell.condFg) style += `color:${cell.condFg};`;
          if (cell.bold) style += `font-weight:700;`;
          if (cell.italic) style += `font-style:italic;`;
          if (cell.underline && cell.strikethrough) style += `text-decoration:underline line-through;`;
          else if (cell.underline) style += `text-decoration:underline;`;
          else if (cell.strikethrough) style += `text-decoration:line-through;`;
          if (cell.fontSize && cell.fontSize !== 11) style += `font-size:${cell.fontSize}px;`;
          if (cell.fontFamily && cell.fontFamily !== "Inter") style += `font-family:'${cell.fontFamily}',var(--font-ui);`;
          if (cell.border && cell.border !== "none") style += borderInlineStyle(cell.border);
        } else {
          if (s.settings.defaultFontSize && s.settings.defaultFontSize !== 11) style += `font-size:${s.settings.defaultFontSize}px;`;
          if (s.settings.defaultFont && s.settings.defaultFont !== "Inter") style += `font-family:'${s.settings.defaultFont}',var(--font-ui);`;
        }
        if (s.freezeRows > 0 && r === s.freezeRows - 1) style += `border-bottom:2px solid var(--blue);`;
        if (s.freezeCols > 0 && c === s.freezeCols - 1) style += `border-right:2px solid var(--blue);`;

        const hAlign = cell && cell.hAlign !== "auto" ? cell.hAlign : (cell && (cell.kind === "number" || cell.kind === "array") ? "right" : cell && cell.kind === "bool" ? "center" : "left");
        let inner = "";
        if (cell && cell.dataBarPct != null) {
          const wPct = Math.round(cell.dataBarPct * 96);
          inner += `<span class="data-bar" style="width:${wPct}%;background:${cell.dataBarColor || "#93C5FD"}"></span>`;
        }
        if (cell && cell.checkbox != null) {
          inner += `<div class="cell-inner center"><input type="checkbox" ${cell.checkbox ? "checked" : ""} data-cb-cell="${r}:${c}"></div>`;
        } else if (cell && cell.sparkline && cell.sparkline.length > 1) {
          const mn = Math.min(...cell.sparkline), mx = Math.max(...cell.sparkline), sp = Math.max(1e-6, mx - mn);
          const pts = cell.sparkline.map((v, i) => `${(i / (cell.sparkline.length - 1)) * 74},${15 - ((v - mn) / sp) * 13}`).join(" ");
          inner += `<div class="cell-inner center"><svg width="78" height="16"><polyline points="${pts}" fill="none" stroke="var(--accent)" stroke-width="1.5"/></svg></div>`;
        } else {
          const iconHtml = cell && cell.iconTier != null
            ? (cell.iconTier > 0 ? `<span style="color:#0F7643;font-size:9px">▲</span>` : cell.iconTier < 0 ? `<span style="color:#DC2626;font-size:9px">▼</span>` : `<span style="color:#D97706;font-size:9px">▶</span>`)
            : "";
          const disp = cell ? esc(cell.display) : "";
          inner += `<div class="cell-inner ${hAlign}">${iconHtml}<span>${disp}</span></div>`;
        }
        if (cell && cell.comment) inner += `<span class="comment-tri" title="${esc(cell.comment)}"></span>`;
        if (cell && cell.inFilterRow) inner += `<button class="filter-arrow" data-filter-col="${c}" title="${esc(t("filter_col_tip"))}">▾</button>`;
        if (isAct && state.editing && state.editing.row === r && state.editing.col === c) {
          inner += `<input id="inline-editor" class="inline-editor" autocomplete="off" autocorrect="off" autocapitalize="off" spellcheck="false" value="${esc(state.editing.text)}">`;
        }
        if (isAct && !state.editing) inner += `<span class="fill-handle" data-fill-handle="1" title="${esc(t("fill_handle_tip"))}"></span>`;
        tbody += `<td class="${classes.join(" ")}" data-r="${r}" data-c="${c}" style="${style}">${inner}</td>`;
      }
      tbody += `</tr>`;
    }
    if (botSpacerH > 0) {
      tbody += `<tr style="height:${botSpacerH}px" aria-hidden="true"><td colspan="${numCols + (s.settings.showHeadings ? 1 : 0)}" style="padding:0;border:none;background:transparent"></td></tr>`;
    }
    return tbody;
  }

  function renderGrid() {
    const s = state.snap;
    const map = cellMap();
    const hiddenRows = new Set(s.hiddenRows || []);
    const scale = (s.zoom || 100) / 100;
    const rowH = Math.max(16, Math.round(20 * scale));
    const overscanRows = 8;
    const scrollEl = document.getElementById("grid-scroll");
    const viewH = (scrollEl && scrollEl.clientHeight) || 640;
    const scrollTop = scrollEl ? scrollEl.scrollTop : state.gridScrollTop || 0;
    state.gridScrollTop = scrollTop;
    if (scrollEl) state.gridScrollLeft = scrollEl.scrollLeft;

    let maxDataRow = s.activeRow || 0;
    let maxDataCol = s.activeCol || 0;
    for (const c of s.cells) {
      if (c.row > maxDataRow) maxDataRow = c.row;
      if (c.col > maxDataCol) maxDataCol = c.col;
    }
    const numRows = Math.max(1000, maxDataRow + 50);
    const numCols = Math.max(50, maxDataCol + 8);
    const rStart = Math.max(0, Math.floor(scrollTop / rowH) - overscanRows);
    const rEnd = Math.min(numRows - 1, Math.ceil((scrollTop + viewH) / rowH) + overscanRows);
    state.lastRStart = rStart;
    state.lastREnd = rEnd;
    state.virtualMeta = { numRows, numCols, rowH, overscanRows, scale };

    let totalTableW = s.settings.showHeadings ? 38 : 0;
    let colgroup = s.settings.showHeadings ? `<col style="width:38px">` : "";
    const colWArr = [];
    for (let c = 0; c < numCols; c++) {
      const w = Math.round((s.colWidths[c] || 92) * scale);
      colWArr.push(w);
      totalTableW += w;
      colgroup += `<col style="width:${w}px;min-width:${w}px">`;
    }

    let thead = "";
    if (s.settings.showHeadings) {
      thead = `<tr><th class="grid-corner"></th>`;
      let leftAcc = 38;
      for (let c = 0; c < numCols; c++) {
        const w = colWArr[c];
        const isAct = c >= s.selC0 && c <= s.selC1;
        const freezeStyle = c < s.freezeCols ? `style="position:sticky;left:${leftAcc}px;z-index:26;width:${w}px;min-width:${w}px"` : `style="width:${w}px;min-width:${w}px"`;
        thead += `<th class="col-hdr ${isAct ? "active" : ""}" data-col-hdr="${c}" ${freezeStyle}>${colLetters(c)}<span class="col-resize" data-resize-col="${c}" title="${esc(t("resize_col_tip"))}"></span></th>`;
        leftAcc += w;
      }
      thead += `</tr>`;
    }

    const hlRanges = extractFormulaRefRanges(activeFormulaHighlightText());
    const tbody = buildGridRowsHtml(s, map, hiddenRows, numRows, numCols, rStart, rEnd, scale, hlRanges);

    const dark = document.documentElement.classList.contains("dark");
    const CHART_TYPES = [
      ["bar", "Column"], ["stacked_bar", "Stacked"], ["hbar", "Bar (H)"],
      ["line", "Line"], ["area", "Area"], ["pie", "Pie"],
      ["doughnut", "Doughnut"], ["scatter", "Scatter"],
    ];
    const charts = (s.charts || []).map((ch) => `
      <div class="chart-card" data-chart-id="${ch.id}" style="left:${ch.x}px;top:${ch.y}px;width:${ch.w}px;height:${ch.h}px">
        <div class="chart-head" data-chart-drag="${ch.id}">
          <div><span class="chart-title" data-chart-title="${ch.id}" title="Double-click to rename">${esc(ch.title)}</span></div>
          <div style="display:flex;align-items:center;gap:6px">
            <select class="chart-type-sel" data-chart-type="${ch.id}" title="Chart type">${CHART_TYPES.map(([k, lbl]) => `<option value="${k}" ${ch.chartType === k ? "selected" : ""}>${lbl}</option>`).join("")}</select>
            <button class="qat-btn" style="width:18px;height:18px" title="${esc(t("delete_chart_tip"))}" data-cmd="insert.chart_delete" data-arg-id="${ch.id}">${ic("x")}</button>
          </div>
        </div>
        <div class="chart-body">${renderChartSvg(ch, dark)}
          <div class="chart-legend">${(ch.series || []).map((sr) => `<span><i class="chart-dot" style="background:${sr.color}"></i>${esc(sr.name)}</span>`).join("")}</div>
        </div>
        <div class="chart-resize" data-chart-resize="${ch.id}" title="Drag to resize">◢</div>
      </div>`).join("");

    const strokes = (s.strokes || []).map((st) => {
      const pts = (st.points || []).map((p) => `${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(" ");
      return `<polyline points="${pts}" fill="none" stroke="${esc(st.color)}" stroke-width="${st.width}" stroke-linecap="round" stroke-linejoin="round" opacity="${st.tool === "highlighter" ? 0.35 : 0.95}"/>`;
    }).join("");
    const drawActive = state.tab === "Draw" && (s.drawTool === "pen" || s.drawTool === "highlighter");

    return `<div class="grid-container" id="grid-scroll">
      <table class="grid-table ${s.settings.showGridlines ? "" : "no-gridlines"}" style="width:${totalTableW}px;min-width:${totalTableW}px"><colgroup>${colgroup}</colgroup><thead>${thead}</thead><tbody id="grid-tbody">${tbody}</tbody></table>
      <svg class="trace-overlay" id="trace-overlay"></svg>
      ${charts}
      <svg class="draw-overlay ${drawActive ? "active" : ""}" id="draw-overlay">${strokes}</svg>
    </div>`;
  }

  function renderModal() {
    if (!state.modal) return "";
    const s = state.snap;
    const ac = activeCell() || {};
    if (state.modal === "format") {
      const tabs = [["Number", t("mod_fmt_number")], ["Alignment", t("mod_fmt_align")], ["Font", t("mod_fmt_font")], ["Border", t("mod_fmt_border")], ["Fill", t("mod_fmt_fill")], ["Protection", t("mod_fmt_prot")]];
      const cats = Object.keys(FMT_PRESETS);
      const presets = FMT_PRESETS[state.fmtCat] || ["general"];
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card">
        <div class="modal-head"><span>${ic("format")} ${esc(t("mod_fmt_title"))} <span class="badge-pill gray" style="margin-left:6px">${esc(s.activeAddr)}</span></span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body">
          <div class="modal-tabs">${tabs.map(([id, lbl]) => `<button class="modal-tab ${state.fmtTab === id ? "active" : ""}" data-fmt-tab="${id}">${esc(lbl)}</button>`).join("")}</div>
          ${state.fmtTab === "Number" ? `
            <div style="display:grid;grid-template-columns:150px 1fr;gap:14px">
              <div style="border:1px solid var(--ribbon-border);border-radius:6px;padding:4px">${cats.map((c) => `<button class="list-row-btn ${state.fmtCat === c ? "active" : ""}" data-fmt-cat="${c}">${esc(t(`fmt_${c.toLowerCase()}`))}</button>`).join("")}</div>
              <div>
                <div class="sample-box"><div><div style="font-size:10px;color:var(--text-muted)">${esc(t("mod_sample_prev"))}</div><div class="sample-pos">${esc(s.activeDisplay || "$230.00")}</div></div><div style="text-align:right"><div style="font-size:10px;color:var(--text-muted)">${esc(t("mod_neg_val"))}</div><div class="sample-neg">-230</div></div></div>
                <label style="font-size:11px;font-weight:600">${esc(t("mod_type"))}<input class="field-input" id="fmt-custom" value="${esc(state.fmtCustom)}" style="margin-top:4px;font-family:var(--font-mono)"></label>
                <div style="border:1px solid var(--ribbon-border);border-radius:6px;margin-top:8px;padding:4px;max-height:130px;overflow:auto">
                  ${presets.map((p) => `<button class="list-row-btn ${state.fmtCustom === p ? "active" : ""}" data-fmt-preset="${esc(p)}" style="font-family:var(--font-mono)">${esc(p)}</button>`).join("")}
                </div>
              </div>
            </div>` : state.fmtTab === "Font" ? `
            <div style="display:grid;grid-template-columns:1fr 1fr;gap:10px">
              <label>${esc(t("mod_font_fam"))}<select class="field-input" id="fmt-font-fam">${["Inter", "Segoe UI", "Calibri", "Arial", "Consolas"].map((f) => `<option ${ac.fontFamily === f ? "selected" : ""}>${f}</option>`).join("")}</select></label>
              <label>${esc(t("opt_font_size"))}<input class="field-input" type="number" id="fmt-font-sz" value="${ac.fontSize || 11}"></label>
              <label><input type="checkbox" id="fmt-bold" ${ac.bold ? "checked" : ""}> ${esc(t("mod_bold"))}</label>
              <label><input type="checkbox" id="fmt-italic" ${ac.italic ? "checked" : ""}> ${esc(t("mod_italic"))}</label>
              <label><input type="checkbox" id="fmt-under" ${ac.underline ? "checked" : ""}> ${esc(t("mod_under"))}</label>
              <label><input type="checkbox" id="fmt-strike" ${ac.strikethrough ? "checked" : ""}> ${esc(t("mod_strike"))}</label>
            </div>` : state.fmtTab === "Alignment" ? `
            <div style="display:grid;grid-template-columns:1fr 1fr;gap:10px">
              <label>${esc(t("mod_halign"))}<select class="field-input" id="fmt-halign">${["auto", "left", "center", "right"].map((a) => `<option ${ac.hAlign === a ? "selected" : ""}>${a}</option>`).join("")}</select></label>
              <label>${esc(t("mod_valign"))}<select class="field-input" id="fmt-valign">${["top", "middle", "bottom"].map((a) => `<option ${ac.vAlign === a ? "selected" : ""}>${a}</option>`).join("")}</select></label>
              <label><input type="checkbox" id="fmt-wrap" ${ac.wrap ? "checked" : ""}> ${esc(t("wrap_text"))}</label>
            </div>` : state.fmtTab === "Border" ? `
            <div class="chip-row">${[["all", "All"], ["outside", "Outside"], ["thick_box", "Thick Box"], ["inside", "Inside"], ["top", "Top"], ["bottom", "Bottom"], ["left", "Left"], ["right", "Right"], ["top_bottom", "Top & Dbl Bot"], ["none", "None"]].map(([b, lbl]) => `<button class="chip ${(ac.border || "none") === b ? "active" : ""}" data-cmd="home.border" data-arg-style="${b}">${lbl}</button>`).join("")}</div>` : state.fmtTab === "Fill" ? `
            <div class="swatch-grid" style="grid-template-columns:repeat(8,1fr)">${SWATCHES.map((c) => `<button class="swatch" style="background:${c};width:100%;height:28px" data-cmd="home.bg_color" data-arg-color="${c}"></button>`).join("")}</div>` : `
            <div><label style="display:flex;align-items:center;gap:8px"><input type="checkbox" ${s.protected ? "checked" : ""} data-toggle-cmd="review.protect_toggle"> ${esc(t("mod_protect_lbl", { s: s.activeSheet }))}</label></div>`}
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
          <button class="list-row-btn" data-cmd="home.cond_fmt_add" data-arg-preset="greater_than" data-close-modal="1"><span>${esc(t("cf_gt"))}</span><span class="badge-pill green">&gt; 100</span></button>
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
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:360px">
        <div class="modal-head"><span>${esc(t("mod_ps_title"))}</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body" style="display:flex;flex-direction:column;gap:6px">
          <button class="list-row-btn" data-cmd="home.paste" data-close-modal="1">${esc(t("ps_all"))}</button>
          <button class="list-row-btn" data-cmd="home.paste_values" data-close-modal="1">${esc(t("ps_val"))}</button>
          <button class="list-row-btn" data-cmd="home.paste_formulas" data-close-modal="1">${esc(t("ps_form"))}</button>
          <button class="list-row-btn" data-cmd="home.paste_format" data-close-modal="1">${esc(t("ps_fmt"))}</button>
          <button class="list-row-btn" data-cmd="home.paste_transpose" data-close-modal="1">${esc(t("ps_trans"))}</button>
        </div>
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
    const { x, y } = state.ctxMenu;
    const ac = activeCell() || {};
    const showMini = state.snap.settings.showMiniToolbar !== false;
    return `<div class="ctx-wrap" style="left:${Math.min(x, window.innerWidth - 240)}px;top:${Math.min(y, window.innerHeight - 360)}px">
      ${showMini ? `<div class="mini-tb">
        <div class="rib-row">
          <select class="rib-select" id="ctx-font" style="width:82px">${["Inter", "Segoe UI", "Calibri"].map((f) => `<option ${(ac.fontFamily || "Inter") === f ? "selected" : ""}>${f}</option>`).join("")}</select>
          <button class="rib-ico ${ac.bold ? "active" : ""}" data-cmd="home.bold"><b>B</b></button>
          <button class="rib-ico ${ac.italic ? "active" : ""}" data-cmd="home.italic"><i>I</i></button>
          <button class="rib-ico" data-open-color="bg">${ic("fill")}</button>
          <button class="rib-ico" data-open-color="fg"><b style="color:var(--coral)">A</b></button>
        </div>
        <div class="rib-row">
          <button class="rib-ico" data-cmd="home.align_h" data-arg-value="left">${ic("alignL")}</button>
          <button class="rib-ico" data-cmd="home.align_h" data-arg-value="center">${ic("alignC")}</button>
          <button class="rib-ico" data-cmd="home.align_h" data-arg-value="right">${ic("alignR")}</button>
          <div class="rib-sep-v"></div>
          <button class="rib-ico" data-cmd="home.currency"><b>$</b></button>
          <button class="rib-ico" data-cmd="home.percent"><b>%</b></button>
          <button class="rib-ico" data-cmd="home.border" data-arg-style="all">${ic("borders")}</button>
        </div>
      </div>` : ""}
      <div class="ctx-menu">
        <button class="ctx-item" data-cmd="home.cut" data-close-ctx="1"><span>${esc(t("ctx_cut"))}</span><span class="k">Ctrl+X</span></button>
        <button class="ctx-item" data-cmd="home.copy" data-close-ctx="1"><span>${esc(t("ctx_copy"))}</span><span class="k">Ctrl+C</span></button>
        <button class="ctx-item" data-open-modal="paste_special" data-close-ctx="1"><span>${esc(t("ctx_paste_spec"))}</span><span class="k">›</span></button>
        <div class="ctx-sep"></div>
        <button class="ctx-item" data-cmd="home.insert_row" data-close-ctx="1"><span>${esc(t("ctx_insert_row"))}</span></button>
        <button class="ctx-item" data-cmd="home.delete_row" data-close-ctx="1"><span>${esc(t("ctx_delete_row"))}</span></button>
        <div class="ctx-sep"></div>
        <button class="ctx-item" data-cmd="data.filter_toggle" data-close-ctx="1"><span>${esc(t("ctx_filter"))}</span><span class="k">›</span></button>
        <button class="ctx-item" data-cmd="data.sort_asc" data-close-ctx="1"><span>${esc(t("ctx_sort_az"))}</span></button>
        <div class="ctx-sep"></div>
        <button class="ctx-item" data-open-modal="comment" data-close-ctx="1"><span>${esc(t("ctx_new_comment"))}</span></button>
        <button class="ctx-item" data-open-fmt="Number" data-close-ctx="1"><span>${esc(t("ctx_format_cells"))}</span><span class="k">Ctrl+1</span></button>
        <button class="ctx-item" data-open-xray="trace" data-close-ctx="1"><span>${esc(t("ctx_xray"))}</span><span class="k">F9</span></button>
      </div>
    </div>`;
  }

  function renderColorPopover() {
    if (!state.colorPop) return "";
    const { kind, x, y } = state.colorPop;
    const cmd = kind === "bg" ? "home.bg_color" : "home.fg_color";
    return `<div class="color-pop" style="left:${Math.min(x, window.innerWidth - 190)}px;top:${Math.min(y, window.innerHeight - 140)}px">
      <div class="swatch-grid">${SWATCHES.map((c) => `<button class="swatch" style="background:${c}" data-cmd="${cmd}" data-arg-color="${c}" data-close-color="1"></button>`).join("")}</div>
      <button class="btn-secondary" style="width:100%;height:22px;margin-top:6px" data-cmd="${cmd}" data-arg-color="" data-close-color="1">${esc(t("ctx_reset_color"))}</button>
    </div>`;
  }

  function renderBorderPopover() {
    if (!state.borderPop) return "";
    const opts = [
      ["all", "g-all", "All Borders"],
      ["outside", "g-outside", "Outside"],
      ["thick_box", "g-thick", "Thick Box"],
      ["inside", "g-inside", "Inside"],
      ["top", "g-top", "Top"],
      ["bottom", "g-bottom", "Bottom"],
      ["left", "g-left", "Left"],
      ["right", "g-right", "Right"],
      ["top_bottom", "g-tb", "Top + Dbl Bot"],
      ["none", "g-none", "No Border"],
    ];
    return `<div class="border-pop" style="left:${Math.min(state.borderPop.x, window.innerWidth - 216)}px;top:${state.borderPop.y}px">
      ${opts.map(([k, cls, lbl]) => `<button class="border-opt" data-cmd="home.border" data-arg-style="${k}" data-close-border="1"><span class="border-glyph ${cls}"></span><span>${lbl}</span></button>`).join("")}
    </div>`;
  }

  function renderFilterPopover() {
    if (!state.filterPop || !state.snap) return "";
    const colDef = (state.snap.filterColumns || []).find((f) => f.col === state.filterPop.col);
    if (!colDef) return "";
    const hidden = new Set(colDef.hiddenValues || []);
    return `<div class="color-pop" style="width:210px;left:${Math.min(state.filterPop.x, window.innerWidth - 220)}px;top:${state.filterPop.y}px">
      <div style="font-weight:700;margin-bottom:6px">${esc(t("flt_title"))} ${esc(colDef.label)}</div>
      <div style="max-height:160px;overflow:auto;display:flex;flex-direction:column;gap:2px">
        ${colDef.uniqueValues.map((v) => `<label class="field-check"><input type="checkbox" class="flt-chk" value="${esc(v)}" ${hidden.has(v) ? "" : "checked"}><span>${esc(v || t("flt_blanks"))}</span></label>`).join("")}
      </div>
      <div style="display:flex;gap:6px;margin-top:8px">
        <button class="btn-secondary" style="flex:1;height:24px" id="btn-flt-cancel">${esc(t("opt_cancel"))}</button>
        <button class="btn-primary" style="flex:1;height:24px" id="btn-flt-apply" data-col="${colDef.col}">${esc(t("flt_apply"))}</button>
      </div>
    </div>`;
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
        <div class="status-left"><span>${esc(localizedStatus(s.statusMessage))}</span>${s.protected ? `<span class="badge-pill amber">${esc(t("protected_badge"))}</span>` : ""}</div>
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
        if (el.dataset.closeBorder) state.borderPop = null;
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
    document.querySelectorAll("[data-open-xray]").forEach((el) => el.onclick = () => openXray(el.dataset.openXray));
    document.querySelectorAll("[data-xray-tab]").forEach((el) => el.onclick = () => { state.xrayTab = el.dataset.xrayTab; render(); });
    document.querySelectorAll("[data-refresh-xray]").forEach((el) => el.onclick = () => openXray(state.xrayTab));
    document.querySelectorAll("[data-close-drawer]").forEach((el) => el.onclick = () => { state.drawer = null; render(); });

    document.querySelectorAll("[data-open-modal]").forEach((el) => {
      el.onclick = async (e) => {
        e.stopPropagation();
        state.ctxMenu = null;
        state.modal = el.dataset.openModal;
        if (state.modal === "palette" && !state.commands.length) state.commands = await invoke("list_commands");
        if (state.modal === "fn") { await loadFunctions(); return; }
        render();
      };
    });
    document.querySelectorAll("[data-open-fmt]").forEach((el) => { el.onclick = (e) => { e.stopPropagation(); state.ctxMenu = null; state.modal = "format"; state.fmtTab = el.dataset.openFmt; render(); }; });
    document.querySelectorAll("[data-open-fn-cat]").forEach((el) => { el.onclick = async () => { state.modal = "fn"; state.fnCat = el.dataset.openFnCat; state.fnQuery = ""; await loadFunctions(); }; });
    document.querySelectorAll("[data-close-modal]:not([data-cmd])").forEach((el) => {
      el.onclick = (e) => { if (e.target === el || el.tagName === "BUTTON") { state.modal = null; render(); } };
    });

    // Borders dropdown popover
    document.querySelectorAll("[data-open-border]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const r = el.getBoundingClientRect();
        state.colorPop = null;
        state.filterPop = null;
        state.borderPop = state.borderPop ? null : { x: r.left, y: r.bottom + 4 };
        render();
      };
    });
    document.querySelectorAll("[data-close-border]").forEach((el) => {
      el.addEventListener("click", () => { state.borderPop = null; });
    });

    // Color picker popover
    document.querySelectorAll("[data-open-color]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const r = el.getBoundingClientRect();
        state.colorPop = { kind: el.dataset.openColor, x: r.left, y: r.bottom + 4 };
        render();
      };
    });

    // Filter popover
    if (q("btn-flt-cancel")) q("btn-flt-cancel").onclick = () => { state.filterPop = null; render(); };
    if (q("btn-flt-apply")) q("btn-flt-apply").onclick = () => {
      const col = Number(q("btn-flt-apply").dataset.col);
      const hidden = [];
      document.querySelectorAll(".flt-chk").forEach((ch) => { if (!ch.checked) hidden.push(ch.value); });
      state.filterPop = null;
      runCmd("data.filter_apply", { col, hidden });
    };

    // Ribbon selects
    if (q("rib-font-fam")) q("rib-font-fam").onchange = (e) => runCmd("home.font_family", { value: e.target.value });
    if (q("rib-font-sz")) q("rib-font-sz").onchange = (e) => runCmd("home.font_size", { value: Number(e.target.value) });
    if (q("rib-num-fmt")) q("rib-num-fmt").onchange = (e) => runCmd("home.num_fmt", { value: e.target.value });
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
      // Grid interactions (click, mouse-drag range selection, double-click edit, context menu)
      document.querySelectorAll("td.cell").forEach((td) => {
        const r = Number(td.dataset.r), c = Number(td.dataset.c);
        td.onmousedown = (e) => {
          if (e.button !== 0) return;
          if (e.target.closest("[data-filter-col]") || e.target.closest("[data-cb-cell]") || e.target.closest("#inline-editor") || e.target.closest("[data-fill-handle]")) return;
          state.ctxMenu = null; state.colorPop = null; state.filterPop = null; state.borderPop = null; state.sheetListOpen = false;
          if (e.shiftKey) {
            runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol, rowEnd: r, colEnd: c }, { silent: true });
          } else {
            // Clicking another cell while editing commits the current edit first.
            if (state.editing && (state.editing.row !== r || state.editing.col !== c)) {
              commitInlineEdit(null, false);
            }
            state.tabAnchorCol = null;
            state.draggingSel = { r0: r, c0: c, r1: r, c1: c };
            optimisticActive(r, c);
          }
        };
        td.onmouseenter = () => {
          if (!state.draggingSel) return;
          state.draggingSel.r1 = r;
          state.draggingSel.c1 = c;
          const sr0 = Math.min(state.draggingSel.r0, r), sr1 = Math.max(state.draggingSel.r0, r);
          const sc0 = Math.min(state.draggingSel.c0, c), sc1 = Math.max(state.draggingSel.c0, c);
          document.querySelectorAll("td.cell").forEach((el) => {
            const er = Number(el.dataset.r), ec = Number(el.dataset.c);
            const inside = er >= sr0 && er <= sr1 && ec >= sc0 && ec <= sc1;
            el.classList.toggle("in-sel", inside && !(er === state.draggingSel.r0 && ec === state.draggingSel.c0));
            el.classList.toggle("sel-top", inside && er === sr0);
            el.classList.toggle("sel-bot", inside && er === sr1);
            el.classList.toggle("sel-left", inside && ec === sc0);
            el.classList.toggle("sel-right", inside && ec === sc1);
          });
        };
        td.onclick = (e) => {
          if (e.target.closest("[data-filter-col]") || e.target.closest("[data-cb-cell]") || e.target.closest("#inline-editor") || e.target.closest("[data-fill-handle]")) return;
          if (state.draggingSel && (state.draggingSel.r0 !== state.draggingSel.r1 || state.draggingSel.c0 !== state.draggingSel.c1)) return;
          if (e.shiftKey || e.detail > 1) return; // second click of a double-click belongs to dblclick
          if (!(state.editing && state.editing.row === r && state.editing.col === c)) {
            if (state.editing) commitInlineEdit(null, false);
            else state.editing = null;
          }
          optimisticActive(r, c);
          runCmd("cell.select", { row: r, col: c }, { silent: true });
        };
        td.ondblclick = () => {
          if (state.editing) commitInlineEdit(null, false);
          const cell = state.snap.cells.find((x) => x.row === r && x.col === c);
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
        };
        td.oncontextmenu = (e) => {
          e.preventDefault();
          optimisticActive(r, c);
          runCmd("cell.select", { row: r, col: c }, { silent: true }).then(() => {
            state.ctxMenu = { x: e.clientX, y: e.clientY };
            render();
          });
        };
      });

      document.querySelectorAll("[data-cb-cell]").forEach((cb) => {
        cb.onchange = () => {
          const [r, c] = cb.dataset.cbCell.split(":").map(Number);
          runCmd("cell.toggle_checkbox", { row: r, col: c });
        };
      });

      document.querySelectorAll("[data-filter-col]").forEach((el) => {
        el.onclick = (e) => {
          e.stopPropagation();
          const r = el.getBoundingClientRect();
          state.borderPop = null;
          state.filterPop = { col: Number(el.dataset.filterCol), x: r.left, y: r.bottom + 2 };
          render();
        };
      });

      document.querySelectorAll("[data-fill-handle]").forEach((fh) => {
        fh.onmousedown = (e) => {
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
            document.querySelectorAll("td.cell").forEach((cell) => {
              const cr = Number(cell.dataset.r), cc = Number(cell.dataset.c);
              const inPreview = cr >= sr0 && cr <= tr1 && cc >= sc0 && cc <= tc1;
              cell.classList.toggle("fill-preview", inPreview && (cr > sr1 || cc > sc1));
            });
          };
          const up = () => {
            window.removeEventListener("mousemove", mv);
            window.removeEventListener("mouseup", up);
            document.querySelectorAll("td.cell.fill-preview").forEach((c) => c.classList.remove("fill-preview"));
            if (tr1 > sr1 || tc1 > sc1) {
              runCmd("home.fill_series", { sr0, sc0, sr1, sc1, tr1, tc1 });
            }
          };
          window.addEventListener("mousemove", mv);
          window.addEventListener("mouseup", up);
        };
      });
    }
    bindGridCellHandlers();
    window.onmouseup = () => {
      if (state.draggingSel) {
        const d = state.draggingSel;
        state.draggingSel = null;
        if (d.r0 !== d.r1 || d.c0 !== d.c1) {
          optimisticActive(d.r0, d.c0);
          runCmd("cell.select", { row: d.r0, col: d.c0, rowEnd: d.r1, colEnd: d.c1 }, { silent: true });
        }
      }
    };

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

    // Format Cells modal
    document.querySelectorAll("[data-fmt-tab]").forEach((el) => el.onclick = () => { state.fmtTab = el.dataset.fmtTab; render(); });
    document.querySelectorAll("[data-fmt-cat]").forEach((el) => el.onclick = () => { state.fmtCat = el.dataset.fmtCat; state.fmtCustom = FMT_PRESETS[state.fmtCat][0]; render(); });
    document.querySelectorAll("[data-fmt-preset]").forEach((el) => el.onclick = () => { state.fmtCustom = el.dataset.fmtPreset; render(); });
    if (q("btn-apply-fmt")) q("btn-apply-fmt").onclick = () => {
      const p = {};
      if (state.fmtTab === "Number") { p.numFmt = "custom"; p.customFmt = q("fmt-custom") ? q("fmt-custom").value : state.fmtCustom; }
      if (state.fmtTab === "Font") { p.fontFamily = q("fmt-font-fam").value; p.fontSize = Number(q("fmt-font-sz").value); p.bold = q("fmt-bold").checked; p.italic = q("fmt-italic").checked; p.underline = q("fmt-under").checked; p.strikethrough = q("fmt-strike").checked; }
      if (state.fmtTab === "Alignment") { p.hAlign = q("fmt-halign").value; p.vAlign = q("fmt-valign").value; p.wrap = q("fmt-wrap").checked; }
      state.modal = null;
      runCmd("home.apply_format", p);
    };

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
        if (!scrollRaf && state.virtualMeta && state.snap) {
          scrollRaf = requestAnimationFrame(() => {
            scrollRaf = 0;
            const vm = state.virtualMeta;
            const viewH = gs.clientHeight || 640;
            const newStart = Math.max(0, Math.floor(gs.scrollTop / vm.rowH) - vm.overscanRows);
            const newEnd = Math.min(vm.numRows - 1, Math.ceil((gs.scrollTop + viewH) / vm.rowH) + vm.overscanRows);
            if (Math.abs(newStart - state.lastRStart) >= 2 || Math.abs(newEnd - state.lastREnd) >= 2) {
              const tbodyEl = document.getElementById("grid-tbody");
              if (tbodyEl) {
                state.lastRStart = newStart;
                state.lastREnd = newEnd;
                const s = state.snap;
                const map = cellMap();
                const hiddenRows = new Set(s.hiddenRows || []);
                const hlRanges = extractFormulaRefRanges(activeFormulaHighlightText());
                tbodyEl.innerHTML = buildGridRowsHtml(s, map, hiddenRows, vm.numRows, vm.numCols, newStart, newEnd, vm.scale, hlRanges);
                bindGridCellHandlers();
                drawTraceArrows();
              }
            }
          });
        }
      };
      gs.onscroll = sync;
      if (thumb) {
        const max = Math.max(1, gs.scrollWidth - gs.clientWidth);
        thumb.style.left = `${Math.min(1, gs.scrollLeft / max) * 68}%`;
      }
    }

    // Chart dragging
    document.querySelectorAll("[data-chart-drag]").forEach((hdr) => {
      hdr.onmousedown = (e) => {
        if (e.target.closest("button") || e.target.closest("select") || e.target.closest("input")) return;
        const id = Number(hdr.dataset.chartDrag);
        const ch = state.snap.charts.find((x) => x.id === id);
        if (!ch) return;
        const sx = e.clientX, sy = e.clientY, ox = ch.x, oy = ch.y;
        const mv = (ev) => {
          const card = document.querySelector(`[data-chart-id="${id}"]`);
          if (card) { card.style.left = `${Math.max(0, ox + ev.clientX - sx)}px`; card.style.top = `${Math.max(0, oy + ev.clientY - sy)}px`; }
        };
        const up = (ev) => {
          window.removeEventListener("mousemove", mv);
          window.removeEventListener("mouseup", up);
          runCmd("insert.chart_move", { id, x: Math.max(0, ox + ev.clientX - sx), y: Math.max(0, oy + ev.clientY - sy) }, { silent: true });
        };
        window.addEventListener("mousemove", mv);
        window.addEventListener("mouseup", up);
      };
    });

    // Chart resizing (corner handle)
    document.querySelectorAll("[data-chart-resize]").forEach((handle) => {
      handle.onmousedown = (e) => {
        e.preventDefault();
        e.stopPropagation();
        const id = Number(handle.dataset.chartResize);
        const ch = state.snap.charts.find((x) => x.id === id);
        if (!ch) return;
        const sx = e.clientX, sy = e.clientY, ow = ch.w, oh = ch.h;
        const mv = (ev) => {
          const card = document.querySelector(`[data-chart-id="${id}"]`);
          if (card) {
            card.style.width = `${Math.max(240, ow + ev.clientX - sx)}px`;
            card.style.height = `${Math.max(150, oh + ev.clientY - sy)}px`;
          }
        };
        const up = (ev) => {
          window.removeEventListener("mousemove", mv);
          window.removeEventListener("mouseup", up);
          runCmd("insert.chart_move", {
            id,
            w: Math.max(240, ow + ev.clientX - sx),
            h: Math.max(150, oh + ev.clientY - sy),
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
    window.__CG_APP__ = { state, runCmd, openXray, render };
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
        const x = b1.left - gRect.left + sl + 1;
        const y = b1.top - gRect.top + st + 1;
        const w = b2.right - b1.left - 2;
        const h = b2.bottom - b1.top - 2;
        out += `<rect class="marching-ants-rect" x="${x.toFixed(1)}" y="${y.toFixed(1)}" width="${w.toFixed(1)}" height="${h.toFixed(1)}"/>`;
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

  document.addEventListener("click", (e) => {
    if ((state.filterPop || state.ctxMenu || state.colorPop || state.borderPop || state.sheetListOpen) &&
        !e.target.closest(".color-pop") &&
        !e.target.closest(".border-pop") &&
        !e.target.closest(".ctx-wrap") &&
        !e.target.closest("[data-filter-col]") &&
        !e.target.closest("[data-open-color]") &&
        !e.target.closest("[data-open-border]") &&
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
      if (state.copyRange) { state.copyRange = null; drawTraceArrows(); return; }
      if (state.ctxMenu || state.colorPop || state.filterPop || state.sheetListOpen) { state.ctxMenu = null; state.colorPop = null; state.filterPop = null; state.sheetListOpen = false; render(); return; }
      if (state.modal) { state.modal = null; render(); return; }
      if (state.backstage) { state.backstage = false; render(); return; }
    }
    const tag = (e.target && e.target.tagName) || "";
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
    if (state.backstage || state.modal) return;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") { e.preventDefault(); state.modal = "palette"; state.commands = await invoke("list_commands"); render(); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") { e.preventDefault(); state.modal = "find"; render(); return; }
    if ((e.ctrlKey || e.metaKey) && e.key === "1") { e.preventDefault(); state.modal = "format"; render(); return; }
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
      runCmd("home.copy", {});
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "x") {
      e.preventDefault();
      state.copyRange = { sheet: state.snap.activeSheet, r0: state.snap.selR0, c0: state.snap.selC0, r1: state.snap.selR1, c1: state.snap.selC1 };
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

  async function boot() {
    state.snap = await invoke("get_snapshot");
    applyThemeAndLocale();
    render();
  }
  boot().catch((err) => {
    document.getElementById("app").innerHTML = `<div style="padding:24px;color:#DC2626;font-family:monospace">Failed to initialize ClearGrid Studio: ${esc(err)}</div>`;
  });
})();
