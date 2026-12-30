use super::super::*;

impl StudioState {
    pub(super) fn dispatch_format(
        &mut self,
        cmd: &str,
        payload: &Value,
        _extra_data: &mut Option<Value>,
    ) -> Option<Result<CommandResultDto, String>> {
        let msg: String;
        let is_format_cmd = matches!(
            cmd,
            "home.bold"
                | "home.italic"
                | "home.underline"
                | "home.strike"
                | "home.font_family"
                | "home.font_size"
                | "home.font_inc"
                | "home.font_dec"
                | "home.fg_color"
                | "home.bg_color"
                | "home.border"
                | "home.border_edge"
                | "home.border_draw_range"
                | "home.align_h"
                | "home.align_v"
                | "home.indent_inc"
                | "home.indent_dec"
                | "home.wrap"
                | "home.merge"
                | "home.num_fmt"
                | "home.currency"
                | "home.percent"
                | "home.comma"
                | "home.dec_inc"
                | "home.dec_dec"
                | "home.cond_fmt_add"
                | "home.cond_fmt_clear"
                | "home.format_table"
                | "insert.table"
                | "home.cell_style"
                | "home.apply_format"
        );
        if !is_format_cmd {
            return None;
        }
        if let Err(e) = self.check_not_protected() {
            return Some(Err(e));
        }
        match cmd {
            "home.bold" => {
                self.push_undo();
                let next = !self.active_extra().meta.get(&(self.active_row, self.active_col)).map(|m| m.bold).unwrap_or(false);
                self.apply_to_selection(|m| m.bold = next);
                self.dirty = true;
                msg = format!("Bold {}", if next { "ON" } else { "OFF" });
            }
            "home.italic" => {
                self.push_undo();
                let next = !self.active_extra().meta.get(&(self.active_row, self.active_col)).map(|m| m.italic).unwrap_or(false);
                self.apply_to_selection(|m| m.italic = next);
                self.dirty = true;
                msg = format!("Italic {}", if next { "ON" } else { "OFF" });
            }
            "home.underline" => {
                self.push_undo();
                let next = !self.active_extra().meta.get(&(self.active_row, self.active_col)).map(|m| m.underline).unwrap_or(false);
                self.apply_to_selection(|m| m.underline = next);
                self.dirty = true;
                msg = format!("Underline {}", if next { "ON" } else { "OFF" });
            }
            "home.strike" => {
                self.push_undo();
                let next = !self.active_extra().meta.get(&(self.active_row, self.active_col)).map(|m| m.strikethrough).unwrap_or(false);
                self.apply_to_selection(|m| m.strikethrough = next);
                self.dirty = true;
                msg = format!("Strikethrough {}", if next { "ON" } else { "OFF" });
            }
            "home.font_family" => {
                let fam = payload.get("value").and_then(Value::as_str).unwrap_or("Inter").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| m.font_family = fam.clone());
                self.dirty = true;
                msg = format!("Font set to {}", fam);
            }
            "home.font_size" => {
                let sz = payload.get("value").and_then(Value::as_u64).unwrap_or(11).clamp(6, 72) as u16;
                self.push_undo();
                self.apply_to_selection(|m| m.font_size = sz);
                self.dirty = true;
                msg = format!("Font size {}pt", sz);
            }
            "home.font_inc" => {
                self.push_undo();
                self.apply_to_selection(|m| m.font_size = (m.font_size + 1).min(72));
                self.dirty = true;
                msg = "Increased font size".to_owned();
            }
            "home.font_dec" => {
                self.push_undo();
                self.apply_to_selection(|m| m.font_size = m.font_size.saturating_sub(1).max(6));
                self.dirty = true;
                msg = "Decreased font size".to_owned();
            }
            "home.fg_color" => {
                let col = payload.get("color").and_then(Value::as_str).unwrap_or("").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| m.fg_color = col.clone());
                self.dirty = true;
                msg = format!("Font color {}", if col.is_empty() { "Auto" } else { &col });
            }
            "home.bg_color" => {
                let col = payload.get("color").and_then(Value::as_str).unwrap_or("").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| m.bg_color = col.clone());
                self.dirty = true;
                msg = format!("Fill color {}", if col.is_empty() { "None" } else { &col });
            }
            "home.border" => {
                let b = payload.get("style").and_then(Value::as_str).unwrap_or("all").to_owned();
                let line_style = payload.get("lineStyle").and_then(Value::as_str).unwrap_or("").to_owned();
                let color = payload.get("color").and_then(Value::as_str).unwrap_or("").to_owned();
                self.push_undo();
                self.apply_border_to_selection_styled(&b, &line_style, &color);
                self.dirty = true;
                msg = format!("Border: {}", b);
            }
            "home.border_edge" => {
                let row = payload.get("row").and_then(Value::as_u64).unwrap_or(self.active_row as u64) as u32;
                let col = payload.get("col").and_then(Value::as_u64).unwrap_or(self.active_col as u64) as u32;
                let edge = payload.get("edge").and_then(Value::as_str).unwrap_or("b").to_owned();
                let erase = payload.get("erase").and_then(Value::as_bool).unwrap_or(false);
                let line_style = payload.get("lineStyle").and_then(Value::as_str).unwrap_or("thin").to_owned();
                let color = payload.get("color").and_then(Value::as_str).unwrap_or("").to_owned();
                self.push_undo();
                if erase || line_style == "none" {
                    self.clear_single_border_edge(row, col, &edge);
                    msg = "Erased border edge".to_owned();
                } else {
                    self.set_single_border_edge(row, col, &edge, &line_style, &color);
                    msg = format!("Border edge: {}", edge);
                }
                self.dirty = true;
            }
            "home.border_draw_range" => {
                let r0 = payload.get("r0").and_then(Value::as_u64).unwrap_or(self.sel_r0 as u64) as u32;
                let c0 = payload.get("c0").and_then(Value::as_u64).unwrap_or(self.sel_c0 as u64) as u32;
                let r1 = payload.get("r1").and_then(Value::as_u64).unwrap_or(self.sel_r1 as u64) as u32;
                let c1 = payload.get("c1").and_then(Value::as_u64).unwrap_or(self.sel_c1 as u64) as u32;
                let mode = payload.get("mode").and_then(Value::as_str).unwrap_or("outside").to_owned();
                let line_style = payload.get("lineStyle").and_then(Value::as_str).unwrap_or("thin").to_owned();
                let color = payload.get("color").and_then(Value::as_str).unwrap_or("").to_owned();
                let (ra, rb) = (r0.min(r1), r0.max(r1));
                let (ca, cb) = (c0.min(c1), c0.max(c1));
                self.push_undo();
                self.apply_border_to_bounds(ra, ca, rb, cb, &mode, &line_style, &color);
                self.dirty = true;
                msg = format!("Border: {}", mode);
            }
            "home.align_h" => {
                let a = payload.get("value").and_then(Value::as_str).unwrap_or("left").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| m.h_align = a.clone());
                self.dirty = true;
                msg = format!("Align {}", a);
            }
            "home.align_v" => {
                let a = payload.get("value").and_then(Value::as_str).unwrap_or("middle").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| m.v_align = a.clone());
                self.dirty = true;
                msg = format!("Vertical align {}", a);
            }
            "home.indent_inc" => {
                self.push_undo();
                self.apply_to_selection(|m| m.indent = (m.indent + 1).min(8));
                self.dirty = true;
                msg = "Increased indent".to_owned();
            }
            "home.indent_dec" => {
                self.push_undo();
                self.apply_to_selection(|m| m.indent = m.indent.saturating_sub(1));
                self.dirty = true;
                msg = "Decreased indent".to_owned();
            }
            "home.wrap" => {
                self.push_undo();
                let next = !self.active_extra().meta.get(&(self.active_row, self.active_col)).map(|m| m.wrap).unwrap_or(false);
                self.apply_to_selection(|m| m.wrap = next);
                self.dirty = true;
                msg = format!("Wrap Text {}", if next { "ON" } else { "OFF" });
            }
            "home.merge" => {
                let bounds = self.selection_bounds();
                let mode = payload.get("mode").and_then(Value::as_str).unwrap_or("toggle");
                let overlaps = |&(a, b, c, d): &(u32, u32, u32, u32)| {
                    a <= bounds.2 && c >= bounds.0 && b <= bounds.3 && d >= bounds.1
                };
                match mode {
                    "unmerge" => {
                        let has_hit = self.active_extra().merged.iter().any(overlaps);
                        if has_hit {
                            self.push_undo();
                            self.active_extra_mut().merged.retain(|m| !overlaps(m));
                            self.dirty = true;
                            msg = "Unmerged cells".to_owned();
                        } else {
                            msg = "No merged cells in selection".to_owned();
                        }
                    }
                    "merge_across" => {
                        if bounds.1 < bounds.3 {
                            self.push_undo();
                            self.active_extra_mut().merged.retain(|m| !overlaps(m));
                            for r in bounds.0..=bounds.2 {
                                self.active_extra_mut().merged.push((r, bounds.1, r, bounds.3));
                            }
                            self.dirty = true;
                            msg = format!("Merged across {}", range_a1(bounds.0, bounds.1, bounds.2, bounds.3));
                        } else {
                            msg = "Select multiple columns to merge across".to_owned();
                        }
                    }
                    "merge_cells" => {
                        if bounds.0 != bounds.2 || bounds.1 != bounds.3 {
                            self.push_undo();
                            self.active_extra_mut().merged.retain(|m| !overlaps(m));
                            self.active_extra_mut().merged.push(bounds);
                            self.dirty = true;
                            msg = format!("Merged {}", range_a1(bounds.0, bounds.1, bounds.2, bounds.3));
                        } else {
                            msg = "Select multiple cells to merge".to_owned();
                        }
                    }
                    "merge_center" => {
                        if bounds.0 != bounds.2 || bounds.1 != bounds.3 {
                            self.push_undo();
                            self.active_extra_mut().merged.retain(|m| !overlaps(m));
                            self.active_extra_mut().merged.push(bounds);
                            self.apply_to_selection(|m| m.h_align = "center".to_owned());
                            self.dirty = true;
                            msg = format!("Merged {}", range_a1(bounds.0, bounds.1, bounds.2, bounds.3));
                        } else {
                            msg = "Select multiple cells to merge".to_owned();
                        }
                    }
                    _ => {
                        if let Some(pos) = self.active_extra().merged.iter().position(|&(a, b, c, d)| {
                            (a, b, c, d) == bounds
                                || (bounds.0 >= a && bounds.2 <= c && bounds.1 >= b && bounds.3 <= d)
                        }) {
                            self.push_undo();
                            self.active_extra_mut().merged.remove(pos);
                            self.dirty = true;
                            msg = "Unmerged cells".to_owned();
                        } else if bounds.0 != bounds.2 || bounds.1 != bounds.3 {
                            self.push_undo();
                            self.active_extra_mut().merged.push(bounds);
                            self.apply_to_selection(|m| m.h_align = "center".to_owned());
                            self.dirty = true;
                            msg = format!("Merged {}", range_a1(bounds.0, bounds.1, bounds.2, bounds.3));
                        } else {
                            msg = "Select multiple cells to merge".to_owned();
                        }
                    }
                }
            }
            "home.num_fmt" => {
                let fmt = payload.get("value").and_then(Value::as_str).unwrap_or("general").to_owned();
                let custom = payload.get("custom").and_then(Value::as_str).unwrap_or("").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| {
                    m.num_fmt = fmt.clone();
                    if !custom.is_empty() {
                        m.custom_fmt = custom.clone();
                    }
                });
                self.dirty = true;
                msg = format!("Format: {}", if !custom.is_empty() { &custom } else { &fmt });
            }
            "home.currency" => {
                self.push_undo();
                self.apply_to_selection(|m| m.num_fmt = "currency".to_owned());
                self.dirty = true;
                msg = "Applied Accounting Currency".to_owned();
            }
            "home.percent" => {
                self.push_undo();
                self.apply_to_selection(|m| m.num_fmt = "percent".to_owned());
                self.dirty = true;
                msg = "Applied Percent Style".to_owned();
            }
            "home.comma" => {
                self.push_undo();
                self.apply_to_selection(|m| m.num_fmt = "comma".to_owned());
                self.dirty = true;
                msg = "Applied Comma Style".to_owned();
            }
            "home.dec_inc" => {
                self.push_undo();
                self.apply_to_selection(|m| {
                    m.num_fmt = match m.num_fmt.as_str() {
                        "integer" | "number0" => "number2".to_owned(),
                        "percent" => "percent2".to_owned(),
                        _ => "number2".to_owned(),
                    };
                });
                self.dirty = true;
                msg = "Increased decimal places".to_owned();
            }
            "home.dec_dec" => {
                self.push_undo();
                self.apply_to_selection(|m| {
                    m.num_fmt = match m.num_fmt.as_str() {
                        "number2" | "comma" => "number0".to_owned(),
                        "percent2" | "percent1" => "percent".to_owned(),
                        _ => "integer".to_owned(),
                    };
                });
                self.dirty = true;
                msg = "Decreased decimal places".to_owned();
            }
            "home.cond_fmt_add" => {
                let preset = payload.get("preset").and_then(Value::as_str).unwrap_or("data_bar_blue").to_owned();
                let range = payload
                    .get("range")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        let b = self.selection_bounds();
                        range_a1(b.0, b.1, b.2, b.3)
                    });
                let threshold = payload.get("threshold").and_then(Value::as_str).unwrap_or("0").to_owned();
                self.push_undo();
                let id = self.next_id;
                self.next_id += 1;
                self.active_extra_mut().cond_rules.push(CondRuleDto { id, range: range.clone(), preset: preset.clone(), threshold });
                self.dirty = true;
                msg = format!("Added {} on {}", preset, range);
            }
            "home.cond_fmt_clear" => {
                if !self.active_extra().cond_rules.is_empty() {
                    self.push_undo();
                    self.active_extra_mut().cond_rules.clear();
                    self.dirty = true;
                }
                msg = "Cleared conditional formatting".to_owned();
            }
            "home.format_table" | "insert.table" => {
                let (r0, c0, r1, c1) = self.selection_bounds();
                let bounds = if r0 == r1 && c0 == c1 { self.detect_table_bounds() } else { (r0, c0, r1, c1) };
                self.push_undo();
                for c in bounds.1..=bounds.3 {
                    let m = self.active_extra_mut().meta.entry((bounds.0, c)).or_default();
                    m.bold = true;
                    m.fg_color = "#FFFFFF".to_owned();
                    m.bg_color = "#0F7643".to_owned();
                }
                for r in (bounds.0 + 1)..=bounds.2 {
                    if (r - bounds.0) % 2 == 0 {
                        for c in bounds.1..=bounds.3 {
                            let m = self.active_extra_mut().meta.entry((r, c)).or_default();
                            m.bg_color = "#F0FDF4".to_owned();
                        }
                    }
                }
                self.active_extra_mut().filter_range = Some(bounds);
                self.dirty = true;
                msg = format!("Formatted table {}", range_a1(bounds.0, bounds.1, bounds.2, bounds.3));
            }
            "home.cell_style" => {
                let style = payload.get("style").and_then(Value::as_str).unwrap_or("accent");
                self.push_undo();
                self.apply_to_selection(|m| match style {
                    "good" => { m.bg_color = "#DCFCE7".to_owned(); m.fg_color = "#0F7643".to_owned(); m.bold = true; }
                    "bad" => { m.bg_color = "#FEE2E2".to_owned(); m.fg_color = "#DC2626".to_owned(); m.bold = true; }
                    "neutral" => { m.bg_color = "#FEF3C7".to_owned(); m.fg_color = "#92400E".to_owned(); }
                    "heading" => { m.bold = true; m.border = "bottom".to_owned(); m.font_size = 13; }
                    "total" => { m.bold = true; m.border = "top_bottom".to_owned(); m.bg_color = "#F3F4F6".to_owned(); }
                    _ => { m.bg_color = "#EFF6FF".to_owned(); m.fg_color = "#1D4ED8".to_owned(); }
                });
                self.dirty = true;
                msg = format!("Applied '{}' style", style);
            }
            "home.apply_format" => {
                self.push_undo();
                let (r0, c0, r1, c1) = self.selection_bounds();
                self.apply_to_selection(|m| {
                    if let Some(v) = payload.get("numFmt").and_then(Value::as_str) { m.num_fmt = v.to_owned(); }
                    if let Some(v) = payload.get("customFmt").and_then(Value::as_str) { m.custom_fmt = v.to_owned(); }
                    if let Some(v) = payload.get("fontFamily").and_then(Value::as_str) { m.font_family = v.to_owned(); }
                    if let Some(v) = payload.get("fontSize").and_then(Value::as_u64) { m.font_size = v.clamp(6, 72) as u16; }
                    if let Some(v) = payload.get("bold").and_then(Value::as_bool) { m.bold = v; }
                    if let Some(v) = payload.get("italic").and_then(Value::as_bool) { m.italic = v; }
                    if let Some(v) = payload.get("underline").and_then(Value::as_bool) {
                        m.underline = v;
                        if !v {
                            m.underline_style = "none".to_owned();
                        } else if m.underline_style == "none" {
                            m.underline_style = "single".to_owned();
                        }
                    }
                    if let Some(v) = payload.get("underlineStyle").and_then(Value::as_str) {
                        m.underline_style = v.to_owned();
                        m.underline = v != "none" && !v.is_empty();
                    }
                    if let Some(v) = payload.get("strikethrough").and_then(Value::as_bool) { m.strikethrough = v; }
                    if let Some(v) = payload.get("superscript").and_then(Value::as_bool) { m.superscript = v; if v { m.subscript = false; } }
                    if let Some(v) = payload.get("subscript").and_then(Value::as_bool) { m.subscript = v; if v { m.superscript = false; } }
                    if let Some(v) = payload.get("fgColor").and_then(Value::as_str) { m.fg_color = v.to_owned(); }
                    if let Some(v) = payload.get("bgColor").and_then(Value::as_str) { m.bg_color = v.to_owned(); }
                    if let Some(v) = payload.get("patternType").and_then(Value::as_str) { m.pattern_type = v.to_owned(); }
                    if let Some(v) = payload.get("patternColor").and_then(Value::as_str) { m.pattern_color = v.to_owned(); }
                    if let Some(v) = payload.get("hAlign").and_then(Value::as_str) { m.h_align = v.to_owned(); }
                    if let Some(v) = payload.get("vAlign").and_then(Value::as_str) { m.v_align = v.to_owned(); }
                    if let Some(v) = payload.get("wrap").and_then(Value::as_bool) { m.wrap = v; }
                    if let Some(v) = payload.get("shrinkToFit").and_then(Value::as_bool) { m.shrink_to_fit = v; }
                    if let Some(v) = payload.get("indent").and_then(Value::as_u64) { m.indent = v.min(15) as u8; }
                    if let Some(v) = payload.get("textRotation").and_then(Value::as_i64) { m.text_rotation = v.clamp(-90, 90) as i16; }
                    if let Some(v) = payload.get("readingOrder").and_then(Value::as_str) { m.reading_order = v.to_owned(); }
                    if let Some(v) = payload.get("border").and_then(Value::as_str) { m.border = v.to_owned(); }
                    if let Some(v) = payload.get("locked").and_then(Value::as_bool) { m.locked = v; }
                    if let Some(v) = payload.get("hiddenFormula").and_then(Value::as_bool) { m.hidden_formula = v; }
                });
                if let Some(be) = payload.get("borderEdges").and_then(Value::as_object) {
                    let parse_edge = |key: &str| -> Option<BorderEdge> {
                        let obj = be.get(key)?.as_object()?;
                        let st = obj.get("style")?.as_str()?;
                        if st.is_empty() || st == "none" {
                            return None;
                        }
                        let col = obj.get("color").and_then(Value::as_str).unwrap_or("");
                        Some(BorderEdge {
                            style: st.to_owned(),
                            color: normalize_border_color(col),
                        })
                    };
                    let t_e = parse_edge("t");
                    let mh_e = parse_edge("mh");
                    let b_e = parse_edge("b");
                    let l_e = parse_edge("l");
                    let mv_e = parse_edge("mv");
                    let r_e = parse_edge("r");
                    let dd_e = parse_edge("dd");
                    let du_e = parse_edge("du");
                    let ex = self.active_extra_mut();
                    let area = u64::from(r1.saturating_sub(r0).saturating_add(1))
                        .saturating_mul(u64::from(c1.saturating_sub(c0).saturating_add(1)));
                    let coords: Vec<(u32, u32)> = if area <= 100_000 {
                        let mut v = Vec::with_capacity(area as usize);
                        for r in r0..=r1 {
                            for c in c0..=c1 {
                                v.push((r, c));
                            }
                        }
                        v
                    } else {
                        ex.raw_cells
                            .keys()
                            .chain(ex.meta.keys())
                            .copied()
                            .filter(|&(r, c)| r >= r0 && r <= r1 && c >= c0 && c <= c1)
                            .collect::<BTreeSet<_>>()
                            .into_iter()
                            .collect()
                    };
                    for (r, c) in coords {
                        let m = ex.meta.entry((r, c)).or_default();
                        let mut full = BorderFull::default();
                        if r == r0 { full.t = t_e.clone(); } else { full.t = mh_e.clone(); }
                        if r == r1 { full.b = b_e.clone(); } else { full.b = mh_e.clone(); }
                        if c == c0 { full.l = l_e.clone(); } else { full.l = mv_e.clone(); }
                        if c == c1 { full.r = r_e.clone(); } else { full.r = mv_e.clone(); }
                        full.dd = dd_e.clone();
                        full.du = du_e.clone();
                        m.border = format_border_full(&full);
                    }
                }
                if let Some(merge_opt) = payload.get("mergeCells").and_then(Value::as_bool) {
                    let ex = self.active_extra_mut();
                    ex.merged.retain(|&(a, b, c, d)| !(a <= r1 && c >= r0 && b <= c1 && d >= c0));
                    if merge_opt && (r0 != r1 || c0 != c1) {
                        ex.merged.push((r0, c0, r1, c1));
                    }
                }
                self.dirty = true;
                msg = format!("Applied Format Cells to {}", range_a1(r0, c0, r1, c1));
            }
            _ => return None,
        }
        Some(self.finish_cmd(msg, None))
    }
}
