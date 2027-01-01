// ClearGrid Studio — Chart selection, live move, 8-way resize, type switcher, inline title rename
import { state, ui } from "./state.js";
import { runCmd } from "./bridge.js";

const render = () => ui.render();

export function bindChartEvents() {
  // Chart selection, live move and 8-way resize
  const MIN_CHART_W = 240, MIN_CHART_H = 150;
  const clampVal = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
  const selectChart = (id) => {
    state.selectedChart = id;
    document.querySelectorAll(".chart-card").forEach((el) => {
      el.classList.toggle("selected", Number(el.dataset.chartId) === id);
    });
  };
  const captureElPointer = (el, onCancel) => {
    let pid = null;
    const release = () => {
      if (pid != null) {
        try {
          if (typeof el.releasePointerCapture === "function") el.releasePointerCapture(pid);
        } catch (_) { /* already released */ }
        pid = null;
      }
    };
    el.addEventListener("pointerdown", (pe) => {
      if (pe.button !== 0) return;
      pid = pe.pointerId;
      try {
        if (typeof el.setPointerCapture === "function" && pe.pointerId != null) el.setPointerCapture(pe.pointerId);
      } catch (_) { /* synthetic event */ }
    });
    el.addEventListener("pointerup", release);
    el.addEventListener("pointercancel", () => { release(); onCancel(); });
    el.addEventListener("lostpointercapture", () => { release(); onCancel(); });
  };
  document.querySelectorAll("[data-chart-move]").forEach((card) => {
    captureElPointer(card, () => window.dispatchEvent(new Event("mouseup")));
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
    captureElPointer(handle, () => window.dispatchEvent(new Event("mouseup")));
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
}

export function bindChartGlobalListeners() {
document.addEventListener("mousedown", (e) => {
  if (state.selectedChart == null) return;
  if (e.target && e.target.closest && e.target.closest(".chart-card")) return;
  state.selectedChart = null;
  document.querySelectorAll(".chart-card.selected").forEach((el) => el.classList.remove("selected"));
});
}
