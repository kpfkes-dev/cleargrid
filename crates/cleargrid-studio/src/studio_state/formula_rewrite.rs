use super::*;

fn format_sheet_prefix(name: &str) -> String {
    let needs_quote = name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
        || name.chars().next().is_some_and(|c| c.is_ascii_digit());
    if needs_quote {
        format!("'{}'!", name.replace('\'', "''"))
    } else {
        format!("{name}!")
    }
}

impl StudioState {
    pub(super) fn rewrite_formulas_structural(&mut self, target_sheet: &str, is_row: bool, at: u32, delta: i64) {
        let sheets: Vec<String> = self.sheets_order.clone();
        let target_lo = target_sheet.to_lowercase();
        for sh in sheets {
            let is_same_sheet = sh.to_lowercase() == target_lo;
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

    pub(super) fn rewrite_named_ranges_structural(
        &mut self,
        target_sheet: &str,
        is_row: bool,
        at: u32,
        delta: i64,
    ) {
        for nr in &mut self.named_ranges {
            let updated = rewrite_formula_refs(&nr.refers_to, target_sheet, false, is_row, at, delta);
            if updated != nr.refers_to {
                nr.refers_to = updated;
            }
        }
        for nr in &mut self.pkg_defined_names {
            let is_same_sheet = nr
                .scope_sheet
                .and_then(|idx| self.sheets_order.get(idx))
                .is_some_and(|s| s.eq_ignore_ascii_case(target_sheet));
            let updated = rewrite_formula_refs(
                &nr.refers_to,
                target_sheet,
                is_same_sheet,
                is_row,
                at,
                delta,
            );
            if updated != nr.refers_to {
                nr.refers_to = updated;
            }
        }
    }

    pub(super) fn rewrite_sheet_name_refs(&mut self, old_sheet: &str, new_sheet: &str) {
        let old_lo = old_sheet.to_lowercase();
        let new_prefix = format_sheet_prefix(new_sheet);
        let sheets: Vec<String> = self.sheets_order.clone();
        for sh in sheets {
            let Some(ex) = self.extras.get_mut(&sh) else { continue };
            let keys: Vec<(u32, u32)> = ex
                .raw_cells
                .iter()
                .filter(|(_, v)| v.starts_with('='))
                .map(|(&k, _)| k)
                .collect();
            for k in keys {
                if let Some(raw) = ex.raw_cells.get(&k).cloned() {
                    let updated = rewrite_sheet_prefix_in_formula(&raw, &old_lo, &new_prefix);
                    if updated != raw {
                        ex.raw_cells.insert(k, updated);
                    }
                }
            }
        }
        for nr in &mut self.named_ranges {
            nr.refers_to = rewrite_sheet_prefix_in_formula(&nr.refers_to, &old_lo, &new_prefix);
        }
        for nr in &mut self.pkg_defined_names {
            nr.refers_to = rewrite_sheet_prefix_in_formula(&nr.refers_to, &old_lo, &new_prefix);
        }
    }

    pub(super) fn rewrite_deleted_sheet_refs(&mut self, deleted_sheet: &str) {
        let deleted_lo = deleted_sheet.to_lowercase();
        let sheets: Vec<String> = self.sheets_order.clone();
        for sh in sheets {
            let Some(ex) = self.extras.get_mut(&sh) else { continue };
            let keys: Vec<(u32, u32)> = ex
                .raw_cells
                .iter()
                .filter(|(_, v)| v.starts_with('='))
                .map(|(&k, _)| k)
                .collect();
            for k in keys {
                if let Some(raw) = ex.raw_cells.get(&k).cloned() {
                    let updated = rewrite_deleted_sheet_refs_in_formula(&raw, &deleted_lo);
                    if updated != raw {
                        ex.raw_cells.insert(k, updated);
                    }
                }
            }
        }
        for nr in &mut self.named_ranges {
            nr.refers_to = rewrite_deleted_sheet_refs_in_formula(&nr.refers_to, &deleted_lo);
        }
        for nr in &mut self.pkg_defined_names {
            nr.refers_to = rewrite_deleted_sheet_refs_in_formula(&nr.refers_to, &deleted_lo);
        }
    }

    /// Rewrite incoming formulas referencing any cut-moved cell (simultaneously,
    /// so overlapping cut/paste moves never double-rewrite).
    pub(super) fn rewrite_moved_cell_refs(
        &mut self,
        moves: &BTreeMap<(String, u32, u32), (String, u32, u32)>,
    ) {
        if moves.is_empty() {
            return;
        }
        let sheets: Vec<String> = self.sheets_order.clone();
        for sh in sheets {
            let sh_lo = sh.to_lowercase();
            let Some(ex) = self.extras.get_mut(&sh) else { continue };
            let keys: Vec<(u32, u32)> = ex
                .raw_cells
                .iter()
                .filter(|(_, v)| v.starts_with('='))
                .map(|(&k, _)| k)
                .collect();
            for k in keys {
                if let Some(raw) = ex.raw_cells.get(&k).cloned() {
                    let updated = rewrite_moved_refs_in_formula(&raw, &sh_lo, moves);
                    if updated != raw {
                        ex.raw_cells.insert(k, updated);
                    }
                }
            }
        }
        for nr in &mut self.named_ranges {
            let updated = rewrite_moved_refs_in_formula(&nr.refers_to, "", moves);
            if updated != nr.refers_to {
                nr.refers_to = updated;
            }
        }
        for nr in &mut self.pkg_defined_names {
            let scope_lo = nr
                .scope_sheet
                .and_then(|idx| self.sheets_order.get(idx))
                .map(|s| s.to_lowercase())
                .unwrap_or_default();
            let updated = rewrite_moved_refs_in_formula(&nr.refers_to, &scope_lo, moves);
            if updated != nr.refers_to {
                nr.refers_to = updated;
            }
        }
    }
}

fn rewrite_moved_refs_in_formula(
    formula: &str,
    formula_sheet_lo: &str,
    moves: &BTreeMap<(String, u32, u32), (String, u32, u32)>,
) -> String {
    let bytes = formula.as_bytes();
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

        let mut ref_start = i;
        let mut prefix_len = 0usize;
        let mut ref_sheet_lo = formula_sheet_lo.to_owned();
        let mut has_prefix = false;

        if b == b'\'' {
            let mut j = i + 1;
            let mut clean = String::new();
            let mut closed = false;
            while j < bytes.len() {
                if bytes[j] == b'\'' {
                    if bytes.get(j + 1) == Some(&b'\'') {
                        clean.push('\'');
                        j += 2;
                        continue;
                    }
                    j += 1;
                    closed = true;
                    break;
                }
                let ch = formula[j..].chars().next().unwrap();
                clean.push(ch);
                j += ch.len_utf8();
            }
            if closed && bytes.get(j) == Some(&b'!') {
                ref_sheet_lo = clean.to_lowercase();
                prefix_len = (j + 1) - i;
                ref_start = j + 1;
                has_prefix = true;
            } else {
                out.push_str(&formula[i..j]);
                i = j;
                continue;
            }
        } else if let Some(excl) = formula[i..].find('!') {
            let cand = &formula[i..i + excl];
            let valid_unquoted = !cand.is_empty()
                && cand.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.');
            if valid_unquoted {
                ref_sheet_lo = cand.to_lowercase();
                prefix_len = excl + 1;
                ref_start = i + prefix_len;
                has_prefix = true;
            }
        }

        if let Some((r1, c1, ar1, ac1, len1)) = parse_single_ref(&formula[ref_start..]) {
            let prev_ok = if has_prefix || i == 0 {
                true
            } else {
                formula[..i]
                    .chars()
                    .next_back()
                    .is_none_or(|ch| !ch.is_alphanumeric() && ch != '_')
            };
            if prev_ok {
                let after1 = ref_start + len1;
                if bytes.get(after1) == Some(&b':')
                    && let Some((r2, c2, ar2, ac2, len2)) = parse_single_ref(&formula[after1 + 1..])
                {
                    let end_pos = after1 + 1 + len2;
                    let next_ok = formula[end_pos..]
                        .chars()
                        .next()
                        .is_none_or(|ch| !ch.is_alphanumeric() && ch != '_');
                    if next_ok {
                        let m1 = moves.get(&(ref_sheet_lo.clone(), r1, c1));
                        let m2 = moves.get(&(ref_sheet_lo.clone(), r2, c2));
                        if let (Some((dst_sh1, nr1, nc1)), Some((dst_sh2, nr2, nc2))) = (m1, m2)
                            && dst_sh1.eq_ignore_ascii_case(dst_sh2)
                        {
                            if dst_sh1.to_lowercase() != formula_sheet_lo {
                                out.push_str(&format_sheet_prefix(dst_sh1));
                            } else if has_prefix {
                                out.push_str(&formula[i..ref_start]);
                            }
                            out.push_str(&fmt_ref(*nr1, *nc1, ar1, ac1));
                            out.push(':');
                            out.push_str(&fmt_ref(*nr2, *nc2, ar2, ac2));
                            i = end_pos;
                            continue;
                        }
                        if has_prefix {
                            out.push_str(&formula[i..ref_start]);
                        }
                        out.push_str(&formula[ref_start..end_pos]);
                        i = end_pos;
                        continue;
                    }
                } else {
                    let next_ok = formula[after1..]
                        .chars()
                        .next()
                        .is_none_or(|ch| !ch.is_alphanumeric() && ch != '_' && ch != '(');
                    if next_ok
                        && let Some((dst_sh, nr, nc)) = moves.get(&(ref_sheet_lo.clone(), r1, c1))
                    {
                        if dst_sh.to_lowercase() != formula_sheet_lo {
                            out.push_str(&format_sheet_prefix(dst_sh));
                        } else if has_prefix {
                            out.push_str(&formula[i..ref_start]);
                        }
                        out.push_str(&fmt_ref(*nr, *nc, ar1, ac1));
                        i = after1;
                        continue;
                    }
                }
            }
        }

        if prefix_len > 0 {
            out.push_str(&formula[i..ref_start]);
            i = ref_start;
            continue;
        }
        let ch = formula[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn rewrite_deleted_sheet_refs_in_formula(formula: &str, target_lo: &str) -> String {
    let bytes = formula.as_bytes();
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
        let after_bang = if b == b'\'' {
            let mut j = i + 1;
            let mut raw = String::new();
            let mut closed = false;
            while j < bytes.len() {
                if bytes[j] == b'\'' {
                    if bytes.get(j + 1) == Some(&b'\'') {
                        raw.push('\'');
                        j += 2;
                        continue;
                    }
                    j += 1;
                    closed = true;
                    break;
                }
                let ch = formula[j..].chars().next().unwrap();
                raw.push(ch);
                j += ch.len_utf8();
            }
            if closed && bytes.get(j) == Some(&b'!') && raw.to_lowercase() == target_lo {
                j + 1
            } else {
                out.push_str(&formula[i..j]);
                i = j;
                continue;
            }
        } else {
            let ch = formula[i..].chars().next().unwrap();
            if ch.is_alphanumeric() || ch == '_' {
                let mut j = i;
                while let Some(c) = formula[j..].chars().next() {
                    if c.is_alphanumeric() || c == '_' || c == '.' {
                        j += c.len_utf8();
                    } else {
                        break;
                    }
                }
                let prev_ok = i == 0
                    || formula[..i]
                        .chars()
                        .next_back()
                        .is_none_or(|pc| !pc.is_alphanumeric() && pc != '_' && pc != ']');
                if bytes.get(j) == Some(&b'!')
                    && prev_ok
                    && formula[i..j].to_lowercase() == target_lo
                {
                    j + 1
                } else {
                    out.push_str(&formula[i..j]);
                    i = j;
                    continue;
                }
            } else {
                out.push(ch);
                i += ch.len_utf8();
                continue;
            }
        };
        out.push_str("#REF!");
        let mut k = after_bang;
        if let Some((_, _, _, _, len1)) = parse_single_ref(&formula[k..]) {
            k += len1;
            if bytes.get(k) == Some(&b':')
                && let Some((_, _, _, _, len2)) = parse_single_ref(&formula[k + 1..])
            {
                k += 1 + len2;
            }
        } else if formula[k..].starts_with("#REF!") {
            k += 5;
        }
        i = k;
    }
    out
}

fn rewrite_sheet_prefix_in_formula(formula: &str, old_lo: &str, new_prefix: &str) -> String {
    let bytes = formula.as_bytes();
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
        if b == b'\'' {
            let mut j = i + 1;
            let mut raw = String::new();
            let mut closed = false;
            while j < bytes.len() {
                if bytes[j] == b'\'' {
                    if bytes.get(j + 1) == Some(&b'\'') {
                        raw.push('\'');
                        j += 2;
                        continue;
                    }
                    j += 1;
                    closed = true;
                    break;
                }
                let ch = formula[j..].chars().next().unwrap();
                raw.push(ch);
                j += ch.len_utf8();
            }
            if closed && bytes.get(j) == Some(&b'!') && raw.to_lowercase() == old_lo {
                out.push_str(new_prefix);
                i = j + 1;
                continue;
            }
            out.push_str(&formula[i..j]);
            i = j;
            continue;
        }

        // Unquoted identifier followed by '!'
        let ch = formula[i..].chars().next().unwrap();
        if ch.is_alphanumeric() || ch == '_' {
            let mut j = i;
            while let Some(c) = formula[j..].chars().next() {
                if c.is_alphanumeric() || c == '_' || c == '.' {
                    j += c.len_utf8();
                } else {
                    break;
                }
            }
            if bytes.get(j) == Some(&b'!') {
                let prev_ok = i == 0
                    || formula[..i]
                        .chars()
                        .next_back()
                        .is_none_or(|pc| !pc.is_alphanumeric() && pc != '_' && pc != ']');
                let cand = &formula[i..j];
                if prev_ok && cand.to_lowercase() == old_lo {
                    out.push_str(new_prefix);
                    i = j + 1;
                    continue;
                }
            }
            out.push_str(&formula[i..j]);
            i = j;
            continue;
        }

        out.push(ch);
        i += ch.len_utf8();
    }
    out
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

        // Check for optional sheet prefix: Name! or 'Name'! (respecting quotes inside '...')
        let mut ref_start = i;
        let mut apply_here = is_same_sheet;
        let mut prefix_len = 0usize;
        if b == b'\'' {
            let mut j = i + 1;
            let mut clean = String::new();
            let mut closed = false;
            while j < bytes.len() {
                if bytes[j] == b'\'' {
                    if bytes.get(j + 1) == Some(&b'\'') {
                        clean.push('\'');
                        j += 2;
                        continue;
                    }
                    j += 1;
                    closed = true;
                    break;
                }
                let ch = formula[j..].chars().next().unwrap();
                clean.push(ch);
                j += ch.len_utf8();
            }
            if closed && bytes.get(j) == Some(&b'!') {
                apply_here = clean.to_lowercase() == target_lo;
                prefix_len = (j + 1) - i;
                ref_start = j + 1;
            } else {
                // Not a quoted sheet prefix; emit verbatim without treating inner `"` as string literal.
                out.push_str(&formula[i..j]);
                i = j;
                continue;
            }
        } else if let Some(excl) = formula[i..].find('!') {
            let cand = &formula[i..i + excl];
            let valid_unquoted = !cand.is_empty()
                && cand.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.');
            if valid_unquoted {
                apply_here = cand.to_lowercase() == target_lo;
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
                            if let Some((nr1, nc1, nr2, nc2)) = shift_range_bounds(r1, c1, r2, c2, is_row, at, delta) {
                                if prefix_len > 0 {
                                    out.push_str(&formula[i..ref_start]);
                                }
                                out.push_str(&fmt_ref(nr1, nc1, ar1, ac1));
                                out.push(':');
                                out.push_str(&fmt_ref(nr2, nc2, ar2, ac2));
                            } else {
                                out.push_str("#REF!");
                            }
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
                        if let Some((nr, nc)) = shift_single_coord(r1, c1, is_row, at, delta) {
                            if prefix_len > 0 {
                                out.push_str(&formula[i..ref_start]);
                            }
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

        if prefix_len > 0 {
            out.push_str(&formula[i..ref_start]);
            i = ref_start;
            continue;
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
            let nr = r.checked_add(delta as u32)?;
            (nr < MAX_EXCEL_ROWS).then_some((nr, c))
        } else if delta < 0 && r == at {
            None
        } else if delta < 0 && r > at {
            Some((r.saturating_sub((-delta) as u32), c))
        } else {
            Some((r, c))
        }
    } else if delta > 0 && c >= at {
        let nc = c.checked_add(delta as u32)?;
        (nc < MAX_EXCEL_COLS).then_some((r, nc))
    } else if delta < 0 && c == at {
        None
    } else if delta < 0 && c > at {
        Some((r, c.saturating_sub((-delta) as u32)))
    } else {
        Some((r, c))
    }
}

fn shift_range_bounds(r1: u32, c1: u32, r2: u32, c2: u32, is_row: bool, at: u32, delta: i64) -> Option<(u32, u32, u32, u32)> {
    if is_row {
        let lo = r1.min(r2);
        let hi = r1.max(r2);
        let (nlo, nhi) = if delta > 0 {
            let d = delta as u32;
            let max_r = MAX_EXCEL_ROWS - 1;
            if at <= lo {
                let nl = lo.checked_add(d)?;
                let nh = hi.checked_add(d)?;
                if nl > max_r || nh > max_r {
                    return None;
                }
                (nl, nh)
            } else if at <= hi {
                let nh = hi.checked_add(d)?;
                if nh > max_r {
                    return None;
                }
                (lo, nh)
            } else {
                (lo, hi)
            }
        } else {
            let d = (-delta) as u32;
            if at < lo {
                (lo.saturating_sub(d), hi.saturating_sub(d))
            } else if at <= hi {
                if lo == hi {
                    return None;
                }
                (lo, hi.saturating_sub(d).max(lo))
            } else {
                (lo, hi)
            }
        };
        Some((nlo, c1, nhi, c2))
    } else {
        let lo = c1.min(c2);
        let hi = c1.max(c2);
        let (nlo, nhi) = if delta > 0 {
            let d = delta as u32;
            let max_c = MAX_EXCEL_COLS - 1;
            if at <= lo {
                let nl = lo.checked_add(d)?;
                let nh = hi.checked_add(d)?;
                if nl > max_c || nh > max_c {
                    return None;
                }
                (nl, nh)
            } else if at <= hi {
                let nh = hi.checked_add(d)?;
                if nh > max_c {
                    return None;
                }
                (lo, nh)
            } else {
                (lo, hi)
            }
        } else {
            let d = (-delta) as u32;
            if at < lo {
                (lo.saturating_sub(d), hi.saturating_sub(d))
            } else if at <= hi {
                if lo == hi {
                    return None;
                }
                (lo, hi.saturating_sub(d).max(lo))
            } else {
                (lo, hi)
            }
        };
        Some((r1, nlo, r2, nhi))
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
