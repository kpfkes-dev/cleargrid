// ClearGrid Studio — Event wiring for tabs, ribbon, backstage, drawers, popovers, and dialogs
import { state, invoke, ui, t, showToast, closePopups, esc } from "./state.js";
import { optimisticActive, runCmd, openXray, loadFunctions } from "./bridge.js";
import { bindFilterEvents } from "./autofilter.js";
import { openFormatCellsModal, bindFormatCellsEvents } from "./format_cells.js";
import { findDvRule, resolveDvItems, bindDataValidationEvents } from "./data_validation.js";
import { updateFnModalLive } from "./modals.js";

const render = () => ui.render();

// In-app replacement for window.prompt (unavailable in WebView2).
export function openInputModal(opts) {
  state.inputPrompt = {
    kind: opts.kind,
    title: opts.title || "",
    label: opts.label || opts.title || "",
    value: opts.value == null ? "" : String(opts.value),
    sheet: opts.sheet,
    row: opts.row,
    col: opts.col,
  };
  state.modal = "input";
  render();
}

export function bindMenusAndDialogs(q) {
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
      openInputModal({ kind: "row_height", title: t("ctx_row_height"), label: t("row_height_prompt"), value: cur, row });
    };
  });
  document.querySelectorAll("[data-ctx-col-width]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const col = Number(el.dataset.ctxColWidth);
      const cur = (state.snap.colWidths && state.snap.colWidths[col]) || 92;
      state.ctxMenu = null;
      openInputModal({ kind: "col_width", title: t("ctx_col_width"), label: t("col_width_prompt"), value: cur, col });
    };
  });

  // Unsaved changes confirmation modal (File -> New / Open)
  if (state.modal === "unsaved_confirm") {
    const discardBtn = q("btn-unsaved-discard");
    if (discardBtn) discardBtn.onclick = async (e) => {
      e.stopPropagation();
      const pending = state.unsavedConfirm;
      state.unsavedConfirm = null;
      state.modal = null;
      if (pending) {
        await runCmd(pending.cmd, Object.assign({}, pending.payload, { force: true }));
      } else {
        render();
      }
    };
    const saveBtn = q("btn-unsaved-save");
    if (saveBtn) saveBtn.onclick = async (e) => {
      e.stopPropagation();
      const pending = state.unsavedConfirm;
      state.unsavedConfirm = null;
      state.modal = null;
      const saveRes = await runCmd("file.save", {});
      if (pending && saveRes && saveRes.ok && state.snap && !state.snap.dirty) {
        await runCmd(pending.cmd, Object.assign({}, pending.payload, { force: true }));
      } else {
        render();
      }
    };
  }
  // Generic input modal (sheet rename, row height, column width)
  if (state.modal === "input") {
    const inp = q("input-modal-inp");
    const submit = () => {
      const p = state.inputPrompt;
      if (!p) { state.modal = null; render(); return; }
      const raw = inp ? inp.value : p.value;
      state.modal = null;
      state.inputPrompt = null;
      if (p.kind === "sheet_rename") {
        const nextName = String(raw == null ? "" : raw).trim();
        if (nextName && nextName !== p.sheet) runCmd("sheet.rename", { oldName: p.sheet, newName: nextName });
        else render();
      } else if (p.kind === "row_height") {
        const h = Number(raw);
        if (Number.isFinite(h) && h > 0) runCmd("home.set_row_height", { row: p.row, height: Math.round(h) });
        else render();
      } else if (p.kind === "col_width") {
        const w = Number(raw);
        if (Number.isFinite(w) && w > 0) runCmd("home.set_col_width", { col: p.col, width: Math.round(w) });
        else render();
      } else {
        render();
      }
    };
    const okBtn = q("btn-input-modal-ok");
    if (okBtn) okBtn.onclick = (e) => { e.stopPropagation(); submit(); };
    if (inp) {
      inp.onkeydown = (e) => {
        if (e.key === "Enter") { e.preventDefault(); e.stopPropagation(); submit(); }
        else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); state.modal = null; state.inputPrompt = null; render(); }
      };
      inp.focus();
      inp.select();
    }
  }
  document.querySelectorAll("[data-xray-tab]").forEach((el) => el.onclick = () => { state.xrayTab = el.dataset.xrayTab; render(); });
  document.querySelectorAll("[data-refresh-xray]").forEach((el) => el.onclick = () => openXray(state.xrayTab));
  document.querySelectorAll("[data-open-sql]").forEach((el) => el.onclick = () => {
    state.drawer = state.drawer === "sql" ? null : "sql";
    if (state.drawer === "sql" && !state.sqlDraft.query && state.snap.sqlQueries && state.snap.sqlQueries.length) {
      const first = state.snap.sqlQueries[0];
      state.sqlDraft = { name: first.name, targetSheet: first.targetSheet, query: first.query };
    }
    render();
  });
  if (q("sql-name")) q("sql-name").oninput = (e) => { state.sqlDraft.name = e.target.value; };
  if (q("sql-target")) q("sql-target").oninput = (e) => { state.sqlDraft.targetSheet = e.target.value; };
  if (q("sql-query")) q("sql-query").oninput = (e) => { state.sqlDraft.query = e.target.value; };
  document.querySelectorAll("[data-sql-load]").forEach((el) => el.onclick = () => {
    const found = (state.snap.sqlQueries || []).find((x) => x.name === el.dataset.sqlLoad);
    if (found) {
      state.sqlDraft = { name: found.name, targetSheet: found.targetSheet, query: found.query };
      render();
    }
  });
  if (q("btn-sql-run")) q("btn-sql-run").onclick = () => {
    runCmd("data.sql_run", {
      name: state.sqlDraft.name,
      targetSheet: state.sqlDraft.targetSheet,
      query: state.sqlDraft.query,
    });
  };
  if (q("btn-sql-save")) q("btn-sql-save").onclick = () => {
    runCmd("data.sql_save", {
      name: state.sqlDraft.name,
      targetSheet: state.sqlDraft.targetSheet,
      query: state.sqlDraft.query,
    });
  };
  if (q("btn-sql-delete")) q("btn-sql-delete").onclick = () => {
    if (state.sqlDraft.name) runCmd("data.sql_delete", { name: state.sqlDraft.name });
  };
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
      runCmd("cell.set", { sheet: state.snap && state.snap.activeSheet, row: r, col: c, value: val });
    };
  });
  document.querySelectorAll("[data-open-fn-cat]").forEach((el) => { el.onclick = async () => { state.modal = "fn"; state.fnCat = el.dataset.openFnCat; state.fnQuery = ""; await loadFunctions(); }; });
  document.querySelectorAll("[data-close-modal]:not([data-cmd])").forEach((el) => {
    el.onclick = (e) => {
      if (e.target === el || el.tagName === "BUTTON") {
        state.modal = null;
        if (state.inputPrompt) state.inputPrompt = null;
        if (state.unsavedConfirm) state.unsavedConfirm = null;
        render();
      }
    };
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

  bindFilterEvents(q);

  // Ribbon & mini-toolbar selects
  if (q("rib-font-fam")) q("rib-font-fam").onchange = (e) => runCmd("home.font_family", { value: e.target.value });
  if (q("rib-font-sz")) q("rib-font-sz").onchange = (e) => runCmd("home.font_size", { value: Number(e.target.value) });
  if (q("ctx-font")) q("ctx-font").onchange = (e) => runCmd("home.font_family", { value: e.target.value });
  if (q("ctx-font-sz")) q("ctx-font-sz").onchange = (e) => runCmd("home.font_size", { value: Number(e.target.value) });
  if (q("rib-page-size")) q("rib-page-size").onchange = (e) => runCmd("page.size", { value: e.target.value });
  if (q("rib-page-margins")) q("rib-page-margins").onchange = (e) => runCmd("page.margins", { value: e.target.value });
  if (q("zoom-slider")) {
    const applyZoomPreview = (value) => {
      const z = Math.max(50, Math.min(200, Math.round(Number(value) || 100)));
      if (state.snap) state.snap.zoom = z;
      const lbl = q("zoom-value");
      if (lbl) lbl.textContent = `${z}%`;
      ui.scheduleCanvasDraw();
      return z;
    };
    q("zoom-slider").oninput = (e) => applyZoomPreview(e.target.value);
    q("zoom-slider").onchange = (e) => {
      const z = applyZoomPreview(e.target.value);
      runCmd("view.zoom", { value: z }, { silent: true });
    };
  }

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
  if (q("bs-search")) q("bs-search").oninput = (e) => {
    state.recentQuery = e.target.value;
    const query = String(state.recentQuery || "").trim().toLowerCase();
    let shown = 0;
    document.querySelectorAll("[data-recent-row]").forEach((row) => {
      const hit = !query || String(row.dataset.recentText || "").includes(query);
      row.style.display = hit ? "" : "none";
      if (hit) shown += 1;
    });
    const empty = document.querySelector("[data-recent-empty]");
    if (empty) empty.style.display = shown ? "none" : "";
  };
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

  bindFormatCellsEvents(q);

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

  bindDataValidationEvents(q);

  // Insert Function modal
  if (q("fn-search-inp")) q("fn-search-inp").oninput = async (e) => {
    const query = e.target.value;
    state.fnQuery = query;
    const seq = (state.fnSearchSeq = (state.fnSearchSeq || 0) + 1);
    try {
      const results = await invoke("search_functions", { query, category: state.fnCat, limit: 80 });
      if (seq !== state.fnSearchSeq) return;
      state.fnResults = results || [];
      if (state.fnResults.length && !state.fnResults.some((f) => f.name === state.fnSelected)) {
        state.fnSelected = state.fnResults[0].name;
      }
      updateFnModalLive();
    } catch (err) { console.error("[ClearGrid]", "search_functions", err); }
  };
  document.querySelectorAll("[data-fn-cat]").forEach((el) => el.onclick = () => { state.fnCat = el.dataset.fnCat; loadFunctions(); });
  const fnList = q("fn-list");
  if (fnList) {
    fnList.onclick = (e) => {
      const el = e.target && e.target.closest ? e.target.closest("[data-fn-pick]") : null;
      if (!el) return;
      state.fnSelected = el.dataset.fnPick;
      updateFnModalLive();
    };
  }
  if (q("btn-insert-fn")) q("btn-insert-fn").onclick = () => {
    const name = state.fnSelected;
    state.modal = null;
    runCmd("formulas.insert_fn", { formula: `=${name}()` });
  };

  // Command Search palette
  const bindPaletteItems = (root) => {
    (root || document).querySelectorAll("[data-pal-cmd]").forEach((el) => {
      el.onclick = () => { state.modal = null; runCmd(el.dataset.palCmd, {}); };
    });
  };
  bindPaletteItems();
  if (q("pal-inp")) q("pal-inp").oninput = (e) => {
    state.paletteQuery = e.target.value;
    const list = q("pal-list");
    if (!list) return;
    const term = String(state.paletteQuery || "").toLowerCase();
    const items = (state.commands || []).filter((c) => !term || c.label.toLowerCase().includes(term) || c.id.toLowerCase().includes(term)).slice(0, 30);
    list.innerHTML = items.map((c) => `<button class="fn-item" data-pal-cmd="${esc(c.id)}"><span><b>${esc(c.label)}</b> <span style="color:var(--text-muted);font-size:10.5px">${esc(c.tab)}</span></span><span style="color:var(--text-muted);font-size:10.5px">${esc(c.shortcut)}</span></button>`).join("");
    bindPaletteItems(list);
  };

  // Find & Replace
  const syncFindInputs = () => {
    if (q("find-inp")) state.findQuery = q("find-inp").value;
    if (q("repl-inp")) state.findReplace = q("repl-inp").value;
    if (q("find-case")) state.findCaseSensitive = !!q("find-case").checked;
    if (q("find-in")) state.findSearchIn = q("find-in").value || "both";
  };
  const jumpToFindMatch = async (match) => {
    if (!match) return;
    const m = String(match.addr || "").match(/^([A-Za-z]+)(\d+)$/);
    if (!m) return;
    let c = 0;
    for (const ch of m[1].toUpperCase()) c = c * 26 + (ch.charCodeAt(0) - 64);
    const r = Number(m[2]) - 1;
    optimisticActive(r, c - 1);
    await runCmd("cell.select", { sheet: match.sheet, row: r, col: c - 1 }, { silent: true });
  };
  const runFindSearch = async () => {
    syncFindInputs();
    state.findMatches = await invoke("find_in_workbook", {
      query: state.findQuery,
      caseSensitive: state.findCaseSensitive,
      searchIn: state.findSearchIn,
    });
    if (state.findMatches.length === 0) state.findIndex = -1;
    else if (state.findIndex < 0 || state.findIndex >= state.findMatches.length) state.findIndex = 0;
    return state.findMatches;
  };
  const stepFindMatch = async (delta) => {
    syncFindInputs();
    if (!state.findMatches.length) {
      await runFindSearch();
      if (state.findMatches.length) await jumpToFindMatch(state.findMatches[0]);
      render();
      return;
    }
    const len = state.findMatches.length;
    state.findIndex = (state.findIndex + delta + len) % len;
    await jumpToFindMatch(state.findMatches[state.findIndex]);
    render();
  };
  if (q("find-inp")) {
    q("find-inp").oninput = (e) => {
      state.findQuery = e.target.value;
      state.findMatches = [];
      state.findIndex = -1;
    };
    q("find-inp").onkeydown = (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        stepFindMatch(e.shiftKey ? -1 : 1);
      }
    };
  }
  if (q("repl-inp")) q("repl-inp").oninput = (e) => { state.findReplace = e.target.value; };
  if (q("find-case")) q("find-case").onchange = async (e) => {
    state.findCaseSensitive = !!e.target.checked;
    if (state.findQuery) {
      state.findIndex = 0;
      await runFindSearch();
    }
    render();
  };
  if (q("find-in")) q("find-in").onchange = async (e) => {
    state.findSearchIn = e.target.value || "both";
    if (state.findQuery) {
      state.findIndex = 0;
      await runFindSearch();
    }
    render();
  };
  if (q("btn-find-go")) q("btn-find-go").onclick = async () => {
    state.findIndex = 0;
    await runFindSearch();
    render();
  };
  if (q("btn-find-next")) q("btn-find-next").onclick = () => stepFindMatch(1);
  if (q("btn-find-prev")) q("btn-find-prev").onclick = () => stepFindMatch(-1);
  if (q("btn-repl-one")) q("btn-repl-one").onclick = async () => {
    syncFindInputs();
    const target = state.findMatches[state.findIndex] || null;
    try {
      const res = await invoke("replace_in_workbook", {
        find: state.findQuery,
        replace: state.findReplace,
        all: false,
        caseSensitive: state.findCaseSensitive,
        searchIn: state.findSearchIn,
        targetSheet: target ? target.sheet : null,
        targetAddr: target ? target.addr : null,
      });
      state.snap = res.snapshot;
      showToast(res.message);
      await runFindSearch();
      if (state.findMatches.length) await jumpToFindMatch(state.findMatches[state.findIndex]);
      render();
    } catch (err) { showToast(String(err)); }
  };
  if (q("btn-repl-all")) q("btn-repl-all").onclick = async () => {
    syncFindInputs();
    try {
      const res = await invoke("replace_in_workbook", {
        find: state.findQuery,
        replace: state.findReplace,
        all: true,
        caseSensitive: state.findCaseSensitive,
        searchIn: state.findSearchIn,
      });
      state.snap = res.snapshot;
      showToast(res.message);
      await runFindSearch();
      render();
    } catch (err) { showToast(String(err)); }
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
}
