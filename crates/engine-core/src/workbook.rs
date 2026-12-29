#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use crate::address::{
    is_valid_sheet_name, parse_a1_ref, resolve_r1c1_ref, CellCoord, SheetRangeRef,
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

/// Root workbook model.
#[derive(Debug, Clone)]
pub struct Workbook {
    pub date_system: DateSystem,
    sheets: Vec<Sheet>,
    names: Vec<NamedRange>,
}

impl Workbook {
    pub fn new(date_system: DateSystem) -> Self {
        Self {
            date_system,
            sheets: Vec::new(),
            names: Vec::new(),
        }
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
