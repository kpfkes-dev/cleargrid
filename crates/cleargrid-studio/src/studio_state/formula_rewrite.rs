use super::*;

impl StudioState {
    pub(super) fn rewrite_formulas_structural(&mut self, target_sheet: &str, is_row: bool, at: u32, delta: i64) {
        let sheets: Vec<String> = self.sheets_order.clone();
        for sh in sheets {
            let is_same_sheet = sh.eq_ignore_ascii_case(target_sheet);
            let Some(ex) = self.extras.get_mut(&sh) else { continue };
            let keys: Vec<(u32, u32)> = ex
                .raw_cells
                .iter()
                .filter(|(_, v)| v.starts_with('='))
                .map(|(&k, _)| k)
                .collect();
            for k in keys {
                if let Some(raw) = ex.raw_cells.get(&k).cloned() {
                    let updated = rewrite_formula_refs(&raw, target_sheet, is_same_sheet, is_row, at, delta);
                    if updated != raw {
                        ex.raw_cells.insert(k, updated);
                    }
                }
            }
        }
    }
}

fn rewrite_formula_refs(formula: &str, target_sheet: &str, is_same_sheet: bool, is_row: bool, at: u32, delta: i64) -> String {
    let bytes = formula.as_bytes();
    let target_lo = target_sheet.to_lowercase();
    let mut out = String::with_capacity(formula.len() + 8);
    let mut i = 0usize;
    let mut in_str = false;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            in_str = !in_str;
            out.push('"');
            i += 1;
            continue;
        }
        if in_str {
            let ch = formula[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }

        // Check for optional sheet prefix: Name! or 'Name'!
        let mut ref_start = i;
        let mut apply_here = is_same_sheet;
        let mut prefix_len = 0usize;
        if let Some(excl) = formula[i..].find('!') {
            let cand = &formula[i..i + excl];
            let valid_unquoted = !cand.is_empty()
                && cand.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.');
            let valid_quoted = cand.len() >= 2 && cand.starts_with('\'') && cand.ends_with('\'');
            if valid_unquoted || valid_quoted {
                let clean = cand.trim_matches('\'').replace("''", "'");
                apply_here = clean.to_lowercase() == target_lo;
                prefix_len = excl + 1;
                ref_start = i + prefix_len;
            }
        }

        // Try parsing a cell reference or range at ref_start
        if let Some((r1, c1, ar1, ac1, len1)) = parse_single_ref(&formula[ref_start..]) {
            // Make sure it's not part of a longer identifier before it (unless preceded by !)
            let prev_ok = if prefix_len > 0 || i == 0 {
                true
            } else {
                formula[..i]
                    .chars()
                    .next_back()
                    .is_none_or(|ch| !ch.is_alphanumeric() && ch != '_')
            };
            if prev_ok && apply_here {
                let after1 = ref_start + len1;
                if bytes.get(after1) == Some(&b':') {
                    if let Some((r2, c2, ar2, ac2, len2)) = parse_single_ref(&formula[after1 + 1..]) {
                        let end_pos = after1 + 1 + len2;
                        let next_ok = formula[end_pos..]
                            .chars()
                            .next()
                            .is_none_or(|ch| !ch.is_alphanumeric() && ch != '_');
                        if next_ok {
                            if prefix_len > 0 {
                                out.push_str(&formula[i..ref_start]);
                            }
                            let (nr1, nc1, nr2, nc2) = shift_range_bounds(r1, c1, r2, c2, is_row, at, delta);
                            out.push_str(&fmt_ref(nr1, nc1, ar1, ac1));
                            out.push(':');
                            out.push_str(&fmt_ref(nr2, nc2, ar2, ac2));
                            i = end_pos;
                            continue;
                        }
                    }
                } else {
                    let next_ok = formula[after1..]
                        .chars()
                        .next()
                        .is_none_or(|ch| !ch.is_alphanumeric() && ch != '_' && ch != '(');
                    if next_ok {
                        if prefix_len > 0 {
                            out.push_str(&formula[i..ref_start]);
                        }
                        if let Some((nr, nc)) = shift_single_coord(r1, c1, is_row, at, delta) {
                            out.push_str(&fmt_ref(nr, nc, ar1, ac1));
                        } else {
                            out.push_str("#REF!");
                        }
                        i = after1;
                        continue;
                    }
                }
            }
        }

        let ch = formula[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn parse_single_ref(s: &str) -> Option<(u32, u32, bool, bool, usize)> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let abs_col = if bytes.get(i) == Some(&b'$') { i += 1; true } else { false };
    let col_start = i;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
    }
    if i == col_start || i - col_start > 3 {
        return None;
    }
    let abs_row = if bytes.get(i) == Some(&b'$') { i += 1; true } else { false };
    let row_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == row_start {
        return None;
    }
    let col_end = if abs_row { row_start - 1 } else { row_start };
    let col_str = &s[col_start..col_end];
    let mut col_idx: u32 = 0;
    for ch in col_str.bytes() {
        col_idx = col_idx * 26 + u32::from(ch.to_ascii_uppercase() - b'A' + 1);
    }
    let row_num: u32 = s[row_start..i].parse().ok()?;
    if row_num == 0 || col_idx == 0 {
        return None;
    }
    Some((row_num - 1, col_idx - 1, abs_row, abs_col, i))
}

fn shift_single_coord(r: u32, c: u32, is_row: bool, at: u32, delta: i64) -> Option<(u32, u32)> {
    if is_row {
        if delta > 0 && r >= at {
            Some((r + delta as u32, c))
        } else if delta < 0 && r == at {
            None
        } else if delta < 0 && r > at {
            Some((r.saturating_sub((-delta) as u32), c))
        } else {
            Some((r, c))
        }
    } else if delta > 0 && c >= at {
        Some((r, c + delta as u32))
    } else if delta < 0 && c == at {
        None
    } else if delta < 0 && c > at {
        Some((r, c.saturating_sub((-delta) as u32)))
    } else {
        Some((r, c))
    }
}

fn shift_range_bounds(r1: u32, c1: u32, r2: u32, c2: u32, is_row: bool, at: u32, delta: i64) -> (u32, u32, u32, u32) {
    if is_row {
        let lo = r1.min(r2);
        let hi = r1.max(r2);
        let (nlo, nhi) = if delta > 0 {
            let d = delta as u32;
            if at <= lo { (lo + d, hi + d) }
            else if at <= hi { (lo, hi + d) }
            else { (lo, hi) }
        } else {
            let d = (-delta) as u32;
            if at < lo { (lo.saturating_sub(d), hi.saturating_sub(d)) }
            else if at <= hi { (lo, hi.saturating_sub(d).max(lo)) }
            else { (lo, hi) }
        };
        (nlo, c1, nhi, c2)
    } else {
        let lo = c1.min(c2);
        let hi = c1.max(c2);
        let (nlo, nhi) = if delta > 0 {
            let d = delta as u32;
            if at <= lo { (lo + d, hi + d) }
            else if at <= hi { (lo, hi + d) }
            else { (lo, hi) }
        } else {
            let d = (-delta) as u32;
            if at < lo { (lo.saturating_sub(d), hi.saturating_sub(d)) }
            else if at <= hi { (lo, hi.saturating_sub(d).max(lo)) }
            else { (lo, hi) }
        };
        (r1, nlo, r2, nhi)
    }
}

fn fmt_ref(r: u32, c: u32, abs_row: bool, abs_col: bool) -> String {
    let mut s = String::new();
    if abs_col {
        s.push('$');
    }
    s.push_str(&col_to_letters(c));
    if abs_row {
        s.push('$');
    }
    s.push_str(&(r + 1).to_string());
    s
}
