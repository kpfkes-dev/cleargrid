// ClearGrid Studio — AutoFilter popover rendering and event bindings
import { state, ui, esc, ic, t, closePopups, clampPopupPos } from "./state.js";
import { runCmd } from "./bridge.js";

const render = () => ui.render();

export function renderFilterPopover() {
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

export function bindFilterEvents(q) {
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
}
