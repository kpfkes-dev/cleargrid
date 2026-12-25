// ClearGrid Studio — Pure offline rendering helpers for Backstage, Modals, Drawers, Side Pane & Charts.
window.CG_VIEWS = (function () {
  const esc = (s) => String(s == null ? "" : s)
    .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  const ic = (name) => (window.CG_ICONS && window.CG_ICONS[name]) || "";

  function renderMiniGridPreview(kind) {
    if (kind === "budget") {
      return `<svg width="144" height="68" viewBox="0 0 144 68" fill="none">
        <rect x="6" y="6" width="132" height="56" rx="4" fill="#fff" stroke="#E2E5EA"/>
        <rect x="6" y="6" width="132" height="12" rx="4" fill="#0F7643"/>
        <rect x="14" y="25" width="44" height="6" rx="2" fill="#CBD5E1"/>
        <rect x="14" y="36" width="38" height="6" rx="2" fill="#CBD5E1"/>
        <rect x="14" y="47" width="48" height="6" rx="2" fill="#94A3B8"/>
        <rect x="78" y="34" width="12" height="22" rx="2" fill="#0F7643"/>
        <rect x="94" y="26" width="12" height="30" rx="2" fill="#2563EB"/>
        <rect x="110" y="39" width="12" height="17" rx="2" fill="#0F7643"/>
      </svg>`;
    }
    if (kind === "tracker") {
      return `<svg width="144" height="68" viewBox="0 0 144 68" fill="none">
        <rect x="6" y="6" width="132" height="56" rx="4" fill="#fff" stroke="#E2E5EA"/>
        <rect x="14" y="16" width="10" height="10" rx="2" fill="#0F7643"/>
        <rect x="30" y="18" width="54" height="6" rx="2" fill="#94A3B8"/>
        <rect x="96" y="16" width="32" height="10" rx="5" fill="#DCFCE7"/>
        <rect x="14" y="31" width="10" height="10" rx="2" fill="#2563EB"/>
        <rect x="30" y="33" width="48" height="6" rx="2" fill="#CBD5E1"/>
        <rect x="96" y="31" width="32" height="10" rx="5" fill="#DBEAFE"/>
        <rect x="14" y="46" width="10" height="10" rx="2" stroke="#94A3B8" stroke-width="1.4"/>
        <rect x="30" y="48" width="58" height="6" rx="2" fill="#CBD5E1"/>
        <rect x="96" y="46" width="32" height="10" rx="5" fill="#FEF3C7"/>
      </svg>`;
    }
    if (kind === "schedule") {
      return `<svg width="144" height="68" viewBox="0 0 144 68" fill="none">
        <rect x="6" y="6" width="132" height="56" rx="4" fill="#fff" stroke="#E2E5EA"/>
        <rect x="14" y="16" width="28" height="6" rx="2" fill="#CBD5E1"/>
        <rect x="48" y="15" width="36" height="8" rx="3" fill="#0F7643"/>
        <rect x="14" y="31" width="28" height="6" rx="2" fill="#CBD5E1"/>
        <rect x="66" y="30" width="52" height="8" rx="3" fill="#2563EB"/>
        <rect x="14" y="46" width="28" height="6" rx="2" fill="#CBD5E1"/>
        <rect x="96" y="45" width="32" height="8" rx="3" fill="#D97706"/>
      </svg>`;
    }
    return `<svg width="144" height="68" viewBox="0 0 144 68" fill="none">
      <rect x="6" y="6" width="132" height="56" rx="4" fill="#fff" stroke="#E2E5EA"/>
      <path d="M6 20h132M6 34h132M6 48h132M39 6v56M72 6v56M105 6v56" stroke="#E5E7EB"/>
      <rect x="39" y="20" width="33" height="14" fill="#E6F4EC" stroke="#0F7643" stroke-width="1.6"/>
    </svg>`;
  }

  function renderChartSvg(ch, dark) {
    const w = 440, h = 152, padL = 42, padR = 12, padT = 10, padB = 24;
    const pw = w - padL - padR, ph = h - padT - padB;
    const textCol = dark ? "#9BA3AF" : "#5F6872";
    const gridCol = dark ? "#32363E" : "#E5E7EB";
    const labels = ch.labels || [];
    const series = ch.series || [];
    const allVals = series.flatMap((s) => s.values || []);
    const rawMax = Math.max(10, ...allVals, 1);
    const maxV = Math.ceil(rawMax / 20) * 20;

    if (ch.chartType === "pie") {
      const vals = (series[0] && series[0].values) || [1];
      const total = Math.max(1e-6, vals.reduce((a, b) => a + Math.max(0, b), 0));
      const pal = ["#0F7643", "#2563EB", "#D97706", "#7C3AED", "#DC2626", "#0D9488"];
      let ang = -Math.PI / 2;
      const cx = w / 2, cy = h / 2, r = 56;
      const slices = vals.map((v, i) => {
        const frac = Math.max(0, v) / total;
        const next = ang + frac * Math.PI * 2;
        const x1 = cx + r * Math.cos(ang), y1 = cy + r * Math.sin(ang);
        const x2 = cx + r * Math.cos(next), y2 = cy + r * Math.sin(next);
        const large = frac > 0.5 ? 1 : 0;
        const path = `M ${cx} ${cy} L ${x1.toFixed(1)} ${y1.toFixed(1)} A ${r} ${r} 0 ${large} 1 ${x2.toFixed(1)} ${y2.toFixed(1)} Z`;
        ang = next;
        return `<path d="${path}" fill="${pal[i % pal.length]}" stroke="${dark ? "#26292E" : "#fff"}" stroke-width="1.5"><title>${esc(labels[i] || "")}: ${v}</title></path>`;
      }).join("");
      return `<svg viewBox="0 0 ${w} ${h}" role="img" aria-label="${esc(ch.title)}">${slices}</svg>`;
    }

    let grid = "";
    for (let t = 0; t <= 4; t++) {
      const val = (maxV * t) / 4;
      const y = padT + ph - (ph * t) / 4;
      grid += `<line x1="${padL}" y1="${y.toFixed(1)}" x2="${w - padR}" y2="${y.toFixed(1)}" stroke="${gridCol}" stroke-width="1"/>`;
      grid += `<text x="${padL - 6}" y="${(y + 3).toFixed(1)}" text-anchor="end" font-size="9.5" fill="${textCol}">$${Math.round(val)}</text>`;
    }

    let body = "";
    const n = Math.max(1, labels.length);
    const slotW = pw / n;
    if (ch.chartType === "line") {
      series.forEach((s) => {
        const pts = (s.values || []).map((v, i) => {
          const x = padL + slotW * i + slotW / 2;
          const y = padT + ph - (Math.max(0, v) / maxV) * ph;
          return `${x.toFixed(1)},${y.toFixed(1)}`;
        }).join(" ");
        body += `<polyline points="${pts}" fill="none" stroke="${s.color}" stroke-width="2.2" stroke-linejoin="round"/>`;
        (s.values || []).forEach((v, i) => {
          const x = padL + slotW * i + slotW / 2;
          const y = padT + ph - (Math.max(0, v) / maxV) * ph;
          body += `<circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="3.2" fill="${s.color}"><title>${esc(s.name)} (${esc(labels[i])}): ${v}</title></circle>`;
        });
      });
    } else {
      const sc = Math.max(1, series.length);
      const bw = Math.min(20, (slotW * 0.62) / sc);
      const groupW = bw * sc + (sc - 1) * 3;
      series.forEach((s, si) => {
        (s.values || []).forEach((v, i) => {
          const x = padL + slotW * i + (slotW - groupW) / 2 + si * (bw + 3);
          const bh = Math.max(2, (Math.max(0, v) / maxV) * ph);
          const y = padT + ph - bh;
          body += `<rect x="${x.toFixed(1)}" y="${y.toFixed(1)}" width="${bw.toFixed(1)}" height="${bh.toFixed(1)}" rx="2.5" fill="${s.color}"><title>${esc(s.name)} (${esc(labels[i])}): ${v}</title></rect>`;
        });
      });
    }

    const xLabels = labels.map((l, i) => {
      const x = padL + slotW * i + slotW / 2;
      return `<text x="${x.toFixed(1)}" y="${h - 7}" text-anchor="middle" font-size="9.5" fill="${textCol}">${esc(String(l).slice(0, 12))}</text>`;
    }).join("");

    return `<svg viewBox="0 0 ${w} ${h}" role="img" aria-label="${esc(ch.title)}">${grid}${body}${xLabels}</svg>`;
  }

  function renderBackstage(state) {
    const s = state.snap;
    const page = state.backstagePage || "home";
    const railItems = [
      ["home", "home", "Home"],
      ["info", "info", "Info"],
      ["new", "filePlus", "New"],
      ["open", "folderOpen", "Open"],
      ["sep"],
      ["saveas", "save", "Save As"],
      ["export", "download", "Export"],
      ["print", "print", "Print"],
    ];
    const rail = railItems.map((it) => {
      if (it[0] === "sep") return `<div class="bs-sep"></div>`;
      return `<button class="bs-nav ${page === it[0] ? "active" : ""}" data-bs-page="${it[0]}">${ic(it[1])}<span>${it[2]}</span></button>`;
    }).join("");

    let body = "";
    if (page === "home" || page === "new") {
      const q = (state.recentQuery || "").toLowerCase();
      const tab = state.recentTab || "recent";
      const files = (s.recentFiles || []).filter((f) => {
        if (tab === "pinned" && !f.pinned) return false;
        if (q && !f.name.toLowerCase().includes(q) && !f.folder.toLowerCase().includes(q)) return false;
        return true;
      });
      body = `
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:14px">
          <div><h1 class="bs-h1">${page === "new" ? "New Workbook" : "Home"}</h1><div class="bs-sub">Start a new workbook or pick up where you left off.</div></div>
          <input class="field-input" id="bs-search" style="width:260px" placeholder="Search workbooks &amp; templates..." value="${esc(state.recentQuery || "")}">
        </div>
        <div style="font-weight:700;font-size:12.5px;margin-bottom:10px">Templates</div>
        <div class="tpl-grid">
          <button class="tpl-card" data-cmd="file.new_blank" data-close-bs="1"><div class="tpl-preview">${renderMiniGridPreview("blank")}</div><div style="font-weight:700">Blank Workbook</div><div style="font-size:11px;color:var(--text-muted)">Clean 1M-row spreadsheet</div></button>
          <button class="tpl-card" data-cmd="file.new_budget" data-close-bs="1"><div class="tpl-preview">${renderMiniGridPreview("budget")}</div><div style="font-weight:700">Monthly Budget</div><div style="font-size:11px;color:var(--text-muted)">Plan vs actuals + variance chart</div></button>
          <button class="tpl-card" data-cmd="file.new_tracker" data-close-bs="1"><div class="tpl-preview">${renderMiniGridPreview("tracker")}</div><div style="font-weight:700">Task Tracker</div><div style="font-size:11px;color:var(--text-muted)">Checkboxes &amp; status pills</div></button>
          <button class="tpl-card" data-cmd="file.new_schedule" data-close-bs="1"><div class="tpl-preview">${renderMiniGridPreview("schedule")}</div><div style="font-weight:700">Project Schedule</div><div style="font-size:11px;color:var(--text-muted)">Timeline bars &amp; milestones</div></button>
        </div>
        <div class="modal-tabs">
          <button class="modal-tab ${tab === "recent" ? "active" : ""}" data-recent-tab="recent">Recent (${s.recentFiles.length})</button>
          <button class="modal-tab ${tab === "pinned" ? "active" : ""}" data-recent-tab="pinned">Pinned (${s.recentFiles.filter((f) => f.pinned).length})</button>
        </div>
        <div>
          <div class="recent-row" style="font-weight:600;color:var(--text-muted);font-size:11px"><span>Type</span><span>Name</span><span>Location</span><span>Modified</span><span>Pin</span></div>
          ${files.map((f) => `
            <div class="recent-row">
              <span class="ext-badge ${f.ext === "xlsx" ? "blue" : f.ext === "csv" ? "gray" : ""}">.${esc(f.ext)}</span>
              <button style="text-align:left;font-weight:600" data-open-recent="${esc(f.path)}">${esc(f.name)}</button>
              <span style="color:var(--text-muted)">${esc(f.folder)}</span>
              <span style="color:var(--text-muted)">${esc(f.modified)}</span>
              <button class="qat-btn" title="Pin/Unpin" data-pin-path="${esc(f.path)}" style="color:${f.pinned ? "var(--accent)" : "var(--text-muted)"}">${ic("pin")}</button>
            </div>`).join("") || `<div style="padding:18px;color:var(--text-muted)">No matching workbooks.</div>`}
        </div>`;
    } else if (page === "info") {
      const totalCells = s.sheets.reduce((a, b) => a + b.cellCount, 0);
      const totalFormulas = s.sheets.reduce((a, b) => a + b.formulaCount, 0);
      const totalErrs = s.sheets.reduce((a, b) => a + b.errorCount, 0);
      body = `
        <h1 class="bs-h1">Workbook Info</h1><div class="bs-sub">${esc(s.fileName)} · ${esc(s.filePath || "Unsaved in-memory workbook")}</div>
        <div class="tpl-grid">
          <div class="opt-card"><div style="color:var(--text-muted);font-size:11px">Sheets</div><div style="font-size:24px;font-weight:700">${s.sheets.length}</div></div>
          <div class="opt-card"><div style="color:var(--text-muted);font-size:11px">Populated Cells</div><div style="font-size:24px;font-weight:700">${totalCells}</div></div>
          <div class="opt-card"><div style="color:var(--text-muted);font-size:11px">Formulas</div><div style="font-size:24px;font-weight:700">${totalFormulas}</div></div>
          <div class="opt-card"><div style="color:var(--text-muted);font-size:11px">Risk Score</div><div style="font-size:24px;font-weight:700;color:${s.riskCount ? "var(--amber)" : "var(--accent)"}">${s.riskScore} (${esc(s.riskLabel)})</div></div>
        </div>
        <div class="opt-card"><h3>Sheets Breakdown <span>${totalErrs} formula errors</span></h3>
          ${s.sheets.map((sh) => `<div class="finding-row"><b>${esc(sh.name)}</b><span>${sh.cellCount} cells · ${sh.formulaCount} formulas · ${sh.errorCount} errors</span></div>`).join("")}
        </div>
        <div style="display:flex;gap:8px">
          <button class="btn-primary" data-cmd="review.risk_audit" data-open-xray="1">Run Risk Audit</button>
          <button class="btn-secondary" data-cmd="file.save">Save Workbook</button>
        </div>`;
    } else if (page === "open") {
      body = `
        <h1 class="bs-h1">Open Workbook</h1><div class="bs-sub">Open .xlsx, .cgrid, .csv, or .tsv files directly via native OS dialog.</div>
        <div class="opt-card" style="display:flex;align-items:center;justify-content:space-between">
          <div><div style="font-weight:700">Browse Local Files</div><div style="color:var(--text-muted);font-size:11.5px">Supports ECMA-376 .xlsx round-trip, native .cgrid, CSV, and TSV.</div></div>
          <button class="btn-primary" data-cmd="file.open" data-close-bs="1">Browse...</button>
        </div>`;
    } else if (page === "saveas" || page === "export") {
      body = `
        <h1 class="bs-h1">${page === "export" ? "Export" : "Save As"}</h1><div class="bs-sub">Choose a target format. Formulas, comments, CF rules, AutoFilter, freeze panes, and charts are preserved in .xlsx.</div>
        <div class="tpl-grid">
          <button class="tpl-card" data-cmd="file.export_xlsx"><div style="font-size:20px;font-weight:700;color:var(--blue)">.xlsx</div><div style="font-weight:700;margin-top:6px">Excel Workbook</div><div style="font-size:11px;color:var(--text-muted)">ECMA-376 lossless OOXML</div></button>
          <button class="tpl-card" data-cmd="file.export_cgrid"><div style="font-size:20px;font-weight:700;color:var(--accent)">.cgrid</div><div style="font-weight:700;margin-top:6px">ClearGrid Native</div><div style="font-size:11px;color:var(--text-muted)">Diff-friendly text format</div></button>
          <button class="tpl-card" data-cmd="file.export_csv"><div style="font-size:20px;font-weight:700;color:var(--amber)">.csv</div><div style="font-weight:700;margin-top:6px">CSV (UTF-8)</div><div style="font-size:11px;color:var(--text-muted)">Comma-separated active sheet</div></button>
          <button class="tpl-card" data-cmd="file.export_tsv"><div style="font-size:20px;font-weight:700;color:var(--purple)">.tsv</div><div style="font-weight:700;margin-top:6px">TSV (Tab)</div><div style="font-size:11px;color:var(--text-muted)">Tab-separated active sheet</div></button>
        </div>`;
    } else if (page === "print") {
      body = `
        <h1 class="bs-h1">Print &amp; Page Setup</h1><div class="bs-sub">Configure layout before printing or exporting.</div>
        <div class="opt-card">
          <div style="display:grid;grid-template-columns:1fr 1fr;gap:12px">
            <label>Orientation<select class="field-input" id="pr-orient"><option value="portrait" ${s.settings.pageOrientation === "portrait" ? "selected" : ""}>Portrait</option><option value="landscape" ${s.settings.pageOrientation === "landscape" ? "selected" : ""}>Landscape</option></select></label>
            <label>Paper Size<select class="field-input" id="pr-size"><option value="A4" ${s.settings.pageSize === "A4" ? "selected" : ""}>A4</option><option value="Letter" ${s.settings.pageSize === "Letter" ? "selected" : ""}>Letter</option><option value="Legal" ${s.settings.pageSize === "Legal" ? "selected" : ""}>Legal</option></select></label>
            <label>Margins<select class="field-input" id="pr-margins"><option value="normal" ${s.settings.pageMargins === "normal" ? "selected" : ""}>Normal</option><option value="narrow" ${s.settings.pageMargins === "narrow" ? "selected" : ""}>Narrow</option><option value="wide" ${s.settings.pageMargins === "wide" ? "selected" : ""}>Wide</option></select></label>
            <label>Scale (%)<input class="field-input" type="number" id="pr-scale" min="25" max="200" value="${s.settings.pageScale}"></label>
            <label>Header<input class="field-input" id="pr-header" value="${esc(s.settings.headerText)}"></label>
            <label>Footer<input class="field-input" id="pr-footer" value="${esc(s.settings.footerText)}"></label>
          </div>
          <div style="margin-top:14px;display:flex;gap:8px"><button class="btn-primary" id="btn-apply-print">Apply &amp; Print Preview</button></div>
        </div>`;
    } else if (page === "options") {
      const cats = [
        "1. General", "2. Formulas", "3. Data & Import", "4. Proofing", "5. Save & AutoRecover",
        "6. Language", "7. Accessibility", "8. Advanced", "9. Customize Ribbon",
        "10. Quick Access Toolbar", "11. Add-ins", "12. Trust Center"
      ];
      const activeCat = state.optionsCat || 0;
      body = `
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:14px">
          <div><h1 class="bs-h1">ClearGrid Options</h1><div class="bs-sub">Configure appearance, calculation engine, and regional language preferences.</div></div>
        </div>
        <div class="opt-wrap">
          <div class="opt-cats">${cats.map((c, i) => `<button class="opt-cat ${activeCat === i ? "active" : ""}" data-opt-cat="${i}">${c}</button>`).join("")}</div>
          <div>
            <div class="opt-card">
              <h3>User Interface &amp; Typography <span class="badge-pill green">${cats[activeCat]}</span></h3>
              <div style="display:grid;grid-template-columns:1fr 1fr 120px;gap:12px;align-items:end">
                <div><div style="font-size:11px;color:var(--text-muted);margin-bottom:4px">Appearance Theme</div>
                  <div style="display:flex;gap:4px">
                    ${["light", "dark", "system"].map((t) => `<button class="btn-secondary" style="flex:1;${s.settings.theme === t ? "border-color:var(--accent);background:var(--accent-soft);color:var(--accent)" : ""}" data-set-theme="${t}">${t[0].toUpperCase() + t.slice(1)}</button>`).join("")}
                  </div>
                </div>
                <label>Default Font<select class="field-input" id="opt-font">${["Inter", "Segoe UI", "Calibri", "Arial", "Consolas"].map((f) => `<option ${s.settings.defaultFont === f ? "selected" : ""}>${f}</option>`).join("")}</select></label>
                <label>Size (pt)<input class="field-input" type="number" id="opt-font-size" min="8" max="24" value="${s.settings.defaultFontSize}"></label>
              </div>
              <div style="margin-top:10px;display:flex;gap:18px;flex-wrap:wrap">
                <label style="display:flex;align-items:center;gap:6px"><input type="checkbox" id="opt-mini" ${s.settings.showMiniToolbar ? "checked" : ""}>Show Floating Mini-Toolbar</label>
                <label style="display:flex;align-items:center;gap:6px"><input type="checkbox" id="opt-risk" ${s.settings.riskBadgeEnabled ? "checked" : ""}>Live Risk Audit Badge</label>
                <label style="display:flex;align-items:center;gap:6px"><input type="checkbox" id="opt-autosave" ${s.settings.autosave ? "checked" : ""}>AutoSave (${s.settings.autosaveInterval}s)</label>
              </div>
            </div>
            <div class="opt-card">
              <h3>Calculation &amp; Engine Settings <span>${esc(s.settings.refStyle)}</span></h3>
              <div style="display:grid;grid-template-columns:1fr 120px 120px;gap:12px">
                <label>Calculation Mode<select class="field-input" id="opt-calc-mode"><option value="auto" ${s.settings.calcMode === "auto" ? "selected" : ""}>Automatic</option><option value="autoNoTable" ${s.settings.calcMode === "autoNoTable" ? "selected" : ""}>Automatic except Tables</option><option value="manual" ${s.settings.calcMode === "manual" ? "selected" : ""}>Manual (F9)</option></select></label>
                <label>Max Iterations<input class="field-input" type="number" id="opt-max-iter" value="${s.settings.maxIter}"></label>
                <label>Ref Style<select class="field-input" id="opt-ref-style"><option value="A1" ${s.settings.refStyle === "A1" ? "selected" : ""}>A1</option><option value="R1C1" ${s.settings.refStyle === "R1C1" ? "selected" : ""}>R1C1</option></select></label>
              </div>
              <div style="margin-top:10px;display:flex;gap:18px;flex-wrap:wrap">
                <label style="display:flex;align-items:center;gap:6px"><input type="checkbox" id="opt-iter" ${s.settings.iterative ? "checked" : ""}>Iterative calculation</label>
                <label style="display:flex;align-items:center;gap:6px"><input type="checkbox" id="opt-prec" ${s.settings.precisionAsDisplayed ? "checked" : ""}>Precision as displayed</label>
                <label style="display:flex;align-items:center;gap:6px"><input type="checkbox" id="opt-spell" ${s.settings.spellCheck ? "checked" : ""}>Spell check</label>
                <label style="display:flex;align-items:center;gap:6px"><input type="checkbox" id="opt-plugins" ${s.settings.allowPlugins ? "checked" : ""}>Local WASM plugins</label>
                <label style="display:flex;align-items:center;gap:6px"><input type="checkbox" id="opt-a11y" ${s.settings.a11yHints ? "checked" : ""}>WCAG AA focus hints</label>
              </div>
            </div>
            <div class="opt-card">
              <h3>Display &amp; Formula Localization (9 i18n-locales) <span style="color:var(--accent);font-size:11.5px">Active: ${esc(s.locale.name)}</span></h3>
              <div class="locale-grid">
                ${s.locales.map((l) => `<button class="locale-tile ${s.locale.code === l.code ? "active" : ""}" data-set-lang="${l.code}"><span>${esc(l.nativeName)}</span><span style="font-size:10px;opacity:0.75">${esc(l.code)}${l.direction === "rtl" ? " RTL" : ""}</span></button>`).join("")}
              </div>
            </div>
            <div style="display:flex;justify-content:space-between;align-items:center">
              <button class="btn-secondary" data-cmd="settings.reset">Reset to Defaults</button>
              <div style="display:flex;gap:8px">
                <button class="btn-secondary" data-close-bs="1">Cancel</button>
                <button class="btn-primary" id="btn-save-options">OK</button>
              </div>
            </div>
          </div>
        </div>`;
    }

    return `<div class="backstage">
      <aside class="bs-rail">
        <div class="bs-brand"><button class="bs-back" data-close-bs="1" title="Back to grid (Esc)">${ic("chevL")}</button><span style="font-weight:700;font-size:14px">ClearGrid</span></div>
        ${rail}
        <div class="bs-foot">
          <div class="bs-sep"></div>
          <button class="bs-nav ${page === "options" ? "active" : ""}" data-bs-page="options">${ic("settings")}<span>Options</span></button>
          <div style="font-size:10px;opacity:0.75;padding:4px 12px">Formats: .xlsx · .cgrid · .csv · .tsv<br>ClearGrid Studio v1.3.0</div>
        </div>
      </aside>
      <main class="bs-main">${body}</main>
    </div>`;
  }

  function renderPivotPane(state) {
    const pv = state.snap.pivot;
    if (!pv.open) return "";
    return `<aside class="side-pane">
      <div class="side-pane-head"><span>PivotTable Fields</span><button class="qat-btn" data-cmd="data.pivot_toggle">${ic("x")}</button></div>
      <div class="side-pane-body">
        <div style="font-size:11px;color:var(--text-muted)">Source: <b>${esc(pv.sourceSheet)}!${esc(pv.sourceRange)}</b></div>
        <div style="display:flex;flex-direction:column;gap:2px">
          ${pv.fields.map((f) => {
            const isRow = pv.rowField === f;
            const isVal = pv.valueFields.includes(f);
            return `<label class="field-check"><input type="checkbox" ${isRow || isVal ? "checked" : ""} data-pv-toggle="${esc(f)}"><span>${esc(f)}</span></label>`;
          }).join("")}
        </div>
        <div><div style="font-size:10px;font-weight:700;color:var(--text-muted);margin-bottom:4px">ROWS</div>
          <div class="well-box"><select class="rib-select" id="pv-row-field" style="width:100%">${pv.fields.map((f) => `<option ${pv.rowField === f ? "selected" : ""}>${esc(f)}</option>`).join("")}</select></div>
        </div>
        <div><div style="font-size:10px;font-weight:700;color:var(--text-muted);margin-bottom:4px">VALUES (${pv.valueFields.length})</div>
          <div class="well-box">${pv.valueFields.map((v) => `<div class="well-pill blue"><span>${esc(pv.aggregation.toUpperCase())} of ${esc(v)}</span><button data-pv-remove="${esc(v)}">×</button></div>`).join("") || `<span style="font-size:11px;color:var(--text-muted)">Select numeric field</span>`}</div>
        </div>
        <label style="font-size:11px;display:flex;justify-content:space-between;align-items:center">Aggregation
          <select class="rib-select" id="pv-agg">${["sum", "average", "count", "min", "max"].map((a) => `<option value="${a}" ${pv.aggregation === a ? "selected" : ""}>${a[0].toUpperCase() + a.slice(1)}</option>`).join("")}</select>
        </label>
        <div class="live-summary-grid">
          <div class="summary-kpi"><div class="lbl">Total Primary</div><div class="val">$${pv.totalPrimary.toFixed(2)}</div></div>
          <div class="summary-kpi"><div class="lbl">Attainment</div><div class="val" style="color:var(--accent)">${pv.attainmentPct != null ? pv.attainmentPct.toFixed(1) + "%" : "—"}</div></div>
        </div>
        <button class="btn-primary" id="btn-rebuild-pivot" style="width:100%">Rebuild PivotTable</button>
      </div>
    </aside>`;
  }

  function renderBottomDrawer(state) {
    if (state.drawer === "pr") {
      const br = state.snap.prBranch;
      if (!br) return "";
      return `<section class="bottom-drawer">
        <div class="drawer-head">
          <div class="drawer-head-left">${ic("prDiff")}<span>Agent PR-Diff Review</span>
            <span class="badge-pill blue">${esc(br.title)}</span>
            <span class="badge-pill green">${br.total} pending</span>
            <span class="badge-pill amber">${br.conflicts} conflict(s)</span>
          </div>
          <div style="display:flex;gap:6px;align-items:center">
            <button class="btn-danger-outline" data-cmd="review.pr_reject_all">Reject All</button>
            <button class="btn-accent-sm" data-cmd="review.pr_accept_all">Accept All (${br.total})</button>
            <button class="qat-btn" data-close-drawer="1">${ic("x")}</button>
          </div>
        </div>
        <div class="drawer-body">
          <table class="diff-table">
            <thead><tr><th>Cell</th><th>Sheet / Segment</th><th>Previous Value</th><th>Proposed Value</th><th>Status</th><th>Decision</th></tr></thead>
            <tbody>
              ${br.diffs.map((d) => `<tr>
                <td><b>${esc(d.sheet)}!${esc(d.addr)}</b></td>
                <td>${esc(d.segment)}</td>
                <td class="diff-old">${esc(d.before)}</td>
                <td class="diff-new">${esc(d.after)}</td>
                <td><span class="badge-pill ${d.status.includes("Conflict") ? "amber" : d.status.includes("Clean") ? "green" : "blue"}">${esc(d.status)}</span></td>
                <td>${d.accepted === true ? `<span class="badge-pill green">Accepted</span>` : d.accepted === false ? `<span class="badge-pill red">Rejected</span>` :
                  `<button class="btn-accent-sm" style="height:21px;padding:0 8px" data-pr-accept="${esc(d.sheet)}|${esc(d.addr)}">Accept</button>
                   <button class="btn-danger-outline" style="height:21px;padding:0 8px" data-pr-reject="${esc(d.sheet)}|${esc(d.addr)}">Reject</button>`}</td>
              </tr>`).join("")}
            </tbody>
          </table>
        </div>
      </section>`;
    }

    if (state.drawer === "xray" && state.xray) {
      const x = state.xray;
      return `<section class="bottom-drawer">
        <div class="drawer-head">
          <div class="drawer-head-left">${ic("xray")}<span>X-Ray Formula Debugger &amp; Risk Audit</span>
            <span class="badge-pill blue">Target: ${esc(x.target)}</span>
            <span class="badge-pill ${x.findings.length ? "amber" : "green"}">Risk Score: ${x.riskScore} (${esc(x.riskLabel)})</span>
          </div>
          <div style="display:flex;gap:6px;align-items:center">
            <button class="btn-secondary" style="height:24px" data-xray-tab="trace">Trace</button>
            <button class="btn-secondary" style="height:24px" data-xray-tab="heatmap">Heatmap (${x.heatmap.length})</button>
            <button class="btn-accent-sm" data-refresh-xray="1">Re-run Audit</button>
            <button class="qat-btn" data-close-drawer="1">${ic("x")}</button>
          </div>
        </div>
        <div class="drawer-body">
          ${state.xrayTab === "heatmap" ? `
            <table class="diff-table">
              <thead><tr><th>Cell</th><th>Formula</th><th>Time (µs)</th><th>Dependents</th><th>Flag</th></tr></thead>
              <tbody>${x.heatmap.map((h) => `<tr><td><button style="font-weight:700;color:var(--accent)" data-jump-cell="${esc(state.snap.activeSheet)}!${esc(h.addr)}">${esc(h.addr)}</button></td><td style="font-family:var(--font-mono)">${esc(h.formula)}</td><td>${h.evalUs} µs</td><td>${h.dependents}</td><td>${h.volatile ? `<span class="badge-pill amber">Volatile</span>` : `<span class="badge-pill green">Stable</span>`}</td></tr>`).join("")}</tbody>
            </table>
          ` : `
          <div class="xray-grid">
            <div>
              <div style="font-weight:700;margin-bottom:6px;display:flex;justify-content:space-between"><span>Step-by-Step Evaluation Trace</span><span style="color:var(--accent)">Result: ${esc(x.result)} · ${x.evalMs.toFixed(2)} ms</span></div>
              ${x.steps.map((st, i) => `<div class="xray-step ${st.isError ? "err" : i === x.steps.length - 1 ? "final" : ""}">
                <div style="display:flex;gap:8px;align-items:center"><span class="xray-idx">${st.index}</span><div><b>${esc(st.label)}</b><div style="font-size:10.5px;color:var(--text-muted)">${esc(st.detail)}</div></div></div>
                <b style="font-family:var(--font-mono)">${esc(st.result)}</b>
              </div>`).join("")}
              <div style="font-size:11px;color:var(--text-muted);display:flex;justify-content:space-between"><span>Dependents: ${esc(x.dependents.join(", ") || "None")}</span><span style="color:var(--accent)">Circular check: ${x.circularOk ? "Passed" : "Flagged"}</span></div>
            </div>
            <div>
              <div style="font-weight:700;margin-bottom:6px;display:flex;justify-content:space-between"><span>Workbook Risk Score Breakdown</span><span style="color:var(--text-muted)">${x.findings.length} active findings</span></div>
              ${x.findings.map((f) => `<div class="finding-row">
                <div style="display:flex;gap:7px;align-items:center"><span class="badge-pill ${f.severity === "HIGH" ? "red" : f.severity === "MED" ? "amber" : "blue"}">${esc(f.severity)}</span><span>${esc(f.message)} (<b>${esc(f.sheet)}!${esc(f.cell)}</b>)</span></div>
                <button style="color:var(--blue);font-weight:600" data-jump-cell="${esc(f.sheet)}!${esc(f.cell)}">Jump</button>
              </div>`).join("") || `<div style="color:var(--accent);font-weight:600">No workbook risk findings detected.</div>`}
            </div>
          </div>`}
        </div>
      </section>`;
    }
    return "";
  }

  return { esc, ic, renderMiniGridPreview, renderChartSvg, renderBackstage, renderPivotPane, renderBottomDrawer };
})();
