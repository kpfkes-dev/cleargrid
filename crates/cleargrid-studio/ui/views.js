// ClearGrid Studio — Pure offline rendering helpers for Backstage (12 distinct Options panels), Drawers, Side Pane & Charts.
window.CG_VIEWS = (function () {
  const esc = (s) => String(s == null ? "" : s)
    .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  const ic = (name) => (window.CG_ICONS && window.CG_ICONS[name]) || "";
  const makeT = (snap) => (window.CG_I18N ? window.CG_I18N.makeT(snap) : (k) => k);
  const brText = (str) => esc(str).replace(/\n/g, "<br>");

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
    const w = 440, h = 152, padL = 44, padR = 14, padT = 10, padB = 24;
    const pw = w - padL - padR, ph = h - padT - padB;
    const textCol = dark ? "#9BA3AF" : "#5F6872";
    const gridCol = dark ? "#32363E" : "#E5E7EB";
    const labels = ch.labels || [];
    const series = ch.series || [];
    const pal = ["#0F7643", "#2563EB", "#D97706", "#7C3AED", "#DC2626", "#0D9488"];
    const allVals = series.flatMap((s) => s.values || []);
    const stackedMax = labels.reduce((mx, _, i) => Math.max(mx, series.reduce((acc, s) => acc + Math.max(0, (s.values && s.values[i]) || 0), 0)), 10);
    const rawMax = ch.chartType === "stacked_bar" ? stackedMax : Math.max(10, ...allVals, 1);
    let maxV;
    if (rawMax >= 100) {
      const mag = Math.pow(10, Math.floor(Math.log10(rawMax)));
      const norm = rawMax / mag;
      const nice = norm <= 1 ? 1 : norm <= 1.2 ? 1.2 : norm <= 1.6 ? 1.6 : norm <= 2 ? 2 : norm <= 2.5 ? 2.5 : norm <= 4 ? 4 : norm <= 5 ? 5 : norm <= 8 ? 8 : 10;
      maxV = nice * mag;
    } else {
      maxV = Math.ceil(rawMax / 20) * 20;
    }

    if (ch.chartType === "pie" || ch.chartType === "doughnut") {
      const vals = (series[0] && series[0].values) || [1];
      const total = Math.max(1e-6, vals.reduce((a, b) => a + Math.max(0, b), 0));
      let ang = -Math.PI / 2;
      const cx = w / 2, cy = h / 2, r = 58, innerR = ch.chartType === "doughnut" ? 30 : 0;
      const slices = vals.map((v, i) => {
        const frac = Math.max(0, v) / total;
        const next = ang + frac * Math.PI * 2;
        const x1 = cx + r * Math.cos(ang), y1 = cy + r * Math.sin(ang);
        const x2 = cx + r * Math.cos(next), y2 = cy + r * Math.sin(next);
        const large = frac > 0.5 ? 1 : 0;
        let path;
        if (innerR > 0) {
          const ix1 = cx + innerR * Math.cos(next), iy1 = cy + innerR * Math.sin(next);
          const ix2 = cx + innerR * Math.cos(ang), iy2 = cy + innerR * Math.sin(ang);
          path = `M ${x1.toFixed(1)} ${y1.toFixed(1)} A ${r} ${r} 0 ${large} 1 ${x2.toFixed(1)} ${y2.toFixed(1)} L ${ix1.toFixed(1)} ${iy1.toFixed(1)} A ${innerR} ${innerR} 0 ${large} 0 ${ix2.toFixed(1)} ${iy2.toFixed(1)} Z`;
        } else {
          path = `M ${cx} ${cy} L ${x1.toFixed(1)} ${y1.toFixed(1)} A ${r} ${r} 0 ${large} 1 ${x2.toFixed(1)} ${y2.toFixed(1)} Z`;
        }
        ang = next;
        return `<path d="${path}" fill="${pal[i % pal.length]}" stroke="${dark ? "#26292E" : "#fff"}" stroke-width="1.5"><title>${esc(labels[i] || "")}: ${v}</title></path>`;
      }).join("");
      const centerTxt = ch.chartType === "doughnut"
        ? `<text x="${cx}" y="${cy + 4}" text-anchor="middle" font-size="11" font-weight="700" fill="${textCol}">${Math.round(total)}</text>`
        : "";
      return `<svg viewBox="0 0 ${w} ${h}" preserveAspectRatio="xMidYMid meet" role="img" aria-label="${esc(ch.title)}">${slices}${centerTxt}</svg>`;
    }

    if (ch.chartType === "hbar") {
      const n = Math.max(1, labels.length);
      const slotH = ph / n;
      let grid = "";
      for (let t = 0; t <= 4; t++) {
        const val = (maxV * t) / 4;
        const x = padL + 22 + ((pw - 22) * t) / 4;
        grid += `<line x1="${x.toFixed(1)}" y1="${padT}" x2="${x.toFixed(1)}" y2="${h - padB}" stroke="${gridCol}" stroke-width="1"/>`;
        grid += `<text x="${x.toFixed(1)}" y="${h - 7}" text-anchor="middle" font-size="9" fill="${textCol}">${Math.round(val)}</text>`;
      }
      const sc = Math.max(1, series.length);
      const bh = Math.max(3, Math.min(14, (slotH * 0.68) / sc));
      const groupH = bh * sc + (sc - 1) * 2;
      let body = "";
      series.forEach((s, si) => {
        (s.values || []).forEach((v, i) => {
          const y = padT + slotH * i + (slotH - groupH) / 2 + si * (bh + 2);
          const bw = Math.max(2, (Math.max(0, v) / maxV) * (pw - 22));
          body += `<rect x="${padL + 22}" y="${y.toFixed(1)}" width="${bw.toFixed(1)}" height="${bh.toFixed(1)}" rx="2" fill="${s.color || pal[si % pal.length]}"><title>${esc(s.name)} (${esc(labels[i])}): ${v}</title></rect>`;
        });
      });
      const yLabels = labels.map((l, i) => `<text x="${padL + 16}" y="${(padT + slotH * i + slotH / 2 + 3).toFixed(1)}" text-anchor="end" font-size="9" fill="${textCol}">${esc(String(l).slice(0, 10))}</text>`).join("");
      return `<svg viewBox="0 0 ${w} ${h}" preserveAspectRatio="xMidYMid meet" role="img" aria-label="${esc(ch.title)}">${grid}${body}${yLabels}</svg>`;
    }

    let grid = "";
    for (let t = 0; t <= 4; t++) {
      const val = (maxV * t) / 4;
      const y = padT + ph - (ph * t) / 4;
      grid += `<line x1="${padL}" y1="${y.toFixed(1)}" x2="${w - padR}" y2="${y.toFixed(1)}" stroke="${gridCol}" stroke-width="1"/>`;
      grid += `<text x="${padL - 6}" y="${(y + 3).toFixed(1)}" text-anchor="end" font-size="9.5" fill="${textCol}">${Math.round(val)}</text>`;
    }

    let body = "";
    const n = Math.max(1, labels.length);
    const slotW = pw / n;
    const safeCol = (val, fb) => {
      const s = String(val == null ? "" : val).trim();
      const ok = /^(?:#(?:[0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})|rgba?\(\s*\d{1,3}%?\s*,\s*\d{1,3}%?\s*,\s*\d{1,3}%?\s*(?:,\s*(?:0|1|0?\.\d+)\s*)?\)|hsla?\(\s*\d{1,3}(?:deg)?\s*,\s*\d{1,3}%\s*,\s*\d{1,3}%\s*(?:,\s*(?:0|1|0?\.\d+)\s*)?\)|[a-zA-Z]{3,20})$/.test(s);
      return ok ? s : fb;
    };
    if (ch.chartType === "line" || ch.chartType === "area") {
      series.forEach((s, si) => {
        const col = safeCol(s.color, pal[si % pal.length]);
        const coords = (s.values || []).map((v, i) => [
          padL + slotW * i + slotW / 2,
          padT + ph - (Math.max(0, v) / maxV) * ph,
          v,
          i,
        ]);
        const pts = coords.map((p) => `${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(" ");
        if (ch.chartType === "area" && coords.length > 0) {
          const base = padT + ph;
          const areaPts = `${coords[0][0].toFixed(1)},${base} ${pts} ${coords[coords.length - 1][0].toFixed(1)},${base}`;
          body += `<polygon points="${areaPts}" fill="${col}" opacity="0.22"/>`;
        }
        body += `<polyline points="${pts}" fill="none" stroke="${col}" stroke-width="2.2" stroke-linejoin="round"/>`;
        coords.forEach((p) => {
          body += `<circle cx="${p[0].toFixed(1)}" cy="${p[1].toFixed(1)}" r="3.1" fill="${col}"><title>${esc(s.name)} (${esc(labels[p[3]])}): ${p[2]}</title></circle>`;
        });
      });
    } else if (ch.chartType === "scatter") {
      series.forEach((s, si) => {
        const col = safeCol(s.color, pal[si % pal.length]);
        (s.values || []).forEach((v, i) => {
          const x = padL + (n > 1 ? (pw * i) / (n - 1) : pw / 2);
          const y = padT + ph - (Math.max(0, v) / maxV) * ph;
          body += `<circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="4.5" fill="${col}" opacity="0.88"><title>${esc(s.name)} (${esc(labels[i])}): ${v}</title></circle>`;
        });
      });
    } else if (ch.chartType === "stacked_bar") {
      const bw = Math.min(28, slotW * 0.58);
      for (let i = 0; i < n; i++) {
        let acc = 0;
        series.forEach((s, si) => {
          const v = Math.max(0, (s.values && s.values[i]) || 0);
          const bh = (v / maxV) * ph;
          const x = padL + slotW * i + (slotW - bw) / 2;
          const y = padT + ph - ((acc + v) / maxV) * ph;
          acc += v;
          if (bh > 0.5) {
            body += `<rect x="${x.toFixed(1)}" y="${y.toFixed(1)}" width="${bw.toFixed(1)}" height="${bh.toFixed(1)}" fill="${safeCol(s.color, pal[si % pal.length])}"><title>${esc(s.name)} (${esc(labels[i])}): ${v}</title></rect>`;
          }
        });
      }
    } else {
      const sc = Math.max(1, series.length);
      const bw = Math.min(20, (slotW * 0.62) / sc);
      const groupW = bw * sc + (sc - 1) * 3;
      series.forEach((s, si) => {
        (s.values || []).forEach((v, i) => {
          const x = padL + slotW * i + (slotW - groupW) / 2 + si * (bw + 3);
          const bh = Math.max(2, (Math.max(0, v) / maxV) * ph);
          const y = padT + ph - bh;
          body += `<rect x="${x.toFixed(1)}" y="${y.toFixed(1)}" width="${bw.toFixed(1)}" height="${bh.toFixed(1)}" rx="2.5" fill="${safeCol(s.color, pal[si % pal.length])}"><title>${esc(s.name)} (${esc(labels[i])}): ${v}</title></rect>`;
        });
      });
    }

    const xFont = n >= 7 ? 7.6 : 9.5;
    const xSlice = n >= 8 ? 10 : 12;
    const xLabels = labels.map((l, i) => {
      const x = ch.chartType === "scatter"
        ? padL + (n > 1 ? (pw * i) / (n - 1) : pw / 2)
        : padL + slotW * i + slotW / 2;
      const txt = String(l);
      const disp = txt.length > xSlice ? txt.slice(0, xSlice - 1) + "…" : txt;
      return `<text x="${x.toFixed(1)}" y="${h - 7}" text-anchor="middle" font-size="${xFont}" fill="${textCol}">${esc(disp)}</text>`;
    }).join("");

    return `<svg viewBox="0 0 ${w} ${h}" preserveAspectRatio="xMidYMid meet" role="img" aria-label="${esc(ch.title)}">${grid}${body}${xLabels}</svg>`;
  }

  function renderOptionPanel(catIdx, s, t) {
    const st = s.settings;
    const catName = esc(t(`opt_c${catIdx}`));
    const chk = (field, checked, labelKey) =>
      `<label style="display:flex;align-items:center;gap:8px;cursor:pointer"><input type="checkbox" data-opt-field="${field}" ${checked ? "checked" : ""}><span>${esc(t(labelKey))}</span></label>`;

    switch (catIdx) {
      case 0: // General
        return `<div class="opt-card">
          <h3>${esc(t("opt_sec_general"))} <span class="badge-pill green">${catName}</span></h3>
          <div style="display:grid;grid-template-columns:1fr 1fr 110px 130px;gap:12px;align-items:end">
            <div><div style="font-size:11px;color:var(--text-muted);margin-bottom:4px">${esc(t("opt_theme"))}</div>
              <div style="display:flex;gap:4px">
                ${["light", "dark", "system"].map((th) => `<button class="btn-secondary" style="flex:1;${st.theme === th ? "border-color:var(--accent);background:var(--accent-soft);color:var(--accent)" : ""}" data-set-theme="${th}">${esc(t(`opt_theme_${th}`))}</button>`).join("")}
              </div>
            </div>
            <label>${esc(t("opt_default_font"))}<select class="field-input" data-opt-field="defaultFont">${["Inter", "Segoe UI", "Calibri", "Arial", "Consolas"].map((f) => `<option ${st.defaultFont === f ? "selected" : ""}>${f}</option>`).join("")}</select></label>
            <label>${esc(t("opt_font_size"))}<input class="field-input" type="number" min="6" max="72" data-opt-field="defaultFontSize" data-opt-type="num" value="${st.defaultFontSize}"></label>
            <label>${esc(t("opt_sheets_new"))}<input class="field-input" type="number" min="1" max="255" data-opt-field="sheetsInNew" data-opt-type="num" value="${st.sheetsInNew}"></label>
          </div>
          <div style="margin-top:14px;display:flex;flex-direction:column;gap:8px">
            ${chk("showMiniToolbar", st.showMiniToolbar, "opt_show_mini")}
            ${chk("riskBadgeEnabled", st.riskBadgeEnabled, "opt_live_risk")}
          </div>
        </div>`;

      case 1: // Formulas
        return `<div class="opt-card">
          <h3>${esc(t("opt_sec_formulas"))} <span class="badge-pill green">${catName}</span></h3>
          <div style="display:grid;grid-template-columns:1fr 130px 130px 120px;gap:12px">
            <label>${esc(t("opt_calc_mode"))}<select class="field-input" data-opt-field="calcMode">
              <option value="auto" ${st.calcMode === "auto" ? "selected" : ""}>${esc(t("opt_calc_auto"))}</option>
              <option value="autoNoTable" ${st.calcMode === "autoNoTable" ? "selected" : ""}>${esc(t("opt_calc_notable"))}</option>
              <option value="manual" ${st.calcMode === "manual" ? "selected" : ""}>${esc(t("opt_calc_manual"))}</option>
            </select></label>
            <label>${esc(t("opt_max_iter"))}<input class="field-input" type="number" min="1" max="32767" data-opt-field="maxIter" data-opt-type="num" value="${st.maxIter}"></label>
            <label>${esc(t("opt_max_change"))}<input class="field-input" type="number" step="0.0001" data-opt-field="maxChange" data-opt-type="float" value="${st.maxChange}"></label>
            <label>${esc(t("opt_ref_style"))}<select class="field-input" data-opt-field="refStyle">
              <option value="A1" ${st.refStyle === "A1" ? "selected" : ""}>A1</option>
              <option value="R1C1" ${st.refStyle === "R1C1" ? "selected" : ""}>R1C1</option>
            </select></label>
          </div>
          <div style="margin-top:14px;display:flex;justify-content:space-between;align-items:center">
            ${chk("iterative", st.iterative, "opt_iterative")}
            <button class="btn-secondary" data-cmd="formulas.recalc">${esc(t("opt_recalc_now"))}</button>
          </div>
        </div>`;

      case 2: // Data & Import
        return `<div class="opt-card">
          <h3>${esc(t("opt_sec_data"))} <span class="badge-pill green">${catName}</span></h3>
          <div style="display:grid;grid-template-columns:1fr 1fr;gap:12px">
            <label>${esc(t("opt_csv_delim"))}<select class="field-input" data-opt-field="csvDelimiter">
              <option value="," ${st.csvDelimiter === "," ? "selected" : ""}>${esc(t("csv_delim_comma"))}</option>
              <option value=";" ${st.csvDelimiter === ";" ? "selected" : ""}>${esc(t("csv_delim_semicolon"))}</option>
              <option value="\t" ${st.csvDelimiter === "\t" ? "selected" : ""}>${esc(t("csv_delim_tab"))}</option>
            </select></label>
            <label>${esc(t("opt_row_limit"))}<input class="field-input" type="number" min="100" max="1048576" step="1000" data-opt-field="queryRowLimit" data-opt-type="num" value="${st.queryRowLimit}"></label>
          </div>
          <div style="margin-top:14px;display:flex;flex-direction:column;gap:8px">
            ${chk("csvBom", st.csvBom, "opt_csv_bom")}
            ${chk("autoFilterTables", st.autoFilterTables, "opt_autofilter_tbl")}
          </div>
          <div style="margin-top:14px"><button class="btn-secondary" data-cmd="data.import_csv" data-close-bs="1">${esc(t("opt_open_csv"))}</button></div>
        </div>`;

      case 3: // Proofing
        return `<div class="opt-card">
          <h3>${esc(t("opt_sec_proofing"))} <span class="badge-pill green">${catName}</span></h3>
          <div style="display:flex;flex-direction:column;gap:10px">
            ${chk("spellCheck", st.spellCheck, "opt_spell")}
            ${chk("autoCorrect", st.autoCorrect, "opt_autocorrect")}
            ${chk("flagDuplicates", st.flagDuplicates, "opt_flag_dup")}
          </div>
          <div class="finding-row" style="margin-top:14px">
            <span>${esc(t("opt_active_dict"))}</span>
            <b>${esc(s.locale.nativeName)} (${esc(s.locale.code)})</b>
          </div>
        </div>`;

      case 4: // Save & AutoRecover
        return `<div class="opt-card">
          <h3>${esc(t("opt_sec_save"))} <span class="badge-pill green">${catName}</span></h3>
          <div style="display:grid;grid-template-columns:1fr 1fr;gap:12px">
            <label>${esc(t("opt_autosave_int"))}<input class="field-input" type="number" min="10" max="3600" data-opt-field="autosaveInterval" data-opt-type="num" value="${st.autosaveInterval}"></label>
            <label>${esc(t("opt_default_fmt"))}<select class="field-input" data-opt-field="defaultSaveFormat">
              <option value="xlsx" ${st.defaultSaveFormat === "xlsx" ? "selected" : ""}>.xlsx (ECMA-376)</option>
              <option value="cgrid" ${st.defaultSaveFormat === "cgrid" ? "selected" : ""}>.cgrid (Native)</option>
              <option value="csv" ${st.defaultSaveFormat === "csv" ? "selected" : ""}>.csv (UTF-8)</option>
              <option value="tsv" ${st.defaultSaveFormat === "tsv" ? "selected" : ""}>.tsv (Tab)</option>
            </select></label>
          </div>
          <div style="margin-top:14px;display:flex;flex-direction:column;gap:8px">
            ${chk("autosave", st.autosave, "opt_autosave")}
            ${chk("backupOnSave", st.backupOnSave, "opt_backup_save")}
          </div>
        </div>`;

      case 5: // Language
        return `<div class="opt-card">
          <h3>${esc(t("opt_sec_lang"))} <span style="color:var(--accent);font-size:11.5px">${esc(t("opt_active_loc"))}: ${esc(s.locale.nativeName)}</span></h3>
          <div class="locale-grid">
            ${s.locales.map((l) => `<button class="locale-tile ${s.locale.code === l.code ? "active" : ""}" data-set-lang="${l.code}"><span>${esc(l.nativeName)}</span><span style="font-size:10px;opacity:0.75">${esc(l.code)}${l.direction === "rtl" ? " RTL" : ""}</span></button>`).join("")}
          </div>
          <div style="display:grid;grid-template-columns:repeat(4,1fr);gap:8px;margin-top:14px">
            <div class="summary-kpi"><div class="lbl">${esc(t("opt_sep_decimal"))}</div><div class="val" style="font-family:var(--font-mono)">${esc(s.locale.decimalSep)}</div></div>
            <div class="summary-kpi"><div class="lbl">${esc(t("opt_sep_thousands"))}</div><div class="val" style="font-family:var(--font-mono)">"${esc(s.locale.thousandsSep)}"</div></div>
            <div class="summary-kpi"><div class="lbl">${esc(t("opt_sep_arg"))}</div><div class="val" style="font-family:var(--font-mono)">${esc(s.locale.argSep)}</div></div>
            <div class="summary-kpi"><div class="lbl">${esc(t("opt_sep_dir"))}</div><div class="val">${esc(s.locale.direction.toUpperCase())}</div></div>
          </div>
        </div>`;

      case 6: // Accessibility
        return `<div class="opt-card">
          <h3>${esc(t("opt_sec_a11y"))} <span class="badge-pill green">${catName}</span></h3>
          <div style="display:flex;flex-direction:column;gap:10px">
            ${chk("a11yHints", st.a11yHints, "opt_a11y_hints")}
            ${chk("highContrast", st.highContrast, "opt_high_contrast")}
            ${chk("reducedMotion", st.reducedMotion, "opt_reduced_motion")}
            ${chk("ariaAnnouncements", st.ariaAnnouncements, "opt_aria_ann")}
          </div>
        </div>`;

      case 7: // Advanced
        return `<div class="opt-card">
          <h3>${esc(t("opt_sec_adv"))} <span class="badge-pill green">${catName}</span></h3>
          <div style="display:grid;grid-template-columns:1fr 1fr;gap:10px">
            ${chk("precisionAsDisplayed", st.precisionAsDisplayed, "opt_prec_disp")}
            ${chk("showFormulaBar", st.showFormulaBar, "opt_show_fb")}
            ${chk("showGridlines", st.showGridlines, "opt_show_grid")}
            ${chk("showHeadings", st.showHeadings, "opt_show_head")}
            ${chk("showRuler", st.showRuler, "opt_show_ruler")}
            ${chk("showFormulas", st.showFormulas, "opt_show_formulas")}
          </div>
          <label style="display:block;margin-top:14px;max-width:200px">${esc(t("opt_default_zoom"))}<input class="field-input" type="number" min="50" max="200" step="10" data-opt-field="zoom" data-opt-type="num" value="${s.zoom}"></label>
        </div>`;

      case 8: { // Customize Ribbon
        const tabs = [
          ["Insert", "tab_insert"], ["Draw", "tab_draw"], ["Page Layout", "tab_page_layout"],
          ["Formulas", "tab_formulas"], ["Data", "tab_data"], ["Review", "tab_review"],
          ["View", "tab_view"], ["Automate", "tab_automate"], ["Help", "tab_help"],
        ];
        const hidden = new Set(st.hiddenRibbonTabs || []);
        return `<div class="opt-card">
          <h3>${esc(t("opt_sec_ribbon"))} <span class="badge-pill green">${catName}</span></h3>
          <div style="font-size:11.5px;color:var(--text-muted);margin-bottom:12px">${esc(t("opt_ribbon_note"))}</div>
          <div style="display:grid;grid-template-columns:repeat(3,1fr);gap:10px">
            ${tabs.map(([id, lk]) => `<label style="display:flex;align-items:center;gap:8px;cursor:pointer"><input type="checkbox" data-opt-ribbon="${id}" ${hidden.has(id) ? "" : "checked"}><span>${esc(t(lk))}</span></label>`).join("")}
          </div>
        </div>`;
      }

      case 9: { // Quick Access Toolbar
        const items = [
          ["autosave", "autosave"], ["save", "save_tip"], ["undo", "undo_tip"],
          ["redo", "redo_tip"], ["search", "cmd_search"], ["theme", "toggle_theme"],
        ];
        const hidden = new Set(st.hiddenQatItems || []);
        return `<div class="opt-card">
          <h3>${esc(t("opt_sec_qat"))} <span class="badge-pill green">${catName}</span></h3>
          <div style="font-size:11.5px;color:var(--text-muted);margin-bottom:12px">${esc(t("opt_qat_note"))}</div>
          <div style="display:grid;grid-template-columns:repeat(2,1fr);gap:10px">
            ${items.map(([id, lk]) => `<label style="display:flex;align-items:center;gap:8px;cursor:pointer"><input type="checkbox" data-opt-qat="${id}" ${hidden.has(id) ? "" : "checked"}><span>${esc(t(lk).replace(/\n/g, " "))}</span></label>`).join("")}
          </div>
        </div>`;
      }

      case 10: // Add-ins
        return `<div class="opt-card">
          <h3>${esc(t("opt_sec_addins"))} <span class="badge-pill green">${catName}</span></h3>
          <div style="display:flex;flex-direction:column;gap:12px">
            ${chk("allowPlugins", st.allowPlugins, "opt_allow_plugins")}
            <div class="finding-row"><span>${esc(t("opt_builtin_fns"))}</span><b>${s.fnCount}</b></div>
            <div class="finding-row"><span>${esc(t("opt_sandbox_status"))}</span><span class="badge-pill green">${esc(t("opt_sandbox_active"))}</span></div>
          </div>
        </div>`;

      case 11: // Trust Center
      default:
        return `<div class="opt-card">
          <h3>${esc(t("opt_sec_trust"))} <span class="badge-pill green">${catName}</span></h3>
          <div style="display:flex;flex-direction:column;gap:10px">
            ${chk("protectedView", st.protectedView, "opt_protected_view")}
            ${chk("allowVba", st.allowVba, "opt_allow_vba")}
            ${chk("allowUdf", st.allowUdf, "opt_allow_udf")}
            <div class="finding-row" style="margin-top:8px"><span>${esc(t("opt_net_blocked"))}</span><span class="badge-pill amber">OFFLINE</span></div>
          </div>
        </div>`;
    }
  }

  function renderBackstage(state) {
    const s = state.snap;
    const t = makeT(s);
    const page = state.backstagePage || "home";
    const railItems = [
      ["home", "home", t("bs_home")],
      ["info", "info", t("bs_info")],
      ["new", "filePlus", t("bs_new")],
      ["open", "folderOpen", t("bs_open")],
      ["sep"],
      ["saveas", "save", t("bs_saveas")],
      ["export", "download", t("bs_export")],
      ["print", "print", t("bs_print")],
    ];
    const rail = railItems.map((it) => {
      if (it[0] === "sep") return `<div class="bs-sep"></div>`;
      return `<button class="bs-nav ${page === it[0] ? "active" : ""}" data-bs-page="${it[0]}">${ic(it[1])}<span>${esc(it[2])}</span></button>`;
    }).join("");

    let body = "";
    if (page === "home" || page === "new") {
      const q = (state.recentQuery || "").trim().toLowerCase();
      const tab = state.recentTab || "recent";
      const files = (s.recentFiles || []).filter((f) => tab !== "pinned" || f.pinned);
      let visibleCount = 0;
      const fileRows = files.map((f) => {
        const hay = `${f.name} ${f.folder}`.toLowerCase();
        const match = !q || hay.includes(q);
        if (match) visibleCount += 1;
        return `
            <div class="recent-row" data-recent-row data-recent-text="${esc(hay)}" style="${match ? "" : "display:none"}">
              <span class="ext-badge ${f.ext === "xlsx" ? "blue" : f.ext === "csv" ? "gray" : ""}">.${esc(f.ext)}</span>
              <button style="text-align:left;font-weight:600" data-open-recent="${esc(f.path)}">${esc(f.name)}</button>
              <span style="color:var(--text-muted)">${esc(f.folder)}</span>
              <span style="color:var(--text-muted)">${esc(f.modified)}</span>
              <button class="qat-btn" title="${esc(t("bs_pin_tip"))}" data-pin-path="${esc(f.path)}" style="color:${f.pinned ? "var(--accent)" : "var(--text-muted)"}">${ic("pin")}</button>
            </div>`;
      }).join("");
      body = `
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:14px">
          <div><h1 class="bs-h1">${esc(page === "new" ? t("bs_new_wb") : t("bs_home"))}</h1><div class="bs-sub">${esc(t("bs_home_sub"))}</div></div>
          <input class="field-input" id="bs-search" style="width:260px" placeholder="${esc(t("bs_search_wb"))}" value="${esc(state.recentQuery || "")}">
        </div>
        <div style="font-weight:700;font-size:12.5px;margin-bottom:10px">${esc(t("bs_templates"))}</div>
        <div class="tpl-grid">
          <button class="tpl-card" data-cmd="file.new_blank" data-close-bs="1"><div class="tpl-preview">${renderMiniGridPreview("blank")}</div><div style="font-weight:700">${esc(t("tpl_blank_t"))}</div><div style="font-size:11px;color:var(--text-muted)">${esc(t("tpl_blank_s"))}</div></button>
          <button class="tpl-card" data-cmd="file.new_budget" data-close-bs="1"><div class="tpl-preview">${renderMiniGridPreview("budget")}</div><div style="font-weight:700">${esc(t("tpl_budget_t"))}</div><div style="font-size:11px;color:var(--text-muted)">${esc(t("tpl_budget_s"))}</div></button>
          <button class="tpl-card" data-cmd="file.new_tracker" data-close-bs="1"><div class="tpl-preview">${renderMiniGridPreview("tracker")}</div><div style="font-weight:700">${esc(t("tpl_tracker_t"))}</div><div style="font-size:11px;color:var(--text-muted)">${esc(t("tpl_tracker_s"))}</div></button>
          <button class="tpl-card" data-cmd="file.new_schedule" data-close-bs="1"><div class="tpl-preview">${renderMiniGridPreview("schedule")}</div><div style="font-weight:700">${esc(t("tpl_schedule_t"))}</div><div style="font-size:11px;color:var(--text-muted)">${esc(t("tpl_schedule_s"))}</div></button>
        </div>
        <div class="modal-tabs">
          <button class="modal-tab ${tab === "recent" ? "active" : ""}" data-recent-tab="recent">${esc(t("bs_recent"))} (${s.recentFiles.length})</button>
          <button class="modal-tab ${tab === "pinned" ? "active" : ""}" data-recent-tab="pinned">${esc(t("bs_pinned"))} (${s.recentFiles.filter((f) => f.pinned).length})</button>
        </div>
        <div id="bs-recent-list">
          <div class="recent-row" style="font-weight:600;color:var(--text-muted);font-size:11px"><span>${esc(t("bs_col_type"))}</span><span>${esc(t("bs_col_name"))}</span><span>${esc(t("bs_col_loc"))}</span><span>${esc(t("bs_col_mod"))}</span><span>${esc(t("bs_col_pin"))}</span></div>
          ${fileRows}
          <div data-recent-empty style="padding:18px;color:var(--text-muted);${visibleCount ? "display:none" : ""}">${esc(t("bs_no_match"))}</div>
        </div>`;
    } else if (page === "info") {
      const totalCells = s.sheets.reduce((a, b) => a + b.cellCount, 0);
      const totalFormulas = s.sheets.reduce((a, b) => a + b.formulaCount, 0);
      const totalErrs = s.sheets.reduce((a, b) => a + b.errorCount, 0);
      body = `
        <h1 class="bs-h1">${esc(t("bs_info_title"))}</h1><div class="bs-sub">${esc(s.fileName)} · ${esc(s.filePath || t("bs_unsaved"))}</div>
        <div class="tpl-grid">
          <div class="opt-card"><div style="color:var(--text-muted);font-size:11px">${esc(t("bs_sheets"))}</div><div style="font-size:24px;font-weight:700">${s.sheets.length}</div></div>
          <div class="opt-card"><div style="color:var(--text-muted);font-size:11px">${esc(t("bs_pop_cells"))}</div><div style="font-size:24px;font-weight:700">${totalCells}</div></div>
          <div class="opt-card"><div style="color:var(--text-muted);font-size:11px">${esc(t("bs_formulas"))}</div><div style="font-size:24px;font-weight:700">${totalFormulas}</div></div>
          <div class="opt-card"><div style="color:var(--text-muted);font-size:11px">${esc(t("bs_risk_score"))}</div><div style="font-size:24px;font-weight:700;color:${s.riskCount ? "var(--amber)" : "var(--accent)"}">${s.riskScore} (${esc(s.riskLabel)})</div></div>
        </div>
        <div class="opt-card"><h3>${esc(t("bs_sheets_break"))} <span>${esc(t("bs_formula_errs", { n: totalErrs }))}</span></h3>
          ${s.sheets.map((sh) => `<div class="finding-row"><b>${esc(sh.name)}</b><span>${esc(t("bs_cells_meta", { c: sh.cellCount, f: sh.formulaCount, e: sh.errorCount }))}</span></div>`).join("")}
        </div>
        <div style="display:flex;gap:8px">
          <button class="btn-primary" data-cmd="review.risk_audit" data-open-xray="1">${esc(t("bs_run_risk"))}</button>
          <button class="btn-secondary" data-cmd="file.save">${esc(t("bs_save_wb"))}</button>
        </div>`;
    } else if (page === "open") {
      body = `
        <h1 class="bs-h1">${esc(t("bs_open_title"))}</h1><div class="bs-sub">${esc(t("bs_open_sub"))}</div>
        <div class="opt-card" style="display:flex;align-items:center;justify-content:space-between">
          <div><div style="font-weight:700">${esc(t("bs_browse_local"))}</div><div style="color:var(--text-muted);font-size:11.5px">${esc(t("bs_browse_sub"))}</div></div>
          <button class="btn-primary" data-cmd="file.open" data-close-bs="1">${esc(t("bs_browse_btn"))}</button>
        </div>`;
    } else if (page === "saveas" || page === "export") {
      body = `
        <h1 class="bs-h1">${esc(page === "export" ? t("bs_export") : t("bs_saveas"))}</h1><div class="bs-sub">${esc(t("bs_export_sub"))}</div>
        <div class="tpl-grid">
          <button class="tpl-card" data-cmd="file.export_xlsx"><div style="font-size:20px;font-weight:700;color:var(--blue)">.xlsx</div><div style="font-weight:700;margin-top:6px">${esc(t("exp_xlsx_t"))}</div><div style="font-size:11px;color:var(--text-muted)">${esc(t("exp_xlsx_s"))}</div></button>
          <button class="tpl-card" data-cmd="file.export_cgrid"><div style="font-size:20px;font-weight:700;color:var(--accent)">.cgrid</div><div style="font-weight:700;margin-top:6px">${esc(t("exp_cgrid_t"))}</div><div style="font-size:11px;color:var(--text-muted)">${esc(t("exp_cgrid_s"))}</div></button>
          <button class="tpl-card" data-cmd="file.export_csv"><div style="font-size:20px;font-weight:700;color:var(--amber)">.csv</div><div style="font-weight:700;margin-top:6px">${esc(t("exp_csv_t"))}</div><div style="font-size:11px;color:var(--text-muted)">${esc(t("exp_csv_s"))}</div></button>
          <button class="tpl-card" data-cmd="file.export_tsv"><div style="font-size:20px;font-weight:700;color:var(--purple)">.tsv</div><div style="font-weight:700;margin-top:6px">${esc(t("exp_tsv_t"))}</div><div style="font-size:11px;color:var(--text-muted)">${esc(t("exp_tsv_s"))}</div></button>
        </div>`;
    } else if (page === "print") {
      body = `
        <h1 class="bs-h1">${esc(t("bs_print_title"))}</h1><div class="bs-sub">${esc(t("bs_print_sub"))}</div>
        <div class="opt-card">
          <div style="display:grid;grid-template-columns:1fr 1fr;gap:12px">
            <label>${esc(t("pr_orient"))}<select class="field-input" id="pr-orient"><option value="portrait" ${s.settings.pageOrientation === "portrait" ? "selected" : ""}>${esc(t("portrait"))}</option><option value="landscape" ${s.settings.pageOrientation === "landscape" ? "selected" : ""}>${esc(t("landscape"))}</option></select></label>
            <label>${esc(t("pr_size"))}<select class="field-input" id="pr-size"><option value="A4" ${s.settings.pageSize === "A4" ? "selected" : ""}>A4</option><option value="Letter" ${s.settings.pageSize === "Letter" ? "selected" : ""}>Letter</option><option value="Legal" ${s.settings.pageSize === "Legal" ? "selected" : ""}>Legal</option></select></label>
            <label>${esc(t("pr_margins"))}<select class="field-input" id="pr-margins"><option value="normal" ${s.settings.pageMargins === "normal" ? "selected" : ""}>${esc(t("margin_normal"))}</option><option value="narrow" ${s.settings.pageMargins === "narrow" ? "selected" : ""}>${esc(t("margin_narrow"))}</option><option value="wide" ${s.settings.pageMargins === "wide" ? "selected" : ""}>${esc(t("margin_wide"))}</option></select></label>
            <label>${esc(t("pr_scale"))}<input class="field-input" type="number" id="pr-scale" min="25" max="200" value="${s.settings.pageScale}"></label>
            <label>${esc(t("pr_header"))}<input class="field-input" id="pr-header" value="${esc(s.settings.headerText)}"></label>
            <label>${esc(t("pr_footer"))}<input class="field-input" id="pr-footer" value="${esc(s.settings.footerText)}"></label>
          </div>
          <div style="margin-top:14px;display:flex;gap:8px"><button class="btn-primary" id="btn-apply-print">${esc(t("pr_apply"))}</button></div>
        </div>`;
    } else if (page === "options") {
      const activeCat = state.optionsCat || 0;
      const cats = Array.from({ length: 12 }, (_, i) => t(`opt_c${i}`));
      body = `
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:14px">
          <div><h1 class="bs-h1">${esc(t("opt_title"))}</h1><div class="bs-sub">${esc(t("opt_sub"))}</div></div>
        </div>
        <div class="opt-wrap">
          <div class="opt-cats">${cats.map((c, i) => `<button class="opt-cat ${activeCat === i ? "active" : ""}" data-opt-cat="${i}">${esc(c)}</button>`).join("")}</div>
          <div>
            ${renderOptionPanel(activeCat, s, t)}
            <div style="display:flex;justify-content:space-between;align-items:center;margin-top:8px">
              <button class="btn-secondary" data-cmd="settings.reset">${esc(t("opt_reset"))}</button>
              <div style="display:flex;gap:8px">
                <button class="btn-secondary" data-close-bs="1">${esc(t("opt_cancel"))}</button>
                <button class="btn-primary" id="btn-save-options">${esc(t("opt_ok"))}</button>
              </div>
            </div>
          </div>
        </div>`;
    }

    return `<div class="backstage">
      <aside class="bs-rail">
        <div class="bs-brand"><button class="bs-back" data-close-bs="1" title="${esc(t("bs_back_tip"))}">${ic("chevL")}</button><span style="font-weight:700;font-size:14px">ClearGrid</span></div>
        ${rail}
        <div class="bs-foot">
          <div class="bs-sep"></div>
          <button class="bs-nav ${page === "options" ? "active" : ""}" data-bs-page="options">${ic("settings")}<span>${esc(t("bs_options"))}</span></button>
          <div style="font-size:10px;opacity:0.75;padding:4px 12px">${esc(t("bs_formats_line"))}<br>${esc("ClearGrid Studio v" + (s.version || "0.4.1-alpha"))}</div>
        </div>
      </aside>
      <main class="bs-main">${body}</main>
    </div>`;
  }

  function renderPivotPane(state) {
    const pv = state.snap.pivot;
    if (!pv.open) return "";
    const t = makeT(state.snap);
    const aggLabel = (a) => t("pv_agg_" + ({ avg: "average" }[a] || a));
    return `<aside class="side-pane">
      <div class="side-pane-head"><span>${esc(t("pv_title"))}</span><button class="qat-btn" data-cmd="data.pivot_toggle">${ic("x")}</button></div>
      <div class="side-pane-body">
        <div style="font-size:11px;color:var(--text-muted)">${esc(t("pv_source"))} <b>${esc(pv.sourceSheet)}!${esc(pv.sourceRange)}</b></div>
        <div style="display:flex;flex-direction:column;gap:2px">
          ${pv.fields.map((f) => {
            const isRow = pv.rowField === f;
            const isVal = pv.valueFields.includes(f);
            return `<label class="field-check"><input type="checkbox" ${isRow || isVal ? "checked" : ""} data-pv-toggle="${esc(f)}"><span>${esc(f)}</span></label>`;
          }).join("")}
        </div>
        <div><div style="font-size:10px;font-weight:700;color:var(--text-muted);margin-bottom:4px">${esc(t("pv_rows"))}</div>
          <div class="well-box"><select class="rib-select" id="pv-row-field" style="width:100%">${pv.fields.map((f) => `<option ${pv.rowField === f ? "selected" : ""}>${esc(f)}</option>`).join("")}</select></div>
        </div>
        <div><div style="font-size:10px;font-weight:700;color:var(--text-muted);margin-bottom:4px">${esc(t("pv_values", { n: pv.valueFields.length }))}</div>
          <div class="well-box">${pv.valueFields.map((v) => `<div class="well-pill blue"><span>${esc(aggLabel(pv.aggregation))} ${esc(v)}</span><button data-pv-remove="${esc(v)}">×</button></div>`).join("") || `<span style="font-size:11px;color:var(--text-muted)">${esc(t("pv_pick_num"))}</span>`}</div>
        </div>
        <label style="font-size:11px;display:flex;justify-content:space-between;align-items:center">${esc(t("pv_agg"))}
          <select class="rib-select" id="pv-agg">${["sum", "average", "count", "min", "max"].map((a) => `<option value="${a}" ${pv.aggregation === a ? "selected" : ""}>${esc(aggLabel(a))}</option>`).join("")}</select>
        </label>
        <div class="live-summary-grid">
          <div class="summary-kpi"><div class="lbl">${esc(t("pv_total"))}</div><div class="val">$${pv.totalPrimary.toFixed(2)}</div></div>
          <div class="summary-kpi"><div class="lbl">${esc(t("pv_attain"))}</div><div class="val" style="color:var(--accent)">${pv.attainmentPct != null ? pv.attainmentPct.toFixed(1) + "%" : "—"}</div></div>
        </div>
        <button class="btn-primary" id="btn-rebuild-pivot" style="width:100%">${esc(t("pv_rebuild"))}</button>
      </div>
    </aside>`;
  }

  function renderBottomDrawer(state) {
    const t = makeT(state.snap);
    if (state.drawer === "pr") {
      const br = state.snap.prBranch;
      if (!br) return "";
      return `<section class="bottom-drawer">
        <div class="drawer-head">
          <div class="drawer-head-left">${ic("prDiff")}<span>${esc(t("pr_title"))}</span>
            <span class="badge-pill blue">${esc(br.title)}</span>
            <span class="badge-pill green">${esc(t("pr_pending", { n: br.total }))}</span>
            <span class="badge-pill amber">${esc(t("pr_conflicts", { n: br.conflicts }))}</span>
          </div>
          <div style="display:flex;gap:6px;align-items:center">
            <button class="btn-danger-outline" data-cmd="review.pr_reject_all">${esc(t("pr_reject_all"))}</button>
            <button class="btn-accent-sm" data-cmd="review.pr_accept_all">${esc(t("pr_accept_all", { n: br.total }))}</button>
            <button class="qat-btn" data-close-drawer="1">${ic("x")}</button>
          </div>
        </div>
        <div class="drawer-body">
          <table class="diff-table">
            <thead><tr><th>${esc(t("pr_c_cell"))}</th><th>${esc(t("pr_c_seg"))}</th><th>${esc(t("pr_c_prev"))}</th><th>${esc(t("pr_c_prop"))}</th><th>${esc(t("pr_c_stat"))}</th><th>${esc(t("pr_c_dec"))}</th></tr></thead>
            <tbody>
              ${br.diffs.map((d) => `<tr>
                <td><b>${esc(d.sheet)}!${esc(d.addr)}</b></td>
                <td>${esc(d.segment)}</td>
                <td class="diff-old">${esc(d.before)}</td>
                <td class="diff-new">${esc(d.after)}</td>
                <td><span class="badge-pill ${d.status.includes("Conflict") ? "amber" : d.status.includes("Clean") ? "green" : "blue"}">${esc(d.status)}</span></td>
                <td>${d.accepted === true ? `<span class="badge-pill green">${esc(t("pr_accepted"))}</span>` : d.accepted === false ? `<span class="badge-pill red">${esc(t("pr_rejected"))}</span>` :
                  `<button class="btn-accent-sm" style="height:21px;padding:0 8px" data-pr-accept="${esc(d.sheet)}|${esc(d.addr)}">${esc(t("pr_accept"))}</button>
                   <button class="btn-danger-outline" style="height:21px;padding:0 8px" data-pr-reject="${esc(d.sheet)}|${esc(d.addr)}">${esc(t("pr_reject"))}</button>`}</td>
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
          <div class="drawer-head-left">${ic("xray")}<span>${esc(t("xr_title"))}</span>
            <span class="badge-pill blue">${esc(t("xr_target"))} ${esc(x.target)}</span>
            <span class="badge-pill ${x.findings.length ? "amber" : "green"}">${esc(t("bs_risk_score"))}: ${x.riskScore} (${esc(x.riskLabel)})</span>
          </div>
          <div style="display:flex;gap:6px;align-items:center">
            <button class="btn-secondary" style="height:24px" data-xray-tab="trace">${esc(t("xr_trace"))}</button>
            <button class="btn-secondary" style="height:24px" data-xray-tab="heatmap">${esc(t("xr_heatmap", { n: x.heatmap.length }))}</button>
            <button class="btn-accent-sm" data-refresh-xray="1">${esc(t("xr_rerun"))}</button>
            <button class="qat-btn" data-close-drawer="1">${ic("x")}</button>
          </div>
        </div>
        <div class="drawer-body">
          ${state.xrayTab === "heatmap" ? `
            <table class="diff-table">
              <thead><tr><th>${esc(t("xr_cell"))}</th><th>${esc(t("xr_formula"))}</th><th>${esc(t("xr_time"))}</th><th>${esc(t("xr_deps"))}</th><th>${esc(t("xr_flag"))}</th></tr></thead>
              <tbody>${x.heatmap.map((h) => `<tr><td><button style="font-weight:700;color:var(--accent)" data-jump-cell="${esc(state.snap.activeSheet)}!${esc(h.addr)}">${esc(h.addr)}</button></td><td style="font-family:var(--font-mono)">${esc(h.formula)}</td><td>${h.evalUs} µs</td><td>${h.dependents}</td><td>${h.volatile ? `<span class="badge-pill amber">${esc(t("xr_volatile"))}</span>` : `<span class="badge-pill green">${esc(t("xr_stable"))}</span>`}</td></tr>`).join("")}</tbody>
            </table>
          ` : `
          <div class="xray-grid">
            <div>
              <div style="font-weight:700;margin-bottom:6px;display:flex;justify-content:space-between"><span>${esc(t("xr_steps_title"))}</span><span style="color:var(--accent)">${esc(t("xr_result"))} ${esc(x.result)} · ${x.evalMs.toFixed(2)} ms</span></div>
              ${x.steps.map((st, i) => `<div class="xray-step ${st.isError ? "err" : i === x.steps.length - 1 ? "final" : ""}">
                <div style="display:flex;gap:8px;align-items:center"><span class="xray-idx">${st.index}</span><div><b>${esc(st.label)}</b><div style="font-size:10.5px;color:var(--text-muted)">${esc(st.detail)}</div></div></div>
                <b style="font-family:var(--font-mono)">${esc(st.result)}</b>
              </div>`).join("")}
              <div style="font-size:11px;color:var(--text-muted);display:flex;justify-content:space-between"><span>${esc(t("xr_deps_lbl"))} ${esc(x.dependents.join(", ") || t("xr_none"))}</span><span style="color:var(--accent)">${esc(t("xr_circ"))} ${esc(x.circularOk ? t("xr_passed") : t("xr_flagged"))}</span></div>
            </div>
            <div>
              <div style="font-weight:700;margin-bottom:6px;display:flex;justify-content:space-between"><span>${esc(t("xr_risk_title"))}</span><span style="color:var(--text-muted)">${esc(t("xr_findings", { n: x.findings.length }))}</span></div>
              ${x.findings.map((f) => `<div class="finding-row">
                <div style="display:flex;gap:7px;align-items:center"><span class="badge-pill ${f.severity === "HIGH" ? "red" : f.severity === "MED" ? "amber" : "blue"}">${esc(f.severity)}</span><span>${esc(f.message)} (<b>${esc(f.sheet)}!${esc(f.cell)}</b>)</span></div>
                <button style="color:var(--blue);font-weight:600" data-jump-cell="${esc(f.sheet)}!${esc(f.cell)}">${esc(t("xr_jump"))}</button>
              </div>`).join("") || `<div style="color:var(--accent);font-weight:600">${esc(t("xr_no_findings"))}</div>`}
            </div>
          </div>`}
        </div>
      </section>`;
    }
    if (state.drawer === "sql") {
      const saved = state.snap.sqlQueries || [];
      const d = state.sqlDraft || { name: "", targetSheet: "SQL", query: "" };
      return `<section class="bottom-drawer">
        <div class="drawer-head">
          <div class="drawer-head-left">${ic("table")}<span>${esc(t("sql_title"))}</span>
            <span class="badge-pill blue">${saved.length}</span>
          </div>
          <div style="display:flex;gap:6px;align-items:center">
            <button class="btn-secondary" style="height:24px" id="btn-sql-save">${esc(t("sql_save"))}</button>
            <button class="btn-danger-outline" style="height:24px" id="btn-sql-delete">${esc(t("sql_delete"))}</button>
            <button class="btn-accent-sm" id="btn-sql-run">${esc(t("sql_run"))}</button>
            <button class="qat-btn" data-close-drawer="1">${ic("x")}</button>
          </div>
        </div>
        <div class="drawer-body" style="display:flex;flex-direction:column;gap:6px">
          <div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap">
            <input class="field-input" id="sql-name" style="width:180px;height:26px" placeholder="${esc(t("sql_name_ph"))}" value="${esc(d.name)}">
            <input class="field-input" id="sql-target" style="width:140px;height:26px" placeholder="${esc(t("sql_target_ph"))}" value="${esc(d.targetSheet)}">
            ${saved.length ? `<span style="font-size:11px;color:var(--text-muted)">${esc(t("sql_saved_lbl"))}:</span>${saved.map((q) => `<button class="badge-pill ${d.name === q.name ? "green" : "blue"}" data-sql-load="${esc(q.name)}">${esc(q.name)}</button>`).join("")}` : ""}
          </div>
          <textarea class="field-input" id="sql-query" rows="3" style="width:100%;font-family:var(--font-mono);resize:vertical;padding:6px 8px" spellcheck="false">${esc(d.query)}</textarea>
        </div>
      </section>`;
    }
    return "";
  }

  return { esc, ic, brText, renderMiniGridPreview, renderChartSvg, renderBackstage, renderPivotPane, renderBottomDrawer };
})();
