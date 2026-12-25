// ClearGrid Studio — Main UI Controller (100% offline, Tauri v2 IPC, zero stubs)
(function () {
  const { esc, ic, renderBackstage, renderPivotPane, renderBottomDrawer, renderChartSvg } = window.CG_VIEWS;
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
    ctxMenu: null, // { x, y }
    colorPop: null, // { kind: "bg"|"fg", x, y }
    filterPop: null, // { col, x, y }
    sheetListOpen: false,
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
    html.dir = state.snap.locale.direction === "rtl" ? "rtl" : "ltr";
    html.lang = state.snap.locale.code || "en";
    document.title = `ClearGrid Studio — ${state.snap.fileName}`;
  }

  async function runCmd(cmd, payload, opts) {
    try {
      const res = await invoke("dispatch_command", { cmd, payload: payload || {} });
      state.snap = res.snapshot;
      applyThemeAndLocale();
      if (opts && opts.silent !== true && res.message) showToast(res.message);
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
          <button class="rib-big" data-cmd="insert.pivot">${ic("pivot")}<span>PivotTable</span></button>
          <button class="rib-big" data-cmd="insert.table">${ic("table")}<span>Table</span></button>
        </div><div class="rib-group-foot">Tables</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="insert.chart_bar">${ic("chartBar")}<span>Bar Chart</span></button>
          <button class="rib-big" data-cmd="insert.chart_line">${ic("chartLine")}<span>Line Chart</span></button>
          <button class="rib-big" data-cmd="insert.chart_pie">${ic("chartPie")}<span>Pie Chart</span></button>
        </div><div class="rib-group-foot">Charts</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="insert.sparkline">${ic("sparkline")}<span>Sparkline</span></button>
          <button class="rib-big" data-cmd="insert.checkbox">${ic("checkbox")}<span>Checkbox</span></button>
        </div><div class="rib-group-foot">Micro</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-open-modal="link">${ic("link")}<span>Link</span></button>
          <button class="rib-big" data-open-modal="comment">${ic("comment")}<span>Comment</span></button>
          <button class="rib-big" data-open-modal="symbol">${ic("symbol")}<span>Symbol</span></button>
        </div><div class="rib-group-foot">Links &amp; Text</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="insert.sheet">${ic("plus")}<span>New Sheet</span></button>
        </div><div class="rib-group-foot">Sheets</div></div>`;
    }

    if (state.tab === "Draw") {
      const tools = [["select", "cursor", "Select"], ["pen", "pen", "Pen"], ["highlighter", "brush", "Highlighter"]];
      const colors = ["#0F7643", "#2563EB", "#D97706", "#DC2626", "#7C3AED", "#191C1E"];
      return `
        <div class="rib-group"><div class="rib-group-body">
          ${tools.map(([id, icon, lbl]) => `<button class="rib-big ${s.drawTool === id ? "active" : ""}" data-cmd="draw.tool" data-arg-tool="${id}">${ic(icon)}<span>${lbl}</span></button>`).join("")}
        </div><div class="rib-group-foot">Tools</div></div>
        <div class="rib-group"><div class="rib-group-body" style="align-items:center;gap:6px;padding-top:12px">
          ${colors.map((c) => `<button class="swatch" style="background:${c};${s.drawColor === c ? "outline:2px solid var(--accent);outline-offset:1px" : ""}" title="${c}" data-cmd="draw.color" data-arg-color="${c}"></button>`).join("")}
        </div><div class="rib-group-foot">Ink Color</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="draw.clear">${ic("trash")}<span>Clear Ink</span></button>
        </div><div class="rib-group-foot">Edit</div></div>`;
    }

    if (state.tab === "Page Layout") {
      return `
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="page.orientation">${ic("pageLayout")}<span>${s.settings.pageOrientation === "landscape" ? "Landscape" : "Portrait"}</span></button>
          <div class="rib-col" style="justify-content:center;gap:4px">
            <select class="rib-select" id="rib-page-size">${["A4", "Letter", "Legal"].map((p) => `<option ${s.settings.pageSize === p ? "selected" : ""}>${p}</option>`).join("")}</select>
            <select class="rib-select" id="rib-page-margins">${["normal", "narrow", "wide"].map((m) => `<option value="${m}" ${s.settings.pageMargins === m ? "selected" : ""}>Margins: ${m}</option>`).join("")}</select>
          </div>
          <button class="rib-big" data-cmd="page.print_area">${ic("table")}<span>Print Area</span></button>
        </div><div class="rib-group-foot">Page Setup</div></div>
        <div class="rib-group"><div class="rib-group-body" style="align-items:center;gap:6px">
          <button class="rib-sm" data-cmd="page.scale" data-arg-value="${Math.max(50, s.settings.pageScale - 10)}">−10%</button>
          <b style="min-width:42px;text-align:center">${s.settings.pageScale}%</b>
          <button class="rib-sm" data-cmd="page.scale" data-arg-value="${Math.min(200, s.settings.pageScale + 10)}">+10%</button>
        </div><div class="rib-group-foot">Scale to Fit</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-open-bs="print">${ic("print")}<span>Print Preview</span></button>
        </div><div class="rib-group-foot">Output</div></div>`;
    }

    if (state.tab === "Formulas") {
      return `
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-open-modal="fn">${ic("fx")}<span>Insert<br>Function</span></button>
          <button class="rib-big" data-cmd="home.autosum" data-arg-func="SUM">${ic("sum")}<span>AutoSum</span></button>
          <div class="rib-col">
            <button class="rib-sm" data-open-fn-cat="Financial">Financial</button>
            <button class="rib-sm" data-open-fn-cat="Logical">Logical</button>
            <button class="rib-sm" data-open-fn-cat="Lookup">Lookup &amp; Ref</button>
          </div>
          <div class="rib-col">
            <button class="rib-sm" data-open-fn-cat="Math">Math &amp; Trig</button>
            <button class="rib-sm" data-open-fn-cat="Stats">Statistical</button>
            <button class="rib-sm" data-open-fn-cat="Text">Text &amp; Date</button>
          </div>
        </div><div class="rib-group-foot">Function Library (${s.fnCount})</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-open-modal="names">${ic("format")}<span>Name<br>Manager</span></button>
        </div><div class="rib-group-foot">Defined Names</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <div class="rib-col">
            <button class="rib-sm" data-cmd="formulas.trace_precedents">${ic("chevR")} Trace Precedents</button>
            <button class="rib-sm" data-cmd="formulas.trace_dependents">${ic("chevL")} Trace Dependents</button>
            <button class="rib-sm" data-cmd="formulas.remove_arrows">${ic("x")} Remove Arrows</button>
          </div>
          <button class="rib-big ${state.drawer === "xray" && state.xrayTab === "trace" ? "active" : ""}" data-open-xray="trace">${ic("xray")}<span>X-Ray<br>Debugger</span></button>
          <button class="rib-big ${state.drawer === "xray" && state.xrayTab === "heatmap" ? "active" : ""}" data-cmd="formulas.heatmap">${ic("heatmap")}<span>Recalc<br>Heatmap</span></button>
        </div><div class="rib-group-foot">Formula Auditing</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="formulas.recalc">${ic("play")}<span>Calculate<br>Now</span></button>
          <button class="rib-big ${s.settings.showFormulas ? "active" : ""}" data-cmd="formulas.show_formulas">${ic("fx")}<span>Show<br>Formulas</span></button>
        </div><div class="rib-group-foot">Calculation</div></div>`;
    }

    if (state.tab === "Data") {
      return `
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="data.import_csv">${ic("download")}<span>From CSV</span></button>
        </div><div class="rib-group-foot">Get Data</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="data.sort_asc">${ic("sortAsc")}<span>Sort A→Z</span></button>
          <button class="rib-big" data-cmd="data.sort_desc">${ic("sortDesc")}<span>Sort Z→A</span></button>
          <button class="rib-big ${s.filterRange ? "active" : ""}" data-cmd="data.filter_toggle">${ic("filter")}<span>Filter</span></button>
          <button class="rib-sm" style="align-self:center" data-cmd="data.filter_clear">Clear</button>
        </div><div class="rib-group-foot">Sort &amp; Filter</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="data.text_to_columns" data-open-modal="textcols">${ic("table")}<span>Text to<br>Columns</span></button>
          <button class="rib-big" data-cmd="data.dedupe">${ic("deleteRow")}<span>Remove<br>Duplicates</span></button>
          <button class="rib-big" data-open-modal="goalseek">${ic("goalSeek")}<span>Goal Seek</span></button>
          <button class="rib-big" data-cmd="data.subtotal">${ic("sum")}<span>Subtotal</span></button>
        </div><div class="rib-group-foot">Data Tools</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big ${s.pivot.open ? "active" : ""}" data-cmd="data.pivot_toggle">${ic("pivot")}<span>Pivot Fields</span></button>
        </div><div class="rib-group-foot">Analyze</div></div>`;
    }

    if (state.tab === "Review") {
      return `
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big ${state.drawer === "pr" ? "active" : ""}" data-open-pr="1">${ic("prDiff")}<span>Agent PR<br>Diff (${prCount})</span></button>
          <div class="rib-pr-stack">
            <button class="btn-accent-sm" data-cmd="review.pr_accept_all">${ic("check")} Accept Change</button>
            <button class="btn-danger-outline" data-cmd="review.pr_reject_all">${ic("x")} Reject Change</button>
          </div>
        </div><div class="rib-group-foot">Agent PR Diff</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="review.risk_audit" data-open-xray="1">${ic("risk")}<span>Risk Audit</span></button>
          <button class="rib-big" data-open-bs="info">${ic("info")}<span>Workbook<br>Stats</span></button>
        </div><div class="rib-group-foot">Audit</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-open-modal="comment">${ic("comment")}<span>New<br>Comment</span></button>
          <button class="rib-big ${s.settings.showComments ? "active" : ""}" data-cmd="review.comments_toggle">${ic("comment")}<span>Show<br>Comments</span></button>
        </div><div class="rib-group-foot">Comments</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big ${s.protected ? "active" : ""}" data-cmd="review.protect_toggle">${ic("protect")}<span>${s.protected ? "Unprotect" : "Protect"}<br>Sheet</span></button>
        </div><div class="rib-group-foot">Protect</div></div>`;
    }

    if (state.tab === "View") {
      return `
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big ${s.settings.viewMode === "normal" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="normal">${ic("normalView")}<span>Normal</span></button>
          <button class="rib-big ${s.settings.viewMode === "break" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="break">${ic("pageBreak")}<span>Page Break</span></button>
          <button class="rib-big ${s.settings.viewMode === "layout" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="layout">${ic("pageLayout")}<span>Page Layout</span></button>
        </div><div class="rib-group-foot">Workbook Views</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <div class="rib-col" style="padding:2px 4px;gap:2px">
            <label class="rib-sm"><input type="checkbox" ${s.settings.showGridlines ? "checked" : ""} data-toggle-cmd="view.gridlines"> Gridlines</label>
            <label class="rib-sm"><input type="checkbox" ${s.settings.showHeadings ? "checked" : ""} data-toggle-cmd="view.headings"> Headings</label>
          </div>
          <div class="rib-col" style="padding:2px 4px;gap:2px">
            <label class="rib-sm"><input type="checkbox" ${s.settings.showFormulaBar ? "checked" : ""} data-toggle-cmd="view.formula_bar"> Formula Bar</label>
            <label class="rib-sm"><input type="checkbox" ${s.settings.showRuler ? "checked" : ""} data-toggle-cmd="view.ruler"> Ruler</label>
          </div>
        </div><div class="rib-group-foot">Show</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="view.freeze_top_row">${ic("freeze")}<span>Freeze<br>Top Row</span></button>
          <button class="rib-big" data-cmd="view.freeze_first_col">${ic("freeze")}<span>Freeze<br>First Col</span></button>
          <button class="rib-big" data-cmd="view.freeze_panes">${ic("freeze")}<span>Freeze<br>Selection</span></button>
          <button class="rib-sm" style="align-self:center" data-cmd="view.unfreeze">Unfreeze</button>
        </div><div class="rib-group-foot">Window</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-cmd="view.zoom" data-arg-value="100">${ic("search")}<span>100%</span></button>
          <button class="rib-big" data-cmd="view.theme">${ic(s.settings.theme === "dark" ? "sun" : "moon")}<span>Theme</span></button>
        </div><div class="rib-group-foot">Zoom &amp; Theme</div></div>`;
    }

    if (state.tab === "Automate") {
      return `
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big ${s.settings.macroRecording ? "active" : ""}" data-cmd="automate.record_toggle">${ic("rec")}<span>${s.settings.macroRecording ? "Stop" : "Record"}<br>Steps</span></button>
          <button class="rib-big" data-cmd="automate.replay">${ic("play")}<span>Replay<br>(${s.settings.recordedSteps.length})</span></button>
          <button class="rib-big" data-cmd="automate.clear">${ic("trash")}<span>Clear</span></button>
        </div><div class="rib-group-foot">Macro Recorder</div></div>
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-open-pr="1">${ic("prDiff")}<span>Agent<br>Branches</span></button>
          <button class="rib-big" data-cmd="review.pr_create_demo">${ic("plus")}<span>Load Demo<br>PR #42</span></button>
        </div><div class="rib-group-foot">Agent Sandbox</div></div>`;
    }

    if (state.tab === "Help") {
      return `
        <div class="rib-group"><div class="rib-group-body">
          <button class="rib-big" data-open-modal="help">${ic("info")}<span>Shortcuts &amp;<br>About</span></button>
          <button class="rib-big" data-open-modal="palette">${ic("search")}<span>Command<br>Search</span></button>
          <button class="rib-big" data-open-modal="fn">${ic("fx")}<span>Function<br>Docs</span></button>
        </div><div class="rib-group-foot">ClearGrid Studio Help</div></div>`;
    }

    // Default: Home (classic 7-group order matching Stitch screen)
    return `
      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-cmd="home.paste">${ic("paste")}<span>Paste</span></button>
        <div class="rib-col">
          <button class="rib-sm" data-cmd="home.cut">${ic("cut")} Cut</button>
          <button class="rib-sm" data-cmd="home.copy">${ic("copy")} Copy</button>
          <button class="rib-sm ${s.formatPainterActive ? "active" : ""}" data-cmd="home.format_painter">${ic("brush")} Format Painter</button>
        </div>
      </div><div class="rib-group-foot">Clipboard<button class="rib-launcher" title="Paste Special" data-open-modal="paste_special">↘</button></div></div>

      <div class="rib-group"><div class="rib-group-body">
        <div class="rib-col">
          <div class="rib-row">
            <select class="rib-select" id="rib-font-fam" style="width:94px">${["Inter", "Segoe UI", "Calibri", "Arial", "Consolas"].map((f) => `<option ${(ac.fontFamily || "Inter") === f ? "selected" : ""}>${f}</option>`).join("")}</select>
            <select class="rib-select" id="rib-font-sz" style="width:44px">${[9, 10, 11, 12, 13, 14, 16, 18, 20, 24].map((z) => `<option value="${z}" ${(ac.fontSize || 11) === z ? "selected" : ""}>${z}</option>`).join("")}</select>
            <button class="rib-ico" title="Increase font size" data-cmd="home.font_inc"><b>A⁺</b></button>
            <button class="rib-ico" title="Decrease font size" data-cmd="home.font_dec"><b>A⁻</b></button>
          </div>
          <div class="rib-row">
            <button class="rib-ico ${ac.bold ? "active" : ""}" title="Bold (Ctrl+B)" data-cmd="home.bold"><b>B</b></button>
            <button class="rib-ico ${ac.italic ? "active" : ""}" title="Italic (Ctrl+I)" data-cmd="home.italic"><i>I</i></button>
            <button class="rib-ico ${ac.underline ? "active" : ""}" title="Underline (Ctrl+U)" data-cmd="home.underline"><u>U</u></button>
            <button class="rib-ico ${ac.strikethrough ? "active" : ""}" title="Strikethrough" data-cmd="home.strike"><s>S</s></button>
            <div class="rib-sep-v"></div>
            <button class="rib-ico" title="All Borders" data-cmd="home.border" data-arg-style="all">${ic("borders")}</button>
            <button class="rib-ico" title="Fill Color" data-open-color="bg">${ic("fill")}<span class="color-bar" style="background:${ac.bgColor || "#FEF08A"}"></span></button>
            <button class="rib-ico" title="Font Color" data-open-color="fg"><b style="font-size:12px">A</b><span class="color-bar" style="background:${ac.fgColor || "#DC2626"}"></span></button>
          </div>
        </div>
      </div><div class="rib-group-foot">Font<button class="rib-launcher" title="Format Cells — Font" data-open-fmt="Font">↘</button></div></div>

      <div class="rib-group"><div class="rib-group-body">
        <div class="rib-col">
          <div class="rib-row">
            <button class="rib-ico ${ac.vAlign === "top" ? "active" : ""}" title="Align Top" data-cmd="home.align_v" data-arg-value="top">${ic("alignTop")}</button>
            <button class="rib-ico ${ac.vAlign === "middle" ? "active" : ""}" title="Align Middle" data-cmd="home.align_v" data-arg-value="middle">${ic("alignMid")}</button>
            <button class="rib-ico ${ac.vAlign === "bottom" ? "active" : ""}" title="Align Bottom" data-cmd="home.align_v" data-arg-value="bottom">${ic("alignBot")}</button>
            <div class="rib-sep-v"></div>
            <button class="rib-sm ${ac.wrap ? "active" : ""}" data-cmd="home.wrap">${ic("wrap")} Wrap Text</button>
          </div>
          <div class="rib-row">
            <button class="rib-ico ${ac.hAlign === "left" ? "active" : ""}" title="Align Left" data-cmd="home.align_h" data-arg-value="left">${ic("alignL")}</button>
            <button class="rib-ico ${ac.hAlign === "center" ? "active" : ""}" title="Align Center" data-cmd="home.align_h" data-arg-value="center">${ic("alignC")}</button>
            <button class="rib-ico ${ac.hAlign === "right" ? "active" : ""}" title="Align Right" data-cmd="home.align_h" data-arg-value="right">${ic("alignR")}</button>
            <div class="rib-sep-v"></div>
            <button class="rib-sm" data-cmd="home.merge">${ic("merge")} Merge &amp; Center</button>
          </div>
        </div>
      </div><div class="rib-group-foot">Alignment<button class="rib-launcher" title="Format Cells — Alignment" data-open-fmt="Alignment">↘</button></div></div>

      <div class="rib-group"><div class="rib-group-body">
        <div class="rib-col">
          <div class="rib-row">
            <select class="rib-select" id="rib-num-fmt" style="width:108px">
              ${[["general", "General"], ["currency", "Accounting"], ["number2", "Number"], ["percent", "Percent"], ["comma", "Comma"], ["date", "Date"], ["time", "Time"]].map(([k, l]) => `<option value="${k}" ${(ac.numFmt || "general") === k ? "selected" : ""}>${l}</option>`).join("")}
            </select>
          </div>
          <div class="rib-row">
            <button class="rib-ico" title="Currency" data-cmd="home.currency"><b>$</b></button>
            <button class="rib-ico" title="Percent" data-cmd="home.percent"><b>%</b></button>
            <button class="rib-ico" title="Comma" data-cmd="home.comma"><b>,</b></button>
            <button class="rib-sm" title="Increase Decimal" data-cmd="home.dec_inc">.00</button>
            <button class="rib-sm" title="Decrease Decimal" data-cmd="home.dec_dec">.0</button>
          </div>
        </div>
      </div><div class="rib-group-foot">Number<button class="rib-launcher" title="Format Cells — Number" data-open-fmt="Number">↘</button></div></div>

      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-open-modal="condfmt">${ic("condFmt")}<span>Conditional<br>Formatting</span></button>
        <button class="rib-big" data-cmd="home.format_table">${ic("table")}<span>Format as<br>Table</span></button>
        <button class="rib-big" data-cmd="home.cell_style" data-arg-style="good">${ic("styles")}<span>Cell<br>Styles</span></button>
      </div><div class="rib-group-foot">Styles</div></div>

      <div class="rib-group"><div class="rib-group-body">
        <button class="rib-big" data-cmd="home.insert_row">${ic("insertRow")}<span>Insert</span></button>
        <button class="rib-big" data-cmd="home.delete_row">${ic("deleteRow")}<span>Delete</span></button>
        <button class="rib-big" data-open-fmt="Number">${ic("format")}<span>Format</span></button>
      </div><div class="rib-group-foot">Cells</div></div>

      <div class="rib-group"><div class="rib-group-body">
        <div class="rib-col">
          <button class="rib-sm" data-cmd="home.autosum" data-arg-func="SUM">${ic("sum")} AutoSum</button>
          <button class="rib-sm" data-cmd="home.fill_down">↓ Fill Down</button>
          <button class="rib-sm" data-cmd="home.clear_contents">${ic("x")} Clear</button>
        </div>
        <button class="rib-big" data-cmd="data.filter_toggle">${ic("filter")}<span>Sort &amp;<br>Filter</span></button>
        <button class="rib-big" data-open-modal="find">${ic("search")}<span>Find &amp;<br>Select</span></button>
      </div><div class="rib-group-foot">Editing</div></div>`;
  }

  function renderGrid() {
    const s = state.snap;
    const map = cellMap();
    const hiddenRows = new Set(s.hiddenRows || []);
    const numCols = 16;
    const numRows = 32;
    const scale = (s.zoom || 100) / 100;

    let colgroup = `<col style="width:38px">`;
    for (let c = 0; c < numCols; c++) {
      const w = Math.round((s.colWidths[c] || 96) * scale);
      colgroup += `<col style="width:${w}px">`;
    }

    let thead = "";
    if (s.settings.showHeadings) {
      thead = `<tr><th class="grid-corner"></th>`;
      for (let c = 0; c < numCols; c++) {
        const isAct = c >= s.selC0 && c <= s.selC1;
        const freezeStyle = c < s.freezeCols ? `style="position:sticky;left:${38 + c * 96}px;z-index:26"` : "";
        thead += `<th class="col-hdr ${isAct ? "active" : ""}" data-col-hdr="${c}" ${freezeStyle}>${colLetters(c)}<span class="col-resize" data-resize-col="${c}" title="Drag to resize, double-click to AutoFit"></span></th>`;
      }
      thead += `</tr>`;
    }

    let tbody = "";
    for (let r = 0; r < numRows; r++) {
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
        if (isAct) classes.push("active-cell");
        if (cell) {
          if (cell.wrap) classes.push("wrap");
          if (cell.isError) classes.push("is-error");
          if (cell.traceRole === "precedent") classes.push("trace-prec");
          if (cell.traceRole === "dependent") classes.push("trace-dep");
          if (cell.prStatus) classes.push("pr-cell");
          if (cell.border === "all") classes.push("b-all");
          else if (cell.border === "bottom") classes.push("b-bottom");
          else if (cell.border === "top") classes.push("b-top");
          else if (cell.border === "top_bottom") classes.push("b-top-bottom");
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
        if (cell && cell.inFilterRow) inner += `<button class="filter-arrow" data-filter-col="${c}" title="Filter column">▾</button>`;
        if (isAct && state.editing && state.editing.row === r && state.editing.col === c) {
          inner += `<input id="inline-editor" class="inline-editor" value="${esc(state.editing.text)}">`;
        }
        if (isAct && !state.editing) inner += `<span class="fill-handle" data-fill-handle="1" title="Drag to fill down"></span>`;
        tbody += `<td class="${classes.join(" ")}" data-r="${r}" data-c="${c}" style="${style}">${inner}</td>`;
      }
      tbody += `</tr>`;
    }

    const dark = document.documentElement.classList.contains("dark");
    const charts = (s.charts || []).map((ch) => `
      <div class="chart-card" data-chart-id="${ch.id}" style="left:${ch.x}px;top:${ch.y}px;width:${ch.w}px;height:${ch.h}px">
        <div class="chart-head" data-chart-drag="${ch.id}">
          <div><span class="chart-title">${esc(ch.title)}</span></div>
          <div style="display:flex;align-items:center;gap:8px"><span class="chart-sub">${esc(ch.subtitle)}</span><button class="qat-btn" style="width:18px;height:18px" title="Delete chart" data-cmd="insert.chart_delete" data-arg-id="${ch.id}">${ic("x")}</button></div>
        </div>
        <div class="chart-body">${renderChartSvg(ch, dark)}
          <div class="chart-legend">${(ch.series || []).map((sr) => `<span><i class="chart-dot" style="background:${sr.color}"></i>${esc(sr.name)}</span>`).join("")}</div>
        </div>
        <div class="chart-resize" data-chart-resize="${ch.id}">◢</div>
      </div>`).join("");

    const strokes = (s.strokes || []).map((st) => {
      const pts = (st.points || []).map((p) => `${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(" ");
      return `<polyline points="${pts}" fill="none" stroke="${esc(st.color)}" stroke-width="${st.width}" stroke-linecap="round" stroke-linejoin="round" opacity="${st.tool === "highlighter" ? 0.35 : 0.95}"/>`;
    }).join("");
    const drawActive = state.tab === "Draw" && (s.drawTool === "pen" || s.drawTool === "highlighter");

    return `<div class="grid-container" id="grid-scroll">
      <table class="grid-table ${s.settings.showGridlines ? "" : "no-gridlines"}"><colgroup>${colgroup}</colgroup><thead>${thead}</thead><tbody>${tbody}</tbody></table>
      ${charts}
      <svg class="draw-overlay ${drawActive ? "active" : ""}" id="draw-overlay">${strokes}</svg>
    </div>`;
  }

  function renderModal() {
    if (!state.modal) return "";
    const s = state.snap;
    const ac = activeCell() || {};
    if (state.modal === "format") {
      const tabs = ["Number", "Alignment", "Font", "Border", "Fill", "Protection"];
      const cats = Object.keys(FMT_PRESETS);
      const presets = FMT_PRESETS[state.fmtCat] || ["general"];
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card">
        <div class="modal-head"><span>${ic("format")} Format Cells <span class="badge-pill gray" style="margin-left:6px">${esc(s.activeAddr)}</span></span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body">
          <div class="modal-tabs">${tabs.map((t) => `<button class="modal-tab ${state.fmtTab === t ? "active" : ""}" data-fmt-tab="${t}">${t}</button>`).join("")}</div>
          ${state.fmtTab === "Number" ? `
            <div style="display:grid;grid-template-columns:150px 1fr;gap:14px">
              <div style="border:1px solid var(--ribbon-border);border-radius:6px;padding:4px">${cats.map((c) => `<button class="list-row-btn ${state.fmtCat === c ? "active" : ""}" data-fmt-cat="${c}">${c}</button>`).join("")}</div>
              <div>
                <div class="sample-box"><div><div style="font-size:10px;color:var(--text-muted)">SAMPLE PREVIEW</div><div class="sample-pos">${esc(s.activeDisplay || "$230.00")}</div></div><div style="text-align:right"><div style="font-size:10px;color:var(--text-muted)">Negative value</div><div class="sample-neg">-230</div></div></div>
                <label style="font-size:11px;font-weight:600">Type:<input class="field-input" id="fmt-custom" value="${esc(state.fmtCustom)}" style="margin-top:4px;font-family:var(--font-mono)"></label>
                <div style="border:1px solid var(--ribbon-border);border-radius:6px;margin-top:8px;padding:4px;max-height:130px;overflow:auto">
                  ${presets.map((p) => `<button class="list-row-btn ${state.fmtCustom === p ? "active" : ""}" data-fmt-preset="${esc(p)}" style="font-family:var(--font-mono)">${esc(p)}</button>`).join("")}
                </div>
              </div>
            </div>` : state.fmtTab === "Font" ? `
            <div style="display:grid;grid-template-columns:1fr 1fr;gap:10px">
              <label>Font Family<select class="field-input" id="fmt-font-fam">${["Inter", "Segoe UI", "Calibri", "Arial", "Consolas"].map((f) => `<option ${ac.fontFamily === f ? "selected" : ""}>${f}</option>`).join("")}</select></label>
              <label>Size (pt)<input class="field-input" type="number" id="fmt-font-sz" value="${ac.fontSize || 11}"></label>
              <label><input type="checkbox" id="fmt-bold" ${ac.bold ? "checked" : ""}> Bold</label>
              <label><input type="checkbox" id="fmt-italic" ${ac.italic ? "checked" : ""}> Italic</label>
              <label><input type="checkbox" id="fmt-under" ${ac.underline ? "checked" : ""}> Underline</label>
              <label><input type="checkbox" id="fmt-strike" ${ac.strikethrough ? "checked" : ""}> Strikethrough</label>
            </div>` : state.fmtTab === "Alignment" ? `
            <div style="display:grid;grid-template-columns:1fr 1fr;gap:10px">
              <label>Horizontal<select class="field-input" id="fmt-halign">${["auto", "left", "center", "right"].map((a) => `<option ${ac.hAlign === a ? "selected" : ""}>${a}</option>`).join("")}</select></label>
              <label>Vertical<select class="field-input" id="fmt-valign">${["top", "middle", "bottom"].map((a) => `<option ${ac.vAlign === a ? "selected" : ""}>${a}</option>`).join("")}</select></label>
              <label><input type="checkbox" id="fmt-wrap" ${ac.wrap ? "checked" : ""}> Wrap Text</label>
            </div>` : state.fmtTab === "Border" ? `
            <div class="chip-row">${["none", "all", "bottom", "top", "top_bottom"].map((b) => `<button class="chip ${(ac.border || "none") === b ? "active" : ""}" data-cmd="home.border" data-arg-style="${b}">${b}</button>`).join("")}</div>` : state.fmtTab === "Fill" ? `
            <div class="swatch-grid" style="grid-template-columns:repeat(8,1fr)">${SWATCHES.map((c) => `<button class="swatch" style="background:${c};width:100%;height:28px" data-cmd="home.bg_color" data-arg-color="${c}"></button>`).join("")}</div>` : `
            <div><label style="display:flex;align-items:center;gap:8px"><input type="checkbox" ${s.protected ? "checked" : ""} data-toggle-cmd="review.protect_toggle"> Protect active sheet (${esc(s.activeSheet)})</label></div>`}
        </div>
        <div class="modal-foot"><button class="btn-secondary" data-close-modal="1">Cancel</button><button class="btn-primary" id="btn-apply-fmt">OK</button></div>
      </div></div>`;
    }

    if (state.modal === "fn") {
      const cats = ["All", "Recommended", "Financial", "Logical", "Lookup", "Math", "Stats", "Text", "Date", "Engineering"];
      const sel = state.fnResults.find((f) => f.name === state.fnSelected) || state.fnResults[0];
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card wide">
        <div class="modal-head"><span>${ic("fx")} Insert Function <span class="badge-pill gray" style="margin-left:6px">${s.fnCount} functions</span></span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body">
          <input class="field-input" id="fn-search-inp" placeholder="Search functions..." value="${esc(state.fnQuery)}">
          <div class="chip-row">${cats.map((c) => `<button class="chip ${state.fnCat === c ? "active" : ""}" data-fn-cat="${c}">${c}</button>`).join("")}</div>
          <div class="fn-list">${state.fnResults.map((f) => `<button class="fn-item ${sel && sel.name === f.name ? "active" : ""}" data-fn-pick="${esc(f.name)}"><b>${esc(f.name)}</b><span style="color:var(--text-muted);font-size:11px;text-align:right">${esc(f.category)} · ${esc(f.description.slice(0, 56))}</span></button>`).join("") || `<div style="padding:12px;color:var(--text-muted)">No matching functions.</div>`}</div>
          ${sel ? `<div class="fn-doc-box"><div class="fn-sig">${esc(sel.signature)}</div><div style="font-size:11.5px;margin-top:4px">${esc(sel.description)}</div></div>` : ""}
        </div>
        <div class="modal-foot"><button class="btn-secondary" data-close-modal="1">Cancel</button><button class="btn-primary" id="btn-insert-fn" ${sel ? "" : "disabled"}>Insert</button></div>
      </div></div>`;
    }

    if (state.modal === "palette") {
      const q = state.paletteQuery.toLowerCase();
      const list = state.commands.filter((c) => !q || c.label.toLowerCase().includes(q) || c.id.toLowerCase().includes(q)).slice(0, 30);
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card">
        <div class="modal-head"><span>${ic("search")} Command Search</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body">
          <input class="field-input" id="pal-inp" placeholder="Type a command..." value="${esc(state.paletteQuery)}" autofocus>
          <div class="fn-list" style="margin-top:10px;max-height:300px">
            ${list.map((c) => `<button class="fn-item" data-pal-cmd="${esc(c.id)}"><span><b>${esc(c.label)}</b> <span style="color:var(--text-muted);font-size:10.5px">${esc(c.tab)}</span></span><span style="color:var(--text-muted);font-size:10.5px">${esc(c.shortcut)}</span></button>`).join("")}
          </div>
        </div>
      </div></div>`;
    }

    if (state.modal === "find") {
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card">
        <div class="modal-head"><span>${ic("search")} Find &amp; Replace</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body" style="display:flex;flex-direction:column;gap:8px">
          <input class="field-input" id="find-inp" placeholder="Find..." value="${esc(state.findQuery)}">
          <input class="field-input" id="repl-inp" placeholder="Replace with...">
          <div style="display:flex;gap:6px">
            <button class="btn-secondary" id="btn-find-go">Find All</button>
            <button class="btn-secondary" id="btn-repl-one">Replace</button>
            <button class="btn-primary" id="btn-repl-all">Replace All</button>
          </div>
          <div class="fn-list" style="max-height:180px">
            ${state.findMatches.map((m) => `<button class="fn-item" data-jump-cell="${esc(m.sheet)}!${esc(m.addr)}"><b>${esc(m.sheet)}!${esc(m.addr)}</b><span style="color:var(--text-muted)">${esc(m.display)}</span></button>`).join("") || `<div style="padding:10px;color:var(--text-muted)">Enter a term and click Find All.</div>`}
          </div>
        </div>
      </div></div>`;
    }

    if (state.modal === "comment") {
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:420px">
        <div class="modal-head"><span>${ic("comment")} Comment (${esc(s.activeAddr)})</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body"><textarea class="field-input" id="comment-txt" style="height:90px;padding:8px;resize:vertical" placeholder="Add a note for this cell...">${esc(ac.comment || "")}</textarea></div>
        <div class="modal-foot">
          ${ac.comment ? `<button class="btn-danger-outline" data-cmd="review.comment_delete" data-close-modal="1">Delete</button>` : ""}
          <button class="btn-secondary" data-close-modal="1">Cancel</button>
          <button class="btn-primary" id="btn-save-comment">Save</button>
        </div>
      </div></div>`;
    }

    if (state.modal === "link") {
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:420px">
        <div class="modal-head"><span>${ic("link")} Insert Hyperlink</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body" style="display:flex;flex-direction:column;gap:8px">
          <label>Display Text<input class="field-input" id="link-text" value="${esc(ac.raw || "")}" placeholder="ClearGrid Docs"></label>
          <label>URL<input class="field-input" id="link-url" value="${esc(ac.hyperlink || "https://")}" placeholder="https://example.com"></label>
        </div>
        <div class="modal-foot"><button class="btn-secondary" data-close-modal="1">Cancel</button><button class="btn-primary" id="btn-save-link">Insert</button></div>
      </div></div>`;
    }

    if (state.modal === "symbol") {
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:420px">
        <div class="modal-head"><span>${ic("symbol")} Insert Symbol</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body"><div class="sym-grid">${SYMBOLS.map((sym) => `<button class="sym-btn" data-cmd="insert.symbol" data-arg-symbol="${esc(sym)}" data-close-modal="1">${esc(sym)}</button>`).join("")}</div></div>
      </div></div>`;
    }

    if (state.modal === "condfmt") {
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:440px">
        <div class="modal-head"><span>${ic("condFmt")} Conditional Formatting (${esc(s.selRange)})</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body" style="display:flex;flex-direction:column;gap:6px">
          <button class="list-row-btn" data-cmd="home.cond_fmt_add" data-arg-preset="data_bar_blue" data-close-modal="1"><span>Blue Data Bars</span><span class="badge-pill blue">Range</span></button>
          <button class="list-row-btn" data-cmd="home.cond_fmt_add" data-arg-preset="data_bar_green" data-close-modal="1"><span>Green Data Bars</span><span class="badge-pill green">Range</span></button>
          <button class="list-row-btn" data-cmd="home.cond_fmt_add" data-arg-preset="icon_set_arrows" data-close-modal="1"><span>Directional Icon Set (▲ ▶ ▼)</span><span class="badge-pill amber">3-Tier</span></button>
          <button class="list-row-btn" data-cmd="home.cond_fmt_add" data-arg-preset="negative_red" data-close-modal="1"><span>Highlight Negative Values</span><span class="badge-pill red">&lt; 0</span></button>
          <button class="list-row-btn" data-cmd="home.cond_fmt_add" data-arg-preset="greater_than" data-close-modal="1"><span>Highlight Values &gt; 100</span><span class="badge-pill green">&gt; 100</span></button>
          <div class="ctx-sep"></div>
          <button class="btn-danger-outline" data-cmd="home.cond_fmt_clear" data-close-modal="1">Clear Rules on Active Sheet</button>
        </div>
      </div></div>`;
    }

    if (state.modal === "names") {
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card">
        <div class="modal-head"><span>Name Manager</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body" style="display:flex;flex-direction:column;gap:8px">
          <div style="display:grid;grid-template-columns:1fr 1.4fr auto;gap:6px">
            <input class="field-input" id="nr-name" placeholder="Name (e.g. Margin)">
            <input class="field-input" id="nr-ref" value="${esc(s.activeSheet)}!${esc(s.selRange)}">
            <button class="btn-primary" id="btn-add-name">Add</button>
          </div>
          <div class="fn-list">${s.namedRanges.map((n) => `<div class="fn-item"><b>${esc(n.name)}</b><span style="font-family:var(--font-mono);color:var(--text-muted)">${esc(n.refersTo)}</span><button class="qat-btn" data-cmd="formulas.delete_name" data-arg-name="${esc(n.name)}">${ic("trash")}</button></div>`).join("")}</div>
        </div>
      </div></div>`;
    }

    if (state.modal === "goalseek") {
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:400px">
        <div class="modal-head"><span>${ic("goalSeek")} Goal Seek</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body" style="display:flex;flex-direction:column;gap:8px">
          <label>Set cell<input class="field-input" id="gs-target" value="C4"></label>
          <label>To value<input class="field-input" type="number" id="gs-value" value="250"></label>
          <label>By changing cell<input class="field-input" id="gs-change" value="C2"></label>
        </div>
        <div class="modal-foot"><button class="btn-secondary" data-close-modal="1">Cancel</button><button class="btn-primary" id="btn-run-gs">Solve</button></div>
      </div></div>`;
    }

    if (state.modal === "paste_special") {
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:360px">
        <div class="modal-head"><span>Paste Special</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body" style="display:flex;flex-direction:column;gap:6px">
          <button class="list-row-btn" data-cmd="home.paste" data-close-modal="1">Paste All (shift formula refs)</button>
          <button class="list-row-btn" data-cmd="home.paste_values" data-close-modal="1">Paste Values Only</button>
          <button class="list-row-btn" data-cmd="home.paste_formulas" data-close-modal="1">Paste Formulas Only</button>
          <button class="list-row-btn" data-cmd="home.paste_format" data-close-modal="1">Paste Formatting Only</button>
          <button class="list-row-btn" data-cmd="home.paste_transpose" data-close-modal="1">Paste Transposed</button>
        </div>
      </div></div>`;
    }

    if (state.modal === "help") {
      return `<div class="modal-backdrop" data-close-modal="1"><div class="modal-card" style="width:460px">
        <div class="modal-head"><span>ClearGrid Studio — Shortcuts &amp; About</span><button class="qat-btn" data-close-modal="1">${ic("x")}</button></div>
        <div class="modal-body" style="display:flex;flex-direction:column;gap:6px;font-size:12px">
          <div><b>Engine:</b> Pure Rust (<code>#![forbid(unsafe_code)]</code>), ${s.fnCount} worksheet functions</div>
          <div><b>Clean-room:</b> 100% offline bundle, original SVG icons, zero third-party assets</div>
          <div class="ctx-sep"></div>
          <div style="display:grid;grid-template-columns:1fr 1fr;gap:4px">
            <span><code>F2</code> Edit active cell</span><span><code>Ctrl+K</code> Command search</span>
            <span><code>Ctrl+Z / Y</code> Undo / Redo</span><span><code>Ctrl+C / X / V</code> Clipboard</span>
            <span><code>Ctrl+B / I / U</code> Font style</span><span><code>Ctrl+1</code> Format Cells</span>
            <span><code>Ctrl+F</code> Find &amp; Replace</span><span><code>F9</code> Recalculate</span>
            <span><code>Ctrl+S / O</code> Save / Open</span><span><code>Alt+=</code> AutoSum</span>
          </div>
        </div>
        <div class="modal-foot"><button class="btn-primary" data-close-modal="1">Close</button></div>
      </div></div>`;
    }
    return "";
  }

  function renderContextMenu() {
    if (!state.ctxMenu) return "";
    const { x, y } = state.ctxMenu;
    const ac = activeCell() || {};
    return `<div class="ctx-wrap" style="left:${Math.min(x, window.innerWidth - 240)}px;top:${Math.min(y, window.innerHeight - 360)}px">
      <div class="mini-tb">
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
      </div>
      <div class="ctx-menu">
        <button class="ctx-item" data-cmd="home.cut" data-close-ctx="1"><span>Cut</span><span class="k">Ctrl+X</span></button>
        <button class="ctx-item" data-cmd="home.copy" data-close-ctx="1"><span>Copy</span><span class="k">Ctrl+C</span></button>
        <button class="ctx-item" data-open-modal="paste_special" data-close-ctx="1"><span>Paste Special…</span><span class="k">›</span></button>
        <div class="ctx-sep"></div>
        <button class="ctx-item" data-cmd="home.insert_row" data-close-ctx="1"><span>Insert Row</span></button>
        <button class="ctx-item" data-cmd="home.delete_row" data-close-ctx="1"><span>Delete Row</span></button>
        <div class="ctx-sep"></div>
        <button class="ctx-item" data-cmd="data.filter_toggle" data-close-ctx="1"><span>Filter</span><span class="k">›</span></button>
        <button class="ctx-item" data-cmd="data.sort_asc" data-close-ctx="1"><span>Sort A → Z</span></button>
        <div class="ctx-sep"></div>
        <button class="ctx-item" data-open-modal="comment" data-close-ctx="1"><span>New Comment</span></button>
        <button class="ctx-item" data-open-fmt="Number" data-close-ctx="1"><span>Format Cells…</span><span class="k">Ctrl+1</span></button>
        <button class="ctx-item" data-open-xray="trace" data-close-ctx="1"><span>X-Ray Trace Formula</span><span class="k">F9</span></button>
      </div>
    </div>`;
  }

  function renderColorPopover() {
    if (!state.colorPop) return "";
    const { kind, x, y } = state.colorPop;
    const cmd = kind === "bg" ? "home.bg_color" : "home.fg_color";
    return `<div class="color-pop" style="left:${Math.min(x, window.innerWidth - 190)}px;top:${Math.min(y, window.innerHeight - 140)}px">
      <div class="swatch-grid">${SWATCHES.map((c) => `<button class="swatch" style="background:${c}" data-cmd="${cmd}" data-arg-color="${c}" data-close-color="1"></button>`).join("")}</div>
      <button class="btn-secondary" style="width:100%;height:22px;margin-top:6px" data-cmd="${cmd}" data-arg-color="" data-close-color="1">Reset / No Color</button>
    </div>`;
  }

  function renderFilterPopover() {
    if (!state.filterPop || !state.snap) return "";
    const colDef = (state.snap.filterColumns || []).find((f) => f.col === state.filterPop.col);
    if (!colDef) return "";
    const hidden = new Set(colDef.hiddenValues || []);
    return `<div class="color-pop" style="width:210px;left:${Math.min(state.filterPop.x, window.innerWidth - 220)}px;top:${state.filterPop.y}px">
      <div style="font-weight:700;margin-bottom:6px">Filter: ${esc(colDef.label)}</div>
      <div style="max-height:160px;overflow:auto;display:flex;flex-direction:column;gap:2px">
        ${colDef.uniqueValues.map((v) => `<label class="field-check"><input type="checkbox" class="flt-chk" value="${esc(v)}" ${hidden.has(v) ? "" : "checked"}><span>${esc(v || "(Blanks)")}</span></label>`).join("")}
      </div>
      <div style="display:flex;gap:6px;margin-top:8px">
        <button class="btn-secondary" style="flex:1;height:24px" id="btn-flt-cancel">Cancel</button>
        <button class="btn-primary" style="flex:1;height:24px" id="btn-flt-apply" data-col="${colDef.col}">Apply</button>
      </div>
    </div>`;
  }

  function render() {
    if (!state.snap) return;
    const s = state.snap;
    const isDark = document.documentElement.classList.contains("dark");
    const tabButtons = [
      `<button class="tab-btn" id="btn-file-bs">File</button>`,
      ...TABS.map((t) => `<button class="tab-btn ${state.tab === t ? "active" : ""}" data-tab="${t}">${t}</button>`),
      s.pivot.open ? `<button class="tab-btn contextual" data-tab="Data">PivotTable Analyze</button>` : "",
    ].join("");

    const html = `
      <header class="title-bar">
        <div class="title-left">
          <div class="brand-badge">${ic("logo")}</div>
          <label class="autosave-wrap">AutoSave <button class="pill-switch ${s.settings.autosave ? "on" : ""}" data-cmd="file.toggle_autosave" aria-label="Toggle AutoSave"></button></label>
          <button class="qat-btn" title="Save (Ctrl+S)" data-cmd="file.save">${ic("save")}</button>
          <button class="qat-btn" title="Undo (Ctrl+Z)" data-cmd="home.undo" ${s.canUndo ? "" : "disabled"}>${ic("undo")}</button>
          <button class="qat-btn" title="Redo (Ctrl+Y)" data-cmd="home.redo" ${s.canRedo ? "" : "disabled"}>${ic("redo")}</button>
        </div>
        <div class="title-center">${esc(s.fileName)}${s.dirty ? " *" : ""}</div>
        <div class="title-right">
          <button class="cmd-search-trigger" data-open-modal="palette">${ic("search")}<span>Search commands… (Ctrl+K)</span></button>
          ${s.settings.riskBadgeEnabled ? `<button class="risk-pill ${s.riskCount ? "" : "clean"}" data-open-xray="trace" title="Open Risk Audit &amp; X-Ray">${ic("risk")}<span>RISK ${s.riskCount}</span></button>` : ""}
          <button class="qat-btn" title="Toggle Theme" data-cmd="view.theme">${ic(isDark ? "sun" : "moon")}</button>
        </div>
      </header>
      <nav class="tab-strip">${tabButtons}</nav>
      <div class="ribbon-wrap"><div class="ribbon-card">${renderRibbon()}</div></div>
      ${s.settings.showFormulaBar ? `
        <div class="formula-bar">
          <input class="name-box" id="name-box" value="${esc(s.activeAddr)}" title="Name Box">
          <div class="fx-actions">
            <button class="fx-btn cancel" title="Cancel edit (Esc)" id="fx-cancel">${ic("x")}</button>
            <button class="fx-btn ok" title="Commit edit (Enter)" id="fx-ok">${ic("check")}</button>
            <button class="fx-btn fx" title="Insert Function" data-open-modal="fn">fx</button>
          </div>
          <input class="formula-input" id="formula-input" value="${esc(s.activeFormula)}" placeholder="Enter value or formula (e.g. =SUM(C2:C3))">
          ${state.drawer === "xray" ? `<span class="eval-badge">${s.activeEvalMs.toFixed(2)} ms</span>` : ""}
          ${s.prBranch && s.prBranch.conflicts > 0 && state.drawer === "pr" ? `<span class="pr-conflict-tag">PR #42 Conflict</span>` : ""}
        </div>` : ""}
      <div class="workspace">${renderGrid()}${renderPivotPane(state)}</div>
      ${renderBottomDrawer(state)}
      <div class="sheet-bar">
        <div class="sheet-nav">
          <button class="qat-btn" style="width:18px;height:18px" id="btn-sheet-prev">${ic("chevL")}</button>
          <button class="qat-btn" style="width:18px;height:18px" id="btn-sheet-next">${ic("chevR")}</button>
          <button class="qat-btn" style="width:18px;height:18px" id="btn-sheet-list" title="All Sheets">${ic("menu")}</button>
        </div>
        <div class="sheet-tabs">
          ${s.sheets.map((sh) => `<button class="sheet-tab ${sh.name === s.activeSheet ? "active" : ""}" data-sheet="${esc(sh.name)}" title="Double-click to rename">${esc(sh.name)}</button>`).join("")}
          <button class="qat-btn" style="width:20px;height:20px" title="Add Sheet" data-cmd="insert.sheet">${ic("plus")}</button>
        </div>
        <div class="sheet-spacer">
          <div class="h-scroll-track" id="h-scroll-sync"><div class="h-scroll-thumb" id="h-scroll-thumb"></div></div>
        </div>
      </div>
      <footer class="status-bar">
        <div class="status-left"><span>${esc(s.statusMessage)}</span>${s.protected ? `<span class="badge-pill amber">Protected</span>` : ""}</div>
        <div class="status-right">
          ${s.stats.numCount > 0 ? `<span>Average: <b>${s.stats.average.toFixed(2)}</b></span><span>Count: <b>${s.stats.count}</b></span><span>Sum: <b>${s.stats.sum.toFixed(2)}</b></span>` : ""}
          <button class="view-mode-btn ${s.settings.viewMode === "normal" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="normal" title="Normal">${ic("normalView")}</button>
          <button class="view-mode-btn ${s.settings.viewMode === "break" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="break" title="Page Break">${ic("pageBreak")}</button>
          <button class="view-mode-btn ${s.settings.viewMode === "layout" ? "active" : ""}" data-cmd="view.mode" data-arg-mode="layout" title="Page Layout">${ic("pageLayout")}</button>
          <input type="range" class="zoom-slider" id="zoom-slider" min="50" max="200" step="10" value="${s.zoom}">
          <span style="min-width:34px;text-align:right">${s.zoom}%</span>
        </div>
      </footer>
      ${state.backstage ? renderBackstage(state) : ""}
      ${renderModal()}
      ${renderContextMenu()}
      ${renderColorPopover()}
      ${renderFilterPopover()}
      ${state.sheetListOpen ? `<div class="color-pop" style="left:48px;bottom:52px">${s.sheets.map((sh) => `<button class="list-row-btn ${sh.name === s.activeSheet ? "active" : ""}" data-sheet="${esc(sh.name)}">${esc(sh.name)}</button>`).join("")}</div>` : ""}`;

    const app = document.getElementById("app");
    app.innerHTML = html;
    bindEvents();
  }

  function bindEvents() {
    const q = (id) => document.getElementById(id);

    // Tab switches
    const fileBtn = q("btn-file-bs");
    if (fileBtn) fileBtn.onclick = () => { state.backstage = true; state.backstagePage = "home"; render(); };
    document.querySelectorAll("[data-tab]").forEach((el) => {
      el.onclick = () => { state.tab = el.dataset.tab; render(); };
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
        await runCmd(cmd, payload, { openXray: !!el.dataset.openXray });
      };
    });

    document.querySelectorAll("[data-toggle-cmd]").forEach((el) => {
      el.onchange = () => runCmd(el.dataset.toggleCmd, {});
    });

    // Modals / Drawers / Backstage navigation
    document.querySelectorAll("[data-open-bs]").forEach((el) => el.onclick = () => { state.backstage = true; state.backstagePage = el.dataset.openBs; render(); });
    document.querySelectorAll("[data-bs-page]").forEach((el) => el.onclick = () => { state.backstagePage = el.dataset.bsPage; render(); });
    document.querySelectorAll("[data-close-bs]").forEach((el) => el.onclick = () => { state.backstage = false; render(); });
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
    document.querySelectorAll("[data-close-modal]").forEach((el) => {
      el.onclick = (e) => { if (e.target === el || el.tagName === "BUTTON") { state.modal = null; render(); } };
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
    document.querySelectorAll("[data-filter-col]").forEach((el) => {
      el.onclick = (e) => {
        e.stopPropagation();
        const r = el.getBoundingClientRect();
        state.filterPop = { col: Number(el.dataset.filterCol), x: r.left, y: r.bottom + 2 };
        render();
      };
    });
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
      fInp.onkeydown = (e) => {
        if (e.key === "Enter") { e.preventDefault(); runCmd("cell.set", { row: state.snap.activeRow, col: state.snap.activeCol, value: fInp.value }); }
        else if (e.key === "Escape") { fInp.value = state.snap.activeFormula; fInp.blur(); }
      };
    }
    if (q("fx-ok") && fInp) q("fx-ok").onclick = () => runCmd("cell.set", { row: state.snap.activeRow, col: state.snap.activeCol, value: fInp.value });
    if (q("fx-cancel") && fInp) q("fx-cancel").onclick = () => { fInp.value = state.snap.activeFormula; };
    if (q("name-box")) q("name-box").onkeydown = (e) => {
      if (e.key === "Enter") {
        const m = q("name-box").value.trim().match(/^([A-Za-z]+)(\d+)$/);
        if (m) {
          let c = 0;
          for (const ch of m[1].toUpperCase()) c = c * 26 + (ch.charCodeAt(0) - 64);
          runCmd("cell.select", { row: Number(m[2]) - 1, col: c - 1 }, { silent: true });
        }
      }
    };

    // Grid interactions
    document.querySelectorAll("td.cell").forEach((td) => {
      const r = Number(td.dataset.r), c = Number(td.dataset.c);
      td.onclick = (e) => {
        if (e.target.closest("[data-filter-col]") || e.target.closest("[data-cb-cell]")) return;
        state.ctxMenu = null; state.colorPop = null; state.filterPop = null; state.sheetListOpen = false;
        if (e.shiftKey) {
          runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol, rowEnd: r, colEnd: c }, { silent: true });
        } else {
          state.editing = null;
          runCmd("cell.select", { row: r, col: c }, { silent: true });
        }
      };
      td.ondblclick = () => {
        const cell = state.snap.cells.find((x) => x.row === r && x.col === c);
        state.editing = { row: r, col: c, text: cell ? cell.raw : "" };
        render();
        const ed = q("inline-editor");
        if (ed) { ed.focus(); ed.setSelectionRange(ed.value.length, ed.value.length); }
      };
      td.oncontextmenu = (e) => {
        e.preventDefault();
        runCmd("cell.select", { row: r, col: c }, { silent: true }).then(() => {
          state.ctxMenu = { x: e.clientX, y: e.clientY };
          render();
        });
      };
    });

    document.querySelectorAll("[data-cb-cell]").forEach((cb) => {
      cb.onchange = (e) => {
        const [r, c] = cb.dataset.cbCell.split(":").map(Number);
        runCmd("cell.toggle_checkbox", { row: r, col: c });
      };
    });

    const ed = q("inline-editor");
    if (ed) {
      ed.onkeydown = async (e) => {
        e.stopPropagation();
        if (e.key === "Enter") {
          const { row, col } = state.editing;
          const val = ed.value;
          state.editing = null;
          await runCmd("cell.set", { row, col, value: val });
          await runCmd("cell.select", { row: row + 1, col }, { silent: true });
        } else if (e.key === "Tab") {
          e.preventDefault();
          const { row, col } = state.editing;
          const val = ed.value;
          state.editing = null;
          await runCmd("cell.set", { row, col, value: val });
          await runCmd("cell.select", { row, col: col + 1 }, { silent: true });
        } else if (e.key === "Escape") {
          state.editing = null;
          render();
        }
      };
      ed.onblur = () => {
        if (state.editing) {
          const { row, col } = state.editing;
          const val = ed.value;
          state.editing = null;
          runCmd("cell.set", { row, col, value: val });
        }
      };
    }

    // Column autofit on double-click
    document.querySelectorAll("[data-resize-col]").forEach((el) => {
      el.ondblclick = (e) => { e.stopPropagation(); runCmd("home.autofit_col", { col: Number(el.dataset.resizeCol) }); };
    });

    // Sheet tabs
    document.querySelectorAll("[data-sheet]").forEach((el) => {
      el.onclick = () => { state.sheetListOpen = false; runCmd("sheet.select", { name: el.dataset.sheet }, { silent: true }); };
      el.ondblclick = () => {
        const next = window.prompt("Rename sheet:", el.dataset.sheet);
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
        runCmd("cell.select", { sheet, row: Number(m[2]) - 1, col: c - 1 });
      }
    });

    // Backstage controls
    if (q("bs-search")) q("bs-search").oninput = (e) => { state.recentQuery = e.target.value; render(); q("bs-search").focus(); };
    document.querySelectorAll("[data-pin-path]").forEach((el) => el.onclick = () => runCmd("file.pin_recent", { path: el.dataset.pinPath }));
    document.querySelectorAll("[data-open-recent]").forEach((el) => el.onclick = () => { state.backstage = false; runCmd("file.open", { path: el.dataset.openRecent }); });
    document.querySelectorAll("[data-set-theme]").forEach((el) => el.onclick = () => runCmd("view.theme", { theme: el.dataset.setTheme }));
    document.querySelectorAll("[data-set-lang]").forEach((el) => el.onclick = () => runCmd("settings.language", { code: el.dataset.setLang }));
    if (q("btn-save-options")) q("btn-save-options").onclick = () => {
      runCmd("settings.save", {
        defaultFont: q("opt-font").value,
        defaultFontSize: Number(q("opt-font-size").value),
        showMiniToolbar: q("opt-mini").checked,
        riskBadgeEnabled: q("opt-risk").checked,
        autosave: q("opt-autosave").checked,
        calcMode: q("opt-calc-mode").value,
        maxIter: Number(q("opt-max-iter").value),
        refStyle: q("opt-ref-style").value,
        iterative: q("opt-iter").checked,
        precisionAsDisplayed: q("opt-prec").checked,
        spellCheck: q("opt-spell").checked,
        allowPlugins: q("opt-plugins").checked,
        a11yHints: q("opt-a11y").checked,
      });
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

    // Horizontal scroll sync
    const gs = q("grid-scroll"), thumb = q("h-scroll-thumb");
    if (gs && thumb) {
      const sync = () => {
        const max = Math.max(1, gs.scrollWidth - gs.clientWidth);
        const pct = Math.min(1, gs.scrollLeft / max);
        thumb.style.left = `${pct * 68}%`;
      };
      gs.onscroll = sync;
      sync();
    }

    // Chart dragging
    document.querySelectorAll("[data-chart-drag]").forEach((hdr) => {
      hdr.onmousedown = (e) => {
        if (e.target.closest("button")) return;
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
  }

  // Global keyboard shortcuts
  window.addEventListener("keydown", async (e) => {
    if (e.key === "Escape") {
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
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") { e.preventDefault(); runCmd("file.save", {}); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "o") { e.preventDefault(); runCmd("file.open", {}); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") { e.preventDefault(); runCmd("home.undo", {}); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "y") { e.preventDefault(); runCmd("home.redo", {}); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "c") { e.preventDefault(); runCmd("home.copy", {}); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "x") { e.preventDefault(); runCmd("home.cut", {}); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "v") { e.preventDefault(); runCmd("home.paste", {}); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "b") { e.preventDefault(); runCmd("home.bold", {}); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "i") { e.preventDefault(); runCmd("home.italic", {}); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "u") { e.preventDefault(); runCmd("home.underline", {}); return; }
    if (e.key === "F2") {
      e.preventDefault();
      const ac = activeCell();
      state.editing = { row: state.snap.activeRow, col: state.snap.activeCol, text: ac ? ac.raw : "" };
      render();
      const ed = document.getElementById("inline-editor");
      if (ed) ed.focus();
      return;
    }
    if (e.key === "F9") { e.preventDefault(); openXray("trace"); return; }
    if (e.key === "Delete") { e.preventDefault(); runCmd("home.clear_contents", {}); return; }
    if (e.key === "ArrowDown") { e.preventDefault(); runCmd("cell.select", { row: state.snap.activeRow + 1, col: state.snap.activeCol }, { silent: true }); return; }
    if (e.key === "ArrowUp") { e.preventDefault(); runCmd("cell.select", { row: Math.max(0, state.snap.activeRow - 1), col: state.snap.activeCol }, { silent: true }); return; }
    if (e.key === "ArrowRight") { e.preventDefault(); runCmd("cell.select", { row: state.snap.activeRow, col: state.snap.activeCol + 1 }, { silent: true }); return; }
    if (e.key === "ArrowLeft") { e.preventDefault(); runCmd("cell.select", { row: state.snap.activeRow, col: Math.max(0, state.snap.activeCol - 1) }, { silent: true }); return; }
    if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
      state.editing = { row: state.snap.activeRow, col: state.snap.activeCol, text: e.key };
      render();
      const ed = document.getElementById("inline-editor");
      if (ed) { ed.focus(); ed.setSelectionRange(ed.value.length, ed.value.length); }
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
