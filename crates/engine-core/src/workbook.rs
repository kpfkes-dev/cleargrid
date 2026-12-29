#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use crate::address::{
    is_valid_sheet_name, parse_a1_ref, resolve_r1c1_ref, CellCoord, CellRange1, Col0, Row0, Row1,
    SheetRangeRef,
};
use crate::error::CellError;
use crate::value::CellValue;

pub const TILE_ROWS: u32 = 64;
pub const TILE_COLS: u32 = 64;

/// Workbook date serial epoch configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DateSystem {
    /// Serial 1 = 1900-01-01, preserving legacy slot 60 = 1900-02-29.
    #[default]
    Date1900,
    /// Serial 0 = 1904-01-01.
    Date1904,
}

#[derive(Debug, Clone, PartialEq)]
struct Tile {
    cells: BTreeMap<(u8, u8), CellValue>,
}

impl Tile {
    fn new() -> Self {
        Self {
            cells: BTreeMap::new(),
        }
    }
}

/// Sparse tiled worksheet covering `1..=1_048_576` rows by `1..=16_384` columns.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub name: String,
    pub hidden: bool,
    tiles: BTreeMap<(u32, u32), Tile>,
}

impl Sheet {
    pub fn new(name: String) -> Self {
        Self {
            name,
            hidden: false,
            tiles: BTreeMap::new(),
        }
    }

    fn tile_key(coord: CellCoord) -> ((u32, u32), (u8, u8)) {
        let r0 = coord.row0().get();
        let c0 = coord.col0().get();
        (
            (r0 / TILE_ROWS, c0 / TILE_COLS),
            ((r0 % TILE_ROWS) as u8, (c0 % TILE_COLS) as u8),
        )
    }

    pub fn get(&self, coord: CellCoord) -> CellValue {
        let (tk, lk) = Self::tile_key(coord);
        self.tiles
            .get(&tk)
            .and_then(|t| t.cells.get(&lk))
            .cloned()
            .unwrap_or(CellValue::Empty)
    }

    /// Sets a cell value, dropping empty entries and empty tiles. Returns previous value.
    pub fn set(&mut self, coord: CellCoord, value: CellValue) -> CellValue {
        let (tk, lk) = Self::tile_key(coord);
        if value.is_empty() {
            if let Some(tile) = self.tiles.get_mut(&tk) {
                let prev = tile.cells.remove(&lk).unwrap_or(CellValue::Empty);
                if tile.cells.is_empty() {
                    self.tiles.remove(&tk);
                }
                return prev;
            }
            return CellValue::Empty;
        }
        let tile = self.tiles.entry(tk).or_insert_with(Tile::new);
        tile.cells.insert(lk, value).unwrap_or(CellValue::Empty)
    }

    pub fn tile_count(&self) -> usize {
        self.tiles.len()
    }

    /// Iterates all non-empty cells stored in this sheet.
    pub fn iter_cells(&self) -> Vec<(CellCoord, CellValue)> {
        let mut out = Vec::new();
        for (&(tr, tc), tile) in &self.tiles {
            for (&(lr, lc), val) in &tile.cells {
                let row = tr * TILE_ROWS + u32::from(lr) + 1;
                let col = tc * TILE_COLS + u32::from(lc) + 1;
                if let Ok(coord) = CellCoord::new(row, col) {
                    out.push((coord, val.clone()));
                }
            }
        }
        out
    }

    /// Iterates all non-empty cells stored in this sheet whose coordinates fall inside `range`.
    pub fn cells_in_range(&self, range: CellRange1) -> Vec<(CellCoord, CellValue)> {
        let n = range.normalized();
        let r0_min = n.start_row.to_zero_based().get();
        let r0_max = n.end_row.to_zero_based().get();
        let c0_min = n.start_col.to_zero_based().get();
        let c0_max = n.end_col.to_zero_based().get();
        let tr_min = r0_min / TILE_ROWS;
        let tr_max = r0_max / TILE_ROWS;
        let tc_min = c0_min / TILE_COLS;
        let tc_max = c0_max / TILE_COLS;
        let mut out = Vec::new();
        for (&(tr, tc), tile) in &self.tiles {
            if tr < tr_min || tr > tr_max || tc < tc_min || tc > tc_max {
                continue;
            }
            for (&(lr, lc), val) in &tile.cells {
                let r0 = tr * TILE_ROWS + u32::from(lr);
                let c0 = tc * TILE_COLS + u32::from(lc);
                if r0 >= r0_min && r0 <= r0_max && c0 >= c0_min && c0 <= c0_max {
                    if let Ok(coord) = CellCoord::new(r0 + 1, c0 + 1) {
                        out.push((coord, val.clone()));
                    }
                }
            }
        }
        out
    }
}

/// Workbook- or sheet-scoped named range definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedRange {
    pub name: String,
    pub scope_sheet: Option<usize>,
    pub refers_to: String,
}

impl NamedRange {
    pub fn workbook(name: impl Into<String>, refers_to: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            scope_sheet: None,
            refers_to: refers_to.into(),
        }
    }

    pub fn sheet(name: impl Into<String>, sheet_idx: usize, refers_to: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            scope_sheet: Some(sheet_idx),
            refers_to: refers_to.into(),
        }
    }
}

pub fn is_valid_defined_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 255 {
        return false;
    }
    let mut chars = name.chars();
    let first = match chars.next() {
        Some(c) => c,
        None => return false,
    };
    if !(first.is_ascii_alphabetic() || first == '_' || first == '\\') {
        return false;
    }
    if chars.any(|c| !(c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '\\')) {
        return false;
    }
    if name.eq_ignore_ascii_case("TRUE")
        || name.eq_ignore_ascii_case("FALSE")
        || name.eq_ignore_ascii_case("R")
        || name.eq_ignore_ascii_case("C")
        || name.eq_ignore_ascii_case("RC")
    {
        return false;
    }
    if parse_a1_ref(name).is_ok() {
        return false;
    }
    if let Ok(origin) = CellCoord::new(1, 1) {
        if resolve_r1c1_ref(name, origin).is_ok() {
            return false;
        }
    }
    true
}

/// Reversible event-sourced mutation command.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    SetCell {
        sheet: usize,
        coord: CellCoord,
        value: CellValue,
    },
    DefineName(NamedRange),
    RemoveName {
        name: String,
        scope_sheet: Option<usize>,
    },
    RenameSheet {
        sheet: usize,
        new_name: String,
    },
    Batch(Vec<Command>),
}

/// Structured table (`ListObject`) metadata parsed from OOXML `xl/tables/table*.xml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableDef {
    pub name: String,
    /// 0-based worksheet index owning this table.
    pub sheet: usize,
    /// Full 1-based inclusive table range (including headers and totals if present).
    pub range: CellRange1,
    /// Column header names ordered left-to-right across `range`.
    pub columns: Vec<String>,
    /// Number of header rows (`headerRowCount`, ECMA-376 default `1`).
    pub header_row_count: u32,
    /// Number of totals rows (`totalsRowCount`, ECMA-376 default `0`).
    pub totals_row_count: u32,
}

impl TableDef {
    /// Resolves a structured reference specifier (e.g. `[Amount]`, `[[#Totals],[Amount]]`,
    /// `[[#Headers],[Amount]]`, `[[#Data],[Col1]:[Col2]]`, `[@Amount]`) to a 1-based range.
    pub fn resolve_specifier(
        &self,
        specifier: &str,
        current_cell: Option<CellCoord>,
    ) -> Option<CellRange1> {
        let norm = self.range.normalized();
        let rr = norm.row_range_0_exclusive();
        let cr = norm.col_range_0_exclusive();
        let hdr_end = rr.start.checked_add(self.header_row_count)?.min(rr.end);
        let tot_start = rr.end.checked_sub(self.totals_row_count)?.max(hdr_end);

        let inner = strip_outer_brackets(specifier.trim())?;
        if inner.is_empty() {
            return None;
        }

        // Handle leading '@' shorthand: [@Column], [@[Column Name]], or [@]
        let (shorthand_this_row, body) = if let Some(rest) = inner.strip_prefix('@') {
            (true, rest.trim())
        } else {
            (false, inner)
        };

        let mut want_headers = false;
        let mut want_data = false;
        let mut want_totals = false;
        let mut want_this_row = shorthand_this_row;
        let mut col_span: Option<(usize, usize)> = None;

        if body.is_empty() && shorthand_this_row {
            // [@] -> entire current data row
        } else if body.starts_with('[') {
            for part in split_top_level_commas(body) {
                let p = part.trim();
                if let Some((left, right)) = split_top_level_colon(p) {
                    let l_name = unescape_table_ident(strip_outer_brackets(left.trim())?);
                    let r_name = unescape_table_ident(strip_outer_brackets(right.trim())?);
                    let li = self.find_column(&l_name)?;
                    let ri = self.find_column(&r_name)?;
                    let (lo, hi) = if li <= ri { (li, ri) } else { (ri, li) };
                    col_span = Some((lo, hi));
                } else {
                    let item = strip_outer_brackets(p)?;
                    if !apply_section_specifier(
                        item,
                        &mut want_headers,
                        &mut want_data,
                        &mut want_totals,
                        &mut want_this_row,
                    ) {
                        let c_name = unescape_table_ident(item);
                        let ci = self.find_column(&c_name)?;
                        col_span = Some((ci, ci));
                    }
                }
            }
        } else if !apply_section_specifier(
            body,
            &mut want_headers,
            &mut want_data,
            &mut want_totals,
            &mut want_this_row,
        ) {
            let c_name = unescape_table_ident(body);
            let ci = self.find_column(&c_name)?;
            col_span = Some((ci, ci));
        }

        let (start_row, end_row) = if want_this_row {
            if want_headers || want_data || want_totals {
                return None;
            }
            let cur = current_cell?;
            let r0 = cur.row0().get();
            if r0 < hdr_end || r0 >= tot_start {
                return None;
            }
            (cur.row, cur.row)
        } else {
            if !want_headers && !want_data && !want_totals {
                want_data = true;
            }
            let mut r_lo: Option<u32> = None;
            let mut r_hi_excl: Option<u32> = None;
            let mut include = |lo: u32, hi_excl: u32| -> bool {
                if lo >= hi_excl {
                    return false;
                }
                r_lo = Some(r_lo.map_or(lo, |cur| cur.min(lo)));
                r_hi_excl = Some(r_hi_excl.map_or(hi_excl, |cur| cur.max(hi_excl)));
                true
            };
            if want_headers && !include(rr.start, hdr_end) {
                return None;
            }
            if want_data && !include(hdr_end, tot_start) {
                return None;
            }
            if want_totals && !include(tot_start, rr.end) {
                return None;
            }
            let lo = r_lo?;
            let hi = r_hi_excl?;
            (Row0::new(lo).ok()?.to_one_based().ok()?, Row1::new(hi).ok()?)
        };

        let (start_col, end_col) = match col_span {
            Some((ci_lo, ci_hi)) => {
                let c0_lo = cr.start.checked_add(ci_lo as u32)?;
                let c0_hi = cr.start.checked_add(ci_hi as u32)?;
                if c0_hi >= cr.end {
                    return None;
                }
                (
                    Col0::new(c0_lo).ok()?.to_one_based().ok()?,
                    Col0::new(c0_hi).ok()?.to_one_based().ok()?,
                )
            }
            None => (norm.start_col, norm.end_col),
        };

        Some(CellRange1::new(start_row, start_col, end_row, end_col))
    }

    pub fn find_column(&self, name: &str) -> Option<usize> {
        let wanted = name.trim();
        self.columns
            .iter()
            .position(|c| c.trim().eq_ignore_ascii_case(wanted))
    }

    pub fn contains(&self, coord: CellCoord) -> bool {
        let n = self.range.normalized();
        coord.row >= n.start_row
            && coord.row <= n.end_row
            && coord.col >= n.start_col
            && coord.col <= n.end_col
    }
}

fn strip_outer_brackets(s: &str) -> Option<&str> {
    s.strip_prefix('[')?.strip_suffix(']')
}

fn apply_section_specifier(
    item: &str,
    want_headers: &mut bool,
    want_data: &mut bool,
    want_totals: &mut bool,
    want_this_row: &mut bool,
) -> bool {
    match item.trim().to_ascii_lowercase().as_str() {
        "#all" => {
            *want_headers = true;
            *want_data = true;
            *want_totals = true;
            true
        }
        "#headers" => {
            *want_headers = true;
            true
        }
        "#data" => {
            *want_data = true;
            true
        }
        "#totals" => {
            *want_totals = true;
            true
        }
        "#this row" => {
            *want_this_row = true;
            true
        }
        _ => false,
    }
}

fn unescape_table_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\'' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\'' if i + 1 < bytes.len() => i += 2,
            b'[' => {
                depth += 1;
                i += 1;
            }
            b']' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b',' if depth == 0 => {
                out.push(&s[start..i]);
                i += 1;
                start = i;
            }
            _ => i += 1,
        }
    }
    out.push(&s[start..]);
    out
}

fn split_top_level_colon(s: &str) -> Option<(&str, &str)> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\'' if i + 1 < bytes.len() => i += 2,
            b'[' => {
                depth += 1;
                i += 1;
            }
            b']' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b':' if depth == 0 => {
                return Some((&s[..i], &s[i + 1..]));
            }
            _ => i += 1,
        }
    }
    None
}

/// Resolves a structured reference against a slice of table definitions.
pub fn resolve_table_ref(
    tables: &[TableDef],
    active_sheet: usize,
    table_name: Option<&str>,
    specifier: &str,
    current_cell: Option<CellCoord>,
) -> Option<(usize, CellRange1)> {
    let table = match table_name {
        Some(name) => tables.iter().find(|t| t.name.eq_ignore_ascii_case(name))?,
        None => {
            let cur = current_cell?;
            tables
                .iter()
                .find(|t| t.sheet == active_sheet && t.contains(cur))?
        }
    };
    let range = table.resolve_specifier(specifier, current_cell)?;
    Some((table.sheet, range))
}

/// Root workbook model.
#[derive(Debug, Clone)]
pub struct Workbook {
    pub date_system: DateSystem,
    sheets: Vec<Sheet>,
    names: Vec<NamedRange>,
    tables: Vec<TableDef>,
}

impl Workbook {
    pub fn new(date_system: DateSystem) -> Self {
        Self {
            date_system,
            sheets: Vec::new(),
            names: Vec::new(),
            tables: Vec::new(),
        }
    }

    pub fn register_table(&mut self, table: TableDef) {
        if let Some(pos) = self
            .tables
            .iter()
            .position(|t| t.name.eq_ignore_ascii_case(&table.name))
        {
            self.tables[pos] = table;
        } else {
            self.tables.push(table);
        }
    }

    pub fn tables(&self) -> &[TableDef] {
        &self.tables
    }

    pub fn resolve_structured_ref(
        &self,
        active_sheet: usize,
        table: Option<&str>,
        specifier: &str,
        current_cell: Option<CellCoord>,
    ) -> Option<(usize, CellRange1)> {
        resolve_table_ref(&self.tables, active_sheet, table, specifier, current_cell)
    }

    pub fn add_sheet(&mut self, name: impl Into<String>) -> Result<usize, String> {
        let name = name.into();
        if !is_valid_sheet_name(&name) {
            return Err(format!("invalid sheet name: {name}"));
        }
        if self.find_sheet(&name).is_some() {
            return Err(format!("duplicate sheet name: {name}"));
        }
        let idx = self.sheets.len();
        self.sheets.push(Sheet::new(name));
        Ok(idx)
    }

    pub fn find_sheet(&self, name: &str) -> Option<usize> {
        self.sheets
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(name))
    }

    pub fn sheet(&self, idx: usize) -> Option<&Sheet> {
        self.sheets.get(idx)
    }

    pub fn sheet_mut(&mut self, idx: usize) -> Option<&mut Sheet> {
        self.sheets.get_mut(idx)
    }

    pub fn sheet_count(&self) -> usize {
        self.sheets.len()
    }

    /// Resolves a 3D sheet range inclusively in workbook tab order.
    pub fn resolve_3d_sheets(&self, span: &SheetRangeRef) -> Result<Vec<usize>, CellError> {
        let a = self.find_sheet(&span.start_sheet).ok_or(CellError::Ref)?;
        let b = self.find_sheet(&span.end_sheet).ok_or(CellError::Ref)?;
        let (start, end) = if a <= b { (a, b) } else { (b, a) };
        Ok((start..=end).collect())
    }

    pub fn define_name(&mut self, def: NamedRange) -> Result<Option<NamedRange>, String> {
        if !is_valid_defined_name(&def.name) {
            return Err(format!("invalid defined name: {}", def.name));
        }
        if let Some(pos) = self.names.iter().position(|n| {
            n.scope_sheet == def.scope_sheet && n.name.eq_ignore_ascii_case(&def.name)
        }) {
            let prev = std::mem::replace(&mut self.names[pos], def);
            return Ok(Some(prev));
        }
        self.names.push(def);
        Ok(None)
    }

    /// Resolves a named range from an active sheet (sheet scope shadows workbook scope).
    pub fn resolve_name(&self, name: &str, active_sheet: usize) -> Option<&NamedRange> {
        self.names
            .iter()
            .find(|n| n.scope_sheet == Some(active_sheet) && n.name.eq_ignore_ascii_case(name))
            .or_else(|| {
                self.names
                    .iter()
                    .find(|n| n.scope_sheet.is_none() && n.name.eq_ignore_ascii_case(name))
            })
    }

    /// Applies an event-sourced `Command` and returns its exact inverse command for Undo.
    pub fn apply_command(&mut self, cmd: Command) -> Result<Command, String> {
        match cmd {
            Command::SetCell {
                sheet,
                coord,
                value,
            } => {
                let s = self
                    .sheets
                    .get_mut(sheet)
                    .ok_or_else(|| format!("sheet index out of range: {sheet}"))?;
                let prev = s.set(coord, value);
                Ok(Command::SetCell {
                    sheet,
                    coord,
                    value: prev,
                })
            }
            Command::DefineName(def) => {
                let name = def.name.clone();
                let scope_sheet = def.scope_sheet;
                match self.define_name(def)? {
                    Some(prev) => Ok(Command::DefineName(prev)),
                    None => Ok(Command::RemoveName { name, scope_sheet }),
                }
            }
            Command::RemoveName { name, scope_sheet } => {
                let pos = self
                    .names
                    .iter()
                    .position(|n| {
                        n.scope_sheet == scope_sheet && n.name.eq_ignore_ascii_case(&name)
                    })
                    .ok_or_else(|| format!("defined name not found: {name}"))?;
                let prev = self.names.remove(pos);
                Ok(Command::DefineName(prev))
            }
            Command::RenameSheet { sheet, new_name } => {
                if !is_valid_sheet_name(&new_name) {
                    return Err(format!("invalid sheet name: {new_name}"));
                }
                if let Some(existing) = self.find_sheet(&new_name) {
                    if existing != sheet {
                        return Err(format!("duplicate sheet name: {new_name}"));
                    }
                }
                let s = self
                    .sheets
                    .get_mut(sheet)
                    .ok_or_else(|| format!("sheet index out of range: {sheet}"))?;
                let old_name = std::mem::replace(&mut s.name, new_name);
                Ok(Command::RenameSheet {
                    sheet,
                    new_name: old_name,
                })
            }
            Command::Batch(cmds) => {
                let mut inverses = Vec::with_capacity(cmds.len());
                for c in cmds {
                    inverses.push(self.apply_command(c)?);
                }
                inverses.reverse();
                Ok(Command::Batch(inverses))
            }
        }
    }
}
