use super::*;

struct CalcCtx<'a> {
    state: &'a StudioState,
    sheet_idx: usize,
    current: Option<CellCoord>,
    fn_handler: CoreFunctions,
    name_stack: RefCell<Vec<String>>,
}

impl<'a> EvalContext for CalcCtx<'a> {
    fn active_sheet(&self) -> usize {
        self.sheet_idx
    }

    fn current_cell(&self) -> Option<CellCoord> {
        self.current
    }

    fn find_sheet(&self, name: &str) -> Option<usize> {
        self.state
            .sheets_order
            .iter()
            .position(|s| s.eq_ignore_ascii_case(name.trim_matches('\'')))
    }

    fn is_xlsx_formula(&self) -> bool {
        self.state.strict_xlsx_functions
    }

    fn resolve_structured_ref(
        &self,
        table: Option<&str>,
        specifier: &str,
    ) -> Option<(usize, CellRange1)> {
        self.state
            .resolve_structured_table_ref(self.sheet_idx, table, specifier, self.current)
    }

    fn resolve_name(&self, name: &str, sheet: usize) -> Option<CellValue> {
        let wanted = name.trim().to_lowercase();
        if self
            .name_stack
            .borrow()
            .iter()
            .any(|n| n == &wanted)
        {
            return None;
        }
        let refers_to = self
            .state
            .pkg_defined_names
            .iter()
            .find(|nr| {
                let name_ok = nr.name.trim().to_lowercase() == wanted;
                let scope_ok = match nr.scope_sheet {
                    None => true,
                    Some(idx) => idx == sheet || idx == self.sheet_idx,
                };
                name_ok && scope_ok
            })
            .map(|nr| nr.refers_to.clone())
            .or_else(|| {
                self.state
                    .named_ranges
                    .iter()
                    .find(|nr| nr.name.trim().to_lowercase() == wanted)
                    .map(|nr| nr.refers_to.clone())
            })?;
        self.name_stack.borrow_mut().push(wanted);
        let result = self.eval_name_refers_to(&refers_to, sheet);
        self.name_stack.borrow_mut().pop();
        Some(result)
    }

    fn get_cell(&self, sheet: usize, coord: CellCoord) -> CellValue {
        let Some(sheet_name) = self.state.sheets_order.get(sheet) else {
            return CellValue::Empty;
        };
        let r0 = coord.row0().get();
        let c0 = coord.col0().get();
        if let Some(cached) = self
            .state
            .calc_cache
            .get(sheet_name)
            .and_then(|m| m.get(&(r0, c0)))
        {
            return cached.clone();
        }
        if let Some(raw) = self
            .state
            .extras
            .get(sheet_name)
            .and_then(|e| e.raw_cells.get(&(r0, c0)))
        {
            if !raw.starts_with('=') {
                return parse_raw_to_cell_value(raw);
            }
        }
        CellValue::Empty
    }

    fn is_date_1904(&self) -> bool {
        self.state.pkg_date_system == DateSystem::Date1904
    }

    fn call_function(&self, name: &str, args: &[CellValue]) -> Option<CellValue> {
        self.fn_handler
            .call_with_date_system(name, args, self.is_date_1904())
    }

    fn populated_cells_in_range(
        &self,
        sheet: usize,
        range: CellRange1,
    ) -> Option<Vec<(CellCoord, CellValue)>> {
        let sheet_name = self.state.sheets_order.get(sheet)?;
        let (r0_min, r0_max) = range.row_bounds_0_inclusive();
        let (c0_min, c0_max) = range.col_bounds_0_inclusive();
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        if let Some(cache) = self.state.calc_cache.get(sheet_name) {
            for (&(r0, c0), val) in cache {
                if r0 >= r0_min.get()
                    && r0 <= r0_max.get()
                    && c0 >= c0_min.get()
                    && c0 <= c0_max.get()
                {
                    if let (Ok(rr), Ok(cc)) = (Row0::new(r0), Col0::new(c0)) {
                        if let Ok(coord) = CellCoord::from_zero_based(rr, cc) {
                            seen.insert((r0, c0));
                            out.push((coord, val.clone()));
                        }
                    }
                }
            }
        }
        if let Some(ex) = self.state.extras.get(sheet_name) {
            for (&(r0, c0), raw) in &ex.raw_cells {
                if seen.contains(&(r0, c0)) || raw.starts_with('=') {
                    continue;
                }
                if r0 >= r0_min.get()
                    && r0 <= r0_max.get()
                    && c0 >= c0_min.get()
                    && c0 <= c0_max.get()
                {
                    if let (Ok(rr), Ok(cc)) = (Row0::new(r0), Col0::new(c0)) {
                        if let Ok(coord) = CellCoord::from_zero_based(rr, cc) {
                            out.push((coord, parse_raw_to_cell_value(raw)));
                        }
                    }
                }
            }
        }
        Some(out)
    }
}

impl<'a> CalcCtx<'a> {
    fn eval_name_refers_to(&self, refers_to: &str, _sheet: usize) -> CellValue {
        let mut all = Vec::new();
        for area in split_formula_areas(refers_to) {
            let a = area.trim().trim_start_matches('=');
            if a.is_empty() {
                continue;
            }
            let Ok(ast) = formula_parser::parse_formula(a) else {
                return CellValue::Error(CellError::Ref);
            };
            let v = calc_graph::eval_arg_expr(&ast, self);
            match v {
                CellValue::Error(e) => return CellValue::Error(e),
                CellValue::Array { rows, cols, values } => {
                    if rows == 0 || cols == 0 {
                        continue;
                    }
                    for item in values {
                        push_flattened_value(item, &mut all);
                    }
                }
                other => push_flattened_value(other, &mut all),
            }
        }
        match all.len() {
            0 => CellValue::Empty,
            1 => all.into_iter().next().unwrap(),
            n => CellValue::array(1, n, all).unwrap_or(CellValue::Error(CellError::Value)),
        }
    }
}

fn push_flattened_value(v: CellValue, out: &mut Vec<CellValue>) {
    match v {
        CellValue::Array { values, .. } => {
            for item in values {
                push_flattened_value(item, out);
            }
        }
        other => out.push(other),
    }
}

fn split_formula_areas(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut in_dq = false;
    let mut in_sq = false;
    for ch in s.chars() {
        if ch == '"' && !in_sq {
            in_dq = !in_dq;
            cur.push(ch);
            continue;
        }
        if ch == '\'' && !in_dq {
            in_sq = !in_sq;
            cur.push(ch);
            continue;
        }
        if !in_dq && !in_sq {
            match ch {
                '(' | '{' | '[' => depth += 1,
                ')' | '}' | ']' => depth -= 1,
                ',' if depth == 0 => {
                    out.push(std::mem::take(&mut cur));
                    continue;
                }
                _ => {}
            }
        }
        cur.push(ch);
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

impl StudioState {
    fn resolve_sheet_prefix_idx(
        &self,
        prefix: &Option<formula_parser::SheetPrefix>,
        active: usize,
    ) -> Option<usize> {
        match prefix {
            None => Some(active),
            Some(formula_parser::SheetPrefix::Single(name)) => self
                .sheets_order
                .iter()
                .position(|s| s.eq_ignore_ascii_case(name.trim_matches('\''))),
            Some(formula_parser::SheetPrefix::Range3D { .. }) => None,
        }
    }

    fn resolve_structured_table_ref(
        &self,
        active_sheet: usize,
        table: Option<&str>,
        specifier: &str,
        current: Option<CellCoord>,
    ) -> Option<(usize, CellRange1)> {
        let mut all_tables: Vec<TableDef> = Vec::new();
        for (si, name) in self.sheets_order.iter().enumerate() {
            if let Some(ex) = self.extras.get(name) {
                for t in &ex.pkg_tables {
                    let mut owned = t.clone();
                    owned.sheet = si;
                    all_tables.push(owned);
                }
            }
        }
        resolve_table_ref(&all_tables, active_sheet, table, specifier, current)
    }

    fn collect_ast_precedents(
        &self,
        expr: &formula_parser::Expr,
        active_sheet: usize,
        current: Option<CellCoord>,
        out: &mut BTreeSet<(usize, (u32, u32))>,
    ) {
        match expr {
            formula_parser::Expr::CellRef { sheet, cell } => {
                if let Some(si) = self.resolve_sheet_prefix_idx(sheet, active_sheet) {
                    out.insert((si, (cell.coord.row0().get(), cell.coord.col0().get())));
                }
            }
            formula_parser::Expr::StructuredRef { table, specifier } => {
                if let Some((si, range)) =
                    self.resolve_structured_table_ref(active_sheet, table.as_deref(), specifier, current)
                {
                    let (r0, r1) = range.row_bounds_0_inclusive();
                    let (c0, c1) = range.col_bounds_0_inclusive();
                    let cells = i64::from(range.row_count()) * i64::from(range.col_count());
                    if cells <= 50_000 {
                        for r in r0.get()..=r1.get() {
                            for c in c0.get()..=c1.get() {
                                out.insert((si, (r, c)));
                            }
                        }
                    } else {
                        out.insert((si, (r0.get(), c0.get())));
                        out.insert((si, (r1.get(), c1.get())));
                    }
                }
            }
            formula_parser::Expr::Binary { op, left, right } => {
                if matches!(op, formula_parser::BinaryOp::Range) {
                    if let (
                        formula_parser::Expr::CellRef {
                            sheet: ls,
                            cell: lc,
                        },
                        formula_parser::Expr::CellRef {
                            sheet: rs,
                            cell: rc,
                        },
                    ) = (left.as_ref(), right.as_ref())
                    {
                        if let Some(si) = self.resolve_sheet_prefix_idx(ls, active_sheet) {
                            let _ = rs;
                            let range = CellRange1::new(
                                lc.coord.row,
                                lc.coord.col,
                                rc.coord.row,
                                rc.coord.col,
                            );
                            self.insert_range_precedents(si, range, out);
                        }
                    } else if let (
                        formula_parser::Expr::Name {
                            sheet: ls,
                            name: ln,
                        },
                        formula_parser::Expr::Name { name: rn, .. },
                    ) = (left.as_ref(), right.as_ref())
                    {
                        if let (Some(lc), Some(rc)) = (
                            calc_graph::parse_whole_col_ref(ln),
                            calc_graph::parse_whole_col_ref(rn),
                        ) {
                            if let Some(si) = self.resolve_sheet_prefix_idx(ls, active_sheet) {
                                let range = CellRange1::new(Row1::MIN, lc, Row1::MAX, rc);
                                self.insert_range_precedents(si, range, out);
                            }
                        }
                    }
                } else {
                    self.collect_ast_precedents(left, active_sheet, current, out);
                    self.collect_ast_precedents(right, active_sheet, current, out);
                }
            }
            formula_parser::Expr::FuncCall { args, .. } => {
                for a in args {
                    self.collect_ast_precedents(a, active_sheet, current, out);
                }
            }
            formula_parser::Expr::Unary { expr, .. } => {
                self.collect_ast_precedents(expr, active_sheet, current, out);
            }
            formula_parser::Expr::Array(rows) => {
                for row in rows {
                    for expr in row {
                        self.collect_ast_precedents(expr, active_sheet, current, out);
                    }
                }
            }
            _ => {}
        }
    }

    fn collect_formula_precedents(
        &self,
        sheet_idx: usize,
        current: Option<CellCoord>,
        raw: &str,
    ) -> Vec<(usize, (u32, u32))> {
        let body = raw.trim().strip_prefix('=').unwrap_or(raw.trim());
        let mut out = BTreeSet::new();
        match formula_parser::parse_formula(body) {
            Ok(ast) => self.collect_ast_precedents(&ast, sheet_idx, current, &mut out),
            Err(_) => {
                for rc in extract_cell_refs(raw) {
                    out.insert((sheet_idx, rc));
                }
            }
        }
        out.into_iter().collect()
    }

    fn insert_range_precedents(
        &self,
        sheet_idx: usize,
        range: CellRange1,
        out: &mut BTreeSet<(usize, (u32, u32))>,
    ) {
        let (r0, r1) = range.row_bounds_0_inclusive();
        let (c0, c1) = range.col_bounds_0_inclusive();
        let cells = i64::from(range.row_count()) * i64::from(range.col_count());
        if cells <= 50_000 {
            for r in r0.get()..=r1.get() {
                for c in c0.get()..=c1.get() {
                    out.insert((sheet_idx, (r, c)));
                }
            }
        } else if let Some(sheet_name) = self.sheets_order.get(sheet_idx) {
            if let Some(ex) = self.extras.get(sheet_name) {
                for &(r, c) in ex.raw_cells.keys() {
                    if r >= r0.get() && r <= r1.get() && c >= c0.get() && c <= c1.get() {
                        out.insert((sheet_idx, (r, c)));
                    }
                }
            }
        }
    }

    fn eval_ordered_nodes(
        &mut self,
        ordered: &[(usize, (u32, u32))],
        formula_nodes: &BTreeMap<(usize, (u32, u32)), String>,
        timings: &mut BTreeMap<String, BTreeMap<(u32, u32), u64>>,
    ) -> (bool, bool) {
        let mut changed = false;
        let mut spilled = false;
        for &(s_idx, rc) in ordered {
            let Some(raw) = formula_nodes.get(&(s_idx, rc)) else {
                continue;
            };
            let raw = raw.clone();
            let t0 = Instant::now();
            let cur_coord = Row0::new(rc.0)
                .ok()
                .zip(Col0::new(rc.1).ok())
                .and_then(|(r, c)| CellCoord::from_zero_based(r, c).ok());
            let val = self.eval_formula_in_sheet_at(s_idx, cur_coord, &raw);
            let us = t0.elapsed().as_micros() as u64;
            let sheet_name = self
                .sheets_order
                .get(s_idx)
                .cloned()
                .unwrap_or_default();
            timings
                .entry(sheet_name.clone())
                .or_default()
                .insert(rc, us.max(1));
            let prev = self
                .calc_cache
                .get(&sheet_name)
                .and_then(|m| m.get(&rc))
                .cloned();
            if let CellValue::Array { rows, cols, values } = val {
                if self.apply_spill_anchor(&sheet_name, rc, rows, cols, values) {
                    changed = true;
                    spilled = true;
                }
            } else {
                if self.clear_spill_origin(&sheet_name, rc) {
                    changed = true;
                    spilled = true;
                }
                if prev.as_ref() != Some(&val) {
                    changed = true;
                    self.calc_cache
                        .entry(sheet_name)
                        .or_default()
                        .insert(rc, val);
                }
            }
        }
        (changed, spilled)
    }

    fn formula_needs_fixpoint(raw: &str) -> bool {
        let body = raw.trim().strip_prefix('=').unwrap_or(raw.trim());
        let Ok(ast) = formula_parser::parse_formula(body) else {
            return true;
        };
        let mut stack = vec![&ast];
        while let Some(node) = stack.pop() {
            match node {
                formula_parser::Expr::Name { .. } => return true,
                formula_parser::Expr::CellRef {
                    sheet: Some(formula_parser::SheetPrefix::Range3D { .. }),
                    ..
                } => return true,
                formula_parser::Expr::FuncCall { name, args } => {
                    let up = name.to_ascii_uppercase();
                    if matches!(up.as_str(), "INDIRECT" | "OFFSET") {
                        return true;
                    }
                    for a in args {
                        stack.push(a);
                    }
                }
                formula_parser::Expr::Unary { expr, .. } => stack.push(expr),
                formula_parser::Expr::Binary { left, right, .. } => {
                    stack.push(left);
                    stack.push(right);
                }
                formula_parser::Expr::Array(rows) => {
                    for row in rows {
                        for e in row {
                            stack.push(e);
                        }
                    }
                }
                _ => {}
            }
        }
        false
    }

    pub fn recalc_all(&mut self) {
        // Seed non-formula values into cache first
        let mut next_cache: BTreeMap<String, BTreeMap<(u32, u32), CellValue>> = BTreeMap::new();
        for name in &self.sheets_order {
            let mut m = BTreeMap::new();
            if let Some(ex) = self.extras.get(name) {
                for (&rc, raw) in &ex.raw_cells {
                    if !raw.starts_with('=') {
                        m.insert(rc, parse_raw_to_cell_value(raw));
                    }
                }
            }
            next_cache.insert(name.clone(), m);
        }
        self.calc_cache = next_cache;
        self.spill_origins.clear();

        let active_t0 = Instant::now();
        let mut timings: BTreeMap<String, BTreeMap<(u32, u32), u64>> = BTreeMap::new();
        let mut formula_nodes: BTreeMap<(usize, (u32, u32)), String> = BTreeMap::new();
        for (s_idx, name) in self.sheets_order.iter().enumerate() {
            if let Some(ex) = self.extras.get(name) {
                for (&rc, raw) in &ex.raw_cells {
                    if raw.starts_with('=') {
                        formula_nodes.insert((s_idx, rc), raw.clone());
                    }
                }
            }
        }

        // Build the dependency graph over formula cells to detect circular references.
        let mut prec_map: BTreeMap<(usize, (u32, u32)), Vec<(usize, (u32, u32))>> =
            BTreeMap::new();
        let mut dependents_map: BTreeMap<(usize, (u32, u32)), Vec<(usize, (u32, u32))>> =
            BTreeMap::new();
        for (&node, raw) in &formula_nodes {
            let cur_coord = Row0::new(node.1 .0)
                .ok()
                .zip(Col0::new(node.1 .1).ok())
                .and_then(|(r, c)| CellCoord::from_zero_based(r, c).ok());
            let ps: Vec<(usize, (u32, u32))> = self
                .collect_formula_precedents(node.0, cur_coord, raw)
                .into_iter()
                .filter(|p| formula_nodes.contains_key(p))
                .collect();
            for &p in &ps {
                dependents_map.entry(p).or_default().push(node);
            }
            prec_map.insert(node, ps);
        }
        // 1) Kahn peel nodes whose formula dependencies are all resolved. Nodes left
        // over are circular cells or cells downstream of circular cells.
        let mut remaining_deps: BTreeMap<(usize, (u32, u32)), usize> = BTreeMap::new();
        for (&node, ps) in &prec_map {
            remaining_deps.insert(node, ps.len());
        }
        let mut ready: Vec<(usize, (u32, u32))> = remaining_deps
            .iter()
            .filter_map(|(&node, &d)| if d == 0 { Some(node) } else { None })
            .collect();
        let mut resolved: BTreeSet<(usize, (u32, u32))> = BTreeSet::new();
        let mut topo_order: Vec<(usize, (u32, u32))> = Vec::with_capacity(formula_nodes.len());
        while let Some(node) = ready.pop() {
            if !resolved.insert(node) {
                continue;
            }
            topo_order.push(node);
            if let Some(deps) = dependents_map.get(&node) {
                for &dep in deps {
                    if let Some(d) = remaining_deps.get_mut(&dep) {
                        if *d > 0 {
                            *d -= 1;
                            if *d == 0 {
                                ready.push(dep);
                            }
                        }
                    }
                }
            }
        }
        let unresolved: BTreeSet<(usize, (u32, u32))> = formula_nodes
            .keys()
            .copied()
            .filter(|n| !resolved.contains(n))
            .collect();
        // 2) Reverse-peel nodes with no unresolved dependents to isolate actual cycle members.
        let mut unresolved_dependents: BTreeMap<(usize, (u32, u32)), usize> =
            unresolved.iter().map(|&n| (n, 0usize)).collect();
        for &node in &unresolved {
            if let Some(deps) = dependents_map.get(&node) {
                for &dep in deps {
                    if unresolved.contains(&dep) {
                        if let Some(c) = unresolved_dependents.get_mut(&node) {
                            *c += 1;
                        }
                    }
                }
            }
        }
        let mut peel: Vec<(usize, (u32, u32))> = unresolved_dependents
            .iter()
            .filter_map(|(&n, &c)| if c == 0 { Some(n) } else { None })
            .collect();
        let mut non_cycle: BTreeSet<(usize, (u32, u32))> = BTreeSet::new();
        let mut cycle_deps_order: Vec<(usize, (u32, u32))> = Vec::new();
        while let Some(node) = peel.pop() {
            if !non_cycle.insert(node) {
                continue;
            }
            cycle_deps_order.push(node);
            if let Some(ps) = prec_map.get(&node) {
                for &p in ps {
                    if unresolved.contains(&p) && !non_cycle.contains(&p) {
                        if let Some(c) = unresolved_dependents.get_mut(&p) {
                            if *c > 0 {
                                *c -= 1;
                                if *c == 0 {
                                    peel.push(p);
                                }
                            }
                        }
                    }
                }
            }
        }
        cycle_deps_order.reverse();
        let cycle_nodes: BTreeSet<(usize, (u32, u32))> = unresolved
            .iter()
            .copied()
            .filter(|n| !non_cycle.contains(n))
            .collect();
        self.cycle_nodes = cycle_nodes.clone();

        let has_dynamic_refs = formula_nodes
            .values()
            .any(|raw| Self::formula_needs_fixpoint(raw));

        if !cycle_nodes.is_empty() && self.settings.iterative {
            // Initialize circular cells to empty text (matching empty cached values)
            for &(s_idx, rc) in &cycle_nodes {
                if let Some(name) = self.sheets_order.get(s_idx) {
                    self.calc_cache
                        .entry(name.clone())
                        .or_default()
                        .insert(rc, CellValue::Text(String::new()));
                }
            }
            let (_, mut spilled) = self.eval_ordered_nodes(&topo_order, &formula_nodes, &mut timings);
            if has_dynamic_refs || spilled {
                for _ in 0..8 {
                    let (changed, sp) = self.eval_ordered_nodes(&topo_order, &formula_nodes, &mut timings);
                    spilled |= sp;
                    if !changed {
                        break;
                    }
                }
            }
            let cycle_list: Vec<(usize, (u32, u32))> = cycle_nodes.iter().copied().collect();
            let iter_count = self.settings.max_iter.max(1) as usize;
            for iter in 0..iter_count {
                let mut max_delta = 0.0_f64;
                for _pass in 0..2 {
                    for &(s_idx, rc) in &cycle_list {
                        let Some(raw) = formula_nodes.get(&(s_idx, rc)).cloned() else {
                            continue;
                        };
                        let sheet_name = self
                            .sheets_order
                            .get(s_idx)
                            .cloned()
                            .unwrap_or_default();
                        let old = self
                            .calc_cache
                            .get(&sheet_name)
                            .and_then(|m| m.get(&rc))
                            .cloned()
                            .unwrap_or(CellValue::Empty);
                        let t0 = Instant::now();
                        let cur_coord = Row0::new(rc.0)
                            .ok()
                            .zip(Col0::new(rc.1).ok())
                            .and_then(|(r, c)| CellCoord::from_zero_based(r, c).ok());
                        let val = self.eval_formula_in_sheet_at(s_idx, cur_coord, &raw);
                        let us = t0.elapsed().as_micros() as u64;
                        timings
                            .entry(sheet_name.clone())
                            .or_default()
                            .insert(rc, us.max(1));
                        match (&old, &val) {
                            (CellValue::Number(o), CellValue::Number(n)) => {
                                max_delta = max_delta.max((n - o).abs());
                            }
                            (_, CellValue::Number(n)) => {
                                max_delta = max_delta.max(n.abs());
                            }
                            _ => {}
                        }
                        if old != val {
                            self.calc_cache
                                .entry(sheet_name)
                                .or_default()
                                .insert(rc, val);
                        }
                    }
                }
                if iter >= 1 && max_delta <= self.settings.max_change {
                    break;
                }
            }
            self.eval_ordered_nodes(&cycle_deps_order, &formula_nodes, &mut timings);
            if has_dynamic_refs || spilled {
                for _ in 0..8 {
                    let (changed, _) = self.eval_ordered_nodes(&topo_order, &formula_nodes, &mut timings);
                    if !changed {
                        break;
                    }
                }
            }
        } else if !cycle_nodes.is_empty() {
            for &(s_idx, rc) in cycle_nodes.iter().chain(cycle_deps_order.iter()) {
                if let Some(name) = self.sheets_order.get(s_idx) {
                    self.calc_cache
                        .entry(name.clone())
                        .or_default()
                        .insert(rc, CellValue::Text(String::new()));
                }
            }
            let (_, spilled) = self.eval_ordered_nodes(&topo_order, &formula_nodes, &mut timings);
            if has_dynamic_refs || spilled {
                for _ in 0..8 {
                    let (changed, _) = self.eval_ordered_nodes(&topo_order, &formula_nodes, &mut timings);
                    if !changed {
                        break;
                    }
                }
            }
        } else {
            let (_, spilled) = self.eval_ordered_nodes(&topo_order, &formula_nodes, &mut timings);
            if has_dynamic_refs || spilled {
                for _ in 0..8 {
                    let (changed, _) = self.eval_ordered_nodes(&topo_order, &formula_nodes, &mut timings);
                    if !changed {
                        break;
                    }
                }
            }
        }

        for name in &self.sheets_order {
            if let Some(ex) = self.extras.get(name) {
                let tm = timings.entry(name.clone()).or_default();
                for (&rc, raw) in &ex.raw_cells {
                    if raw.starts_with('=') {
                        tm.entry(rc).or_insert(1);
                    }
                }
            }
        }
        self.active_eval_ms = (active_t0.elapsed().as_secs_f64() * 1000.0).max(0.01);
        for (name, tm) in timings {
            if let Some(ex) = self.extras.get_mut(&name) {
                ex.eval_us = tm;
            }
        }
    }

    fn clear_spill_origin(&mut self, sheet_name: &str, rc: (u32, u32)) -> bool {
        let children: Vec<(u32, u32)> = self
            .spill_origins
            .get(sheet_name)
            .map(|m| {
                m.iter()
                    .filter(|(_, o)| **o == rc)
                    .map(|(k, _)| *k)
                    .collect()
            })
            .unwrap_or_default();
        if children.is_empty() {
            return false;
        }
        let mut changed = false;
        let raw_cells = self
            .extras
            .get(sheet_name)
            .map(|e| &e.raw_cells);
        if let Some(cache) = self.calc_cache.get_mut(sheet_name) {
            for child in &children {
                if raw_cells.map(|r| !r.contains_key(child)).unwrap_or(true)
                    && cache.remove(child).is_some()
                {
                    changed = true;
                }
            }
        }
        if let Some(m) = self.spill_origins.get_mut(sheet_name) {
            m.retain(|_, o| *o != rc);
        }
        if self
            .spill_origins
            .get(sheet_name)
            .map(|m| m.is_empty())
            .unwrap_or(false)
        {
            self.spill_origins.remove(sheet_name);
        }
        changed
    }

    fn apply_spill_anchor(
        &mut self,
        sheet_name: &str,
        rc: (u32, u32),
        rows: usize,
        cols: usize,
        values: Vec<CellValue>,
    ) -> bool {
        let mut changed = self.clear_spill_origin(sheet_name, rc);
        if rows == 0 || cols == 0 || values.is_empty() {
            let cache = self.calc_cache.entry(sheet_name.to_owned()).or_default();
            if cache.insert(rc, CellValue::Error(CellError::Calc))
                != Some(CellValue::Error(CellError::Calc))
            {
                changed = true;
            }
            return changed;
        }
        if rows == 1 && cols == 1 {
            let single = values.into_iter().next().unwrap_or(CellValue::Empty);
            let cache = self.calc_cache.entry(sheet_name.to_owned()).or_default();
            if cache.get(&rc) != Some(&single) {
                changed = true;
                cache.insert(rc, single);
            }
            return changed;
        }
        let raw_cells = self.extras.get(sheet_name).map(|e| e.raw_cells.clone()).unwrap_or_default();
        let mut blocked = false;
        'outer: for dr in 0..rows {
            for dc in 0..cols {
                if dr == 0 && dc == 0 {
                    continue;
                }
                let tr = rc.0.saturating_add(dr as u32);
                let tc = rc.1.saturating_add(dc as u32);
                let occupied_raw = raw_cells
                    .get(&(tr, tc))
                    .map(|s| !s.is_empty())
                    .unwrap_or(false);
                let other_owner = self
                    .spill_origins
                    .get(sheet_name)
                    .and_then(|m| m.get(&(tr, tc)))
                    .map(|o| *o != rc)
                    .unwrap_or(false);
                if occupied_raw || other_owner {
                    blocked = true;
                    break 'outer;
                }
            }
        }
        if blocked {
            let cache = self.calc_cache.entry(sheet_name.to_owned()).or_default();
            if cache.insert(rc, CellValue::Error(CellError::Spill))
                != Some(CellValue::Error(CellError::Spill))
            {
                changed = true;
            }
            return changed;
        }
        let mut new_children: Vec<((u32, u32), CellValue)> = Vec::new();
        {
            let cache = self.calc_cache.entry(sheet_name.to_owned()).or_default();
            let anchor_val = values.first().cloned().unwrap_or(CellValue::Empty);
            if cache.get(&rc) != Some(&anchor_val) {
                changed = true;
                cache.insert(rc, anchor_val);
            }
            for dr in 0..rows {
                for dc in 0..cols {
                    if dr == 0 && dc == 0 {
                        continue;
                    }
                    let tr = rc.0.saturating_add(dr as u32);
                    let tc = rc.1.saturating_add(dc as u32);
                    let v = values
                        .get(dr * cols + dc)
                        .cloned()
                        .unwrap_or(CellValue::Empty);
                    if cache.get(&(tr, tc)) != Some(&v) {
                        changed = true;
                        cache.insert((tr, tc), v.clone());
                    }
                    new_children.push(((tr, tc), v));
                }
            }
        }
        let origins = self.spill_origins.entry(sheet_name.to_owned()).or_default();
        for (child, _) in new_children {
            origins.insert(child, rc);
        }
        changed
    }

    #[allow(dead_code)]
    fn expand_spills(&mut self) -> bool {
        let mut changed = false;
        let mut new_origins: BTreeMap<String, BTreeMap<(u32, u32), (u32, u32)>> = BTreeMap::new();
        for name in &self.sheets_order.clone() {
            let arrays: Vec<((u32, u32), usize, usize, Vec<CellValue>)> = self
                .calc_cache
                .get(name)
                .map(|m| {
                    m.iter()
                        .filter_map(|(&rc, v)| match v {
                            CellValue::Array { rows, cols, values } => {
                                Some((rc, *rows, *cols, values.clone()))
                            }
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default();

            if arrays.is_empty() {
                if let Some(prev) = self.spill_origins.get(name) {
                    if !prev.is_empty() {
                        // Clean up any stale spilled values that aren't backed by raw_cells
                        if let Some(ex) = self.extras.get(name) {
                            if let Some(cache) = self.calc_cache.get_mut(name) {
                                for &child_rc in prev.keys() {
                                    if !ex.raw_cells.contains_key(&child_rc) {
                                        cache.remove(&child_rc);
                                    }
                                }
                            }
                        }
                        changed = true;
                    }
                }
                continue;
            }

            let mut sheet_spills: BTreeMap<(u32, u32), (u32, u32)> = BTreeMap::new();
            let raw_cells = self.extras.get(name).map(|e| &e.raw_cells);
            let cache = self.calc_cache.entry(name.clone()).or_default();

            // Clear stale previous spill children not backed by raw_cells
            if let Some(prev) = self.spill_origins.get(name) {
                for &child_rc in prev.keys() {
                    if raw_cells.map(|r| !r.contains_key(&child_rc)).unwrap_or(true) {
                        cache.remove(&child_rc);
                    }
                }
            }

            for ((r0, c0), rows, cols, values) in arrays {
                if rows == 0 || cols == 0 || values.is_empty() {
                    if cache.insert((r0, c0), CellValue::Error(CellError::Calc))
                        != Some(CellValue::Error(CellError::Calc))
                    {
                        changed = true;
                    }
                    continue;
                }
                if rows == 1 && cols == 1 {
                    let single = values.into_iter().next().unwrap_or(CellValue::Empty);
                    cache.insert((r0, c0), single);
                    continue;
                }
                let mut blocked = false;
                for dr in 0..rows {
                    for dc in 0..cols {
                        if dr == 0 && dc == 0 {
                            continue;
                        }
                        let tr = r0.saturating_add(dr as u32);
                        let tc = c0.saturating_add(dc as u32);
                        let occupied_raw = raw_cells
                            .and_then(|rc| rc.get(&(tr, tc)))
                            .map(|s| !s.is_empty())
                            .unwrap_or(false);
                        if occupied_raw || sheet_spills.contains_key(&(tr, tc)) {
                            blocked = true;
                            break;
                        }
                    }
                    if blocked {
                        break;
                    }
                }
                if blocked {
                    if cache.insert((r0, c0), CellValue::Error(CellError::Spill))
                        != Some(CellValue::Error(CellError::Spill))
                    {
                        changed = true;
                    }
                } else {
                    let anchor_val = values.first().cloned().unwrap_or(CellValue::Empty);
                    cache.insert((r0, c0), anchor_val);
                    for dr in 0..rows {
                        for dc in 0..cols {
                            if dr == 0 && dc == 0 {
                                continue;
                            }
                            let tr = r0.saturating_add(dr as u32);
                            let tc = c0.saturating_add(dc as u32);
                            let v = values
                                .get(dr * cols + dc)
                                .cloned()
                                .unwrap_or(CellValue::Empty);
                            if cache.get(&(tr, tc)) != Some(&v) {
                                changed = true;
                            }
                            cache.insert((tr, tc), v);
                            sheet_spills.insert((tr, tc), (r0, c0));
                        }
                    }
                }
            }
            if !sheet_spills.is_empty() {
                new_origins.insert(name.clone(), sheet_spills);
            }
        }
        if new_origins != self.spill_origins {
            changed = true;
        }
        self.spill_origins = new_origins;
        changed
    }

    fn eval_subtotal_respecting_hidden(
        &self,
        sheet_idx: usize,
        current: Option<CellCoord>,
        formula: &str,
    ) -> Option<CellValue> {
        let up = formula.trim().to_ascii_uppercase();
        if !up.starts_with("=SUBTOTAL(") || !up.ends_with(')') {
            return None;
        }
        let inner = &formula.trim()[10..formula.trim().len() - 1];
        let (fn_num_s, rng_s) = inner.split_once(',')?;
        let fn_num = fn_num_s.trim().parse::<u32>().ok()?;
        let (target_sheet_idx, r0, c0, r1, c1) = if let Some(b) = parse_range(rng_s.trim()) {
            (sheet_idx, b.0, b.1, b.2, b.3)
        } else if let Ok(formula_parser::Expr::StructuredRef { table, specifier }) =
            formula_parser::parse_formula(rng_s.trim())
        {
            let (si, range) = self.resolve_structured_table_ref(
                sheet_idx,
                table.as_deref(),
                &specifier,
                current,
            )?;
            let (sr0, er0) = range.row_bounds_0_inclusive();
            let (sc0, ec0) = range.col_bounds_0_inclusive();
            (si, sr0.get(), sc0.get(), er0.get(), ec0.get())
        } else {
            return None;
        };
        let sheet_name = self.sheets_order.get(target_sheet_idx)?;
        let ex = self.extras.get(sheet_name)?;
        let cache = self.calc_cache.get(sheet_name)?;
        let skip_hidden = fn_num >= 100 || ex.filter_range.is_some();
        let base_fn = if fn_num >= 100 { fn_num - 100 } else { fn_num };
        let mut vals = Vec::new();
        for (&(r, c), v) in cache {
            if r < r0 || r > r1 || c < c0 || c > c1 {
                continue;
            }
            if skip_hidden && ex.hidden_rows.contains(&r) {
                continue;
            }
            if let CellValue::Number(n) = v {
                if n.is_finite() {
                    vals.push(*n);
                }
            }
        }
        let out = match base_fn {
            1 => if vals.is_empty() { 0.0 } else { vals.iter().sum::<f64>() / vals.len() as f64 },
            2 | 3 => vals.len() as f64,
            4 => vals.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            5 => vals.iter().copied().fold(f64::INFINITY, f64::min),
            9 => vals.iter().sum::<f64>(),
            _ => return None,
        };
        Some(if out.is_finite() { CellValue::Number(out) } else { CellValue::Number(0.0) })
    }

    pub(super) fn eval_formula_in_sheet(&self, sheet_idx: usize, formula: &str) -> CellValue {
        self.eval_formula_in_sheet_at(sheet_idx, None, formula)
    }

    pub(super) fn eval_formula_in_sheet_at(
        &self,
        sheet_idx: usize,
        current: Option<CellCoord>,
        formula: &str,
    ) -> CellValue {
        let stripped = formula.trim();
        let body = stripped.strip_prefix('=').unwrap_or(stripped);
        if let Some(sub) = self.eval_subtotal_respecting_hidden(sheet_idx, current, stripped) {
            return sub;
        }
        let ctx = CalcCtx {
            state: self,
            sheet_idx,
            current,
            fn_handler: CoreFunctions,
            name_stack: RefCell::new(Vec::new()),
        };
        let eval_sub = |sub: &str| self.eval_formula_in_sheet_at(sheet_idx, current, sub);
        if !self.strict_xlsx_functions {
            if let Some(special) = CoreFunctions.eval_special_formula(stripped, &eval_sub) {
                return special;
            }
        }
        let val = match formula_parser::parse_formula(body) {
            Ok(ast) => calc_graph::eval_expr(&ast, &ctx),
            Err(_) => CellValue::Error(CellError::Value),
        };
        if matches!(val, CellValue::Empty) {
            CellValue::Number(0.0)
        } else {
            val
        }
    }

    pub(super) fn format_display(&self, sheet: &str, rc: (u32, u32)) -> (String, String, bool, bool) {
        let raw = self
            .extras
            .get(sheet)
            .and_then(|e| e.raw_cells.get(&rc))
            .map(String::as_str)
            .unwrap_or("");
        let spill_origin = self
            .spill_origins
            .get(sheet)
            .and_then(|m| m.get(&rc))
            .copied();
        if raw.is_empty() && spill_origin.is_none() {
            return (String::new(), "empty".to_owned(), false, false);
        }
        let is_formula = raw.starts_with('=');
        if is_formula && self.settings.show_formulas {
            return (raw.to_owned(), "formula".to_owned(), true, false);
        }
        let val = self
            .calc_cache
            .get(sheet)
            .and_then(|m| m.get(&rc))
            .cloned()
            .unwrap_or_else(|| parse_raw_to_cell_value(raw));
        let meta = self
            .extras
            .get(sheet)
            .and_then(|e| e.meta.get(&rc).or_else(|| spill_origin.and_then(|o| e.meta.get(&o))));
        let fmt = meta.map(|m| m.num_fmt.as_str()).unwrap_or("general");
        let custom = meta.map(|m| m.custom_fmt.as_str()).unwrap_or("");
        let date1904 = self.pkg_date_system == DateSystem::Date1904;
        match val {
            CellValue::Empty => (String::new(), "empty".to_owned(), is_formula, false),
            CellValue::Number(n) => (
                crate::studio_helpers::format_number_value_with_date_system(n, fmt, custom, date1904),
                "number".to_owned(),
                is_formula,
                false,
            ),
            CellValue::Text(s) => (s, "text".to_owned(), is_formula, false),
            CellValue::Bool(b) => (if b { "TRUE" } else { "FALSE" }.to_owned(), "bool".to_owned(), is_formula, false),
            CellValue::Error(e) => (e.as_str().to_owned(), "error".to_owned(), is_formula, true),
            CellValue::Array { values, .. } => {
                let first = values.first().map(cell_value_to_string).unwrap_or_default();
                (first, "array".to_owned(), is_formula, false)
            }
            CellValue::Image(img) => (img.alt_text, "text".to_owned(), is_formula, false),
        }
    }

    pub(crate) fn detect_cycle_from(&self, sheet: &str, start: (u32, u32)) -> bool {
        let Some(ex) = self.extras.get(sheet) else {
            return false;
        };
        // Iterative 3-color DFS: 0/absent = unvisited, 1 = on recursion stack, 2 = done.
        let mut color: BTreeMap<(u32, u32), u8> = BTreeMap::new();
        let mut stack: Vec<((u32, u32), bool)> = vec![(start, false)];
        while let Some((cur, exiting)) = stack.pop() {
            if exiting {
                color.insert(cur, 2);
                continue;
            }
            let state = color.get(&cur).copied().unwrap_or(0);
            if state == 2 {
                continue;
            }
            color.insert(cur, 1);
            stack.push((cur, true));
            if let Some(raw) = ex.raw_cells.get(&cur) {
                if raw.starts_with('=') {
                    for dep in extract_cell_refs(raw) {
                        match color.get(&dep).copied().unwrap_or(0) {
                            1 => return true,
                            0 => stack.push((dep, false)),
                            _ => {}
                        }
                    }
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recalc_all_3000_row_chain_evaluates_in_topo_order() {
        let mut st = StudioState::new_demo();
        st.create_from_template("file.new_blank");
        let sh = st.active_sheet.clone();
        {
            let ex = st.extras.get_mut(&sh).unwrap();
            ex.raw_cells.clear();
            ex.raw_cells.insert((0, 0), "1".to_owned());
            for r in 1..3000u32 {
                ex.raw_cells.insert((r, 0), format!("=A{r}+1"));
            }
        }
        let t0 = Instant::now();
        st.recalc_all();
        let elapsed = t0.elapsed();
        assert_eq!(
            st.calc_cache.get(&sh).and_then(|m| m.get(&(2999, 0))),
            Some(&CellValue::Number(3000.0))
        );
        assert!(
            elapsed.as_secs() < 5,
            "3000-row chain took too long: {elapsed:?}"
        );
    }

    #[test]
    fn recalc_all_sum_whole_column_without_cache() {
        let mut st = StudioState::new_demo();
        st.create_from_template("file.new_blank");
        let sh = st.active_sheet.clone();
        {
            let ex = st.extras.get_mut(&sh).unwrap();
            ex.raw_cells.clear();
            ex.raw_cells.insert((0, 0), "10".to_owned());
            ex.raw_cells.insert((1, 0), "20".to_owned());
            ex.raw_cells.insert((2, 0), "=A1+A2".to_owned());
            ex.raw_cells.insert((0, 1), "=SUM(A:A)".to_owned());
        }
        st.recalc_all();
        assert_eq!(
            st.calc_cache.get(&sh).and_then(|m| m.get(&(0, 1))),
            Some(&CellValue::Number(60.0))
        );
    }
}
