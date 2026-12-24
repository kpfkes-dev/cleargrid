#![forbid(unsafe_code)]

//! Non-linear time-travel history: event-sourced `Command` DAG with lossless branching,
//! LCA checkout, named snapshots, cell blame, and JSON log export.

use std::collections::{BTreeMap, BTreeSet};

use crate::address::CellCoord;
use crate::workbook::{Command, Workbook};

/// Identifier for a node inside `CommandHistory`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HistoryNodeId(pub usize);

/// Single event-sourced node in the non-linear history tree.
#[derive(Debug, Clone)]
pub struct HistoryNode {
    pub id: HistoryNodeId,
    pub parent: Option<HistoryNodeId>,
    pub children: Vec<HistoryNodeId>,
    pub label: String,
    pub author: String,
    pub forward: Option<Command>,
    pub inverse: Option<Command>,
}

/// Non-linear event-sourced history tree over a `Workbook`.
/// Editing after an `undo` or `checkout` creates a sibling branch instead of discarding redo history.
#[derive(Debug, Clone)]
pub struct CommandHistory {
    nodes: Vec<HistoryNode>,
    head: HistoryNodeId,
    snapshots: BTreeMap<String, HistoryNodeId>,
}

impl Default for CommandHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandHistory {
    pub fn new() -> Self {
        let root = HistoryNode {
            id: HistoryNodeId(0),
            parent: None,
            children: Vec::new(),
            label: "root".to_owned(),
            author: "system".to_owned(),
            forward: None,
            inverse: None,
        };
        Self {
            nodes: vec![root],
            head: HistoryNodeId(0),
            snapshots: BTreeMap::new(),
        }
    }

    pub fn head(&self) -> HistoryNodeId {
        self.head
    }

    pub fn node(&self, id: HistoryNodeId) -> Option<&HistoryNode> {
        self.nodes.get(id.0)
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Applies `cmd` to `wb` and appends a new child node to `head`, preserving any existing sibling branches.
    pub fn commit(
        &mut self,
        wb: &mut Workbook,
        cmd: Command,
        label: impl Into<String>,
        author: impl Into<String>,
    ) -> Result<HistoryNodeId, String> {
        let forward = cmd.clone();
        let inverse = wb.apply_command(cmd)?;
        let id = HistoryNodeId(self.nodes.len());
        let parent = self.head;
        self.nodes.push(HistoryNode {
            id,
            parent: Some(parent),
            children: Vec::new(),
            label: label.into(),
            author: author.into(),
            forward: Some(forward),
            inverse: Some(inverse),
        });
        self.nodes[parent.0].children.push(id);
        self.head = id;
        Ok(id)
    }

    /// Steps back one node toward root by applying `head`'s inverse command.
    pub fn undo(&mut self, wb: &mut Workbook) -> Result<Option<HistoryNodeId>, String> {
        let Some(parent) = self.nodes[self.head.0].parent else {
            return Ok(None);
        };
        if let Some(inv) = self.nodes[self.head.0].inverse.clone() {
            wb.apply_command(inv)?;
        }
        self.head = parent;
        Ok(Some(parent))
    }

    /// Steps forward into the specified child branch index (`children[child_idx]`).
    pub fn redo(
        &mut self,
        wb: &mut Workbook,
        child_idx: usize,
    ) -> Result<Option<HistoryNodeId>, String> {
        let Some(&next) = self.nodes[self.head.0].children.get(child_idx) else {
            return Ok(None);
        };
        if let Some(fwd) = self.nodes[next.0].forward.clone() {
            wb.apply_command(fwd)?;
        }
        self.head = next;
        Ok(Some(next))
    }

    /// Steps forward into the most recently created child branch.
    pub fn redo_latest(&mut self, wb: &mut Workbook) -> Result<Option<HistoryNodeId>, String> {
        let len = self.nodes[self.head.0].children.len();
        if len == 0 {
            Ok(None)
        } else {
            self.redo(wb, len - 1)
        }
    }

    /// Jumps to ANY node in the history DAG by walking up to the LCA (applying inverses)
    /// and down to `target` (applying forwards). Returns the number of commands executed.
    pub fn checkout(
        &mut self,
        wb: &mut Workbook,
        target: HistoryNodeId,
    ) -> Result<usize, String> {
        if target.0 >= self.nodes.len() {
            return Err(format!("history node not found: {}", target.0));
        }
        if target == self.head {
            return Ok(0);
        }

        // Collect ancestor set of current head.
        let mut head_ancestors = BTreeSet::new();
        let mut cur = Some(self.head);
        while let Some(id) = cur {
            head_ancestors.insert(id);
            cur = self.nodes[id.0].parent;
        }

        // Walk up from target until finding the Lowest Common Ancestor.
        let mut down_path = Vec::new();
        let mut cur_t = target;
        let lca = loop {
            if head_ancestors.contains(&cur_t) {
                break cur_t;
            }
            down_path.push(cur_t);
            cur_t = self.nodes[cur_t.0]
                .parent
                .ok_or_else(|| "history DAG disconnected".to_owned())?;
        };
        down_path.reverse();

        let mut steps = 0usize;
        // Walk up from head to LCA, applying inverses.
        let mut cur_h = self.head;
        while cur_h != lca {
            if let Some(inv) = self.nodes[cur_h.0].inverse.clone() {
                wb.apply_command(inv)?;
                steps += 1;
            }
            cur_h = self.nodes[cur_h.0].parent.expect("lca is ancestor");
        }

        // Walk down from LCA to target, applying forwards.
        for id in down_path {
            if let Some(fwd) = self.nodes[id.0].forward.clone() {
                wb.apply_command(fwd)?;
                steps += 1;
            }
        }

        self.head = target;
        Ok(steps)
    }

    /// Assigns a named snapshot tag to a node in the history DAG.
    pub fn tag_snapshot(
        &mut self,
        name: impl Into<String>,
        node: HistoryNodeId,
    ) -> Result<(), String> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err("snapshot name cannot be empty".to_owned());
        }
        if node.0 >= self.nodes.len() {
            return Err(format!("history node not found: {}", node.0));
        }
        self.snapshots.insert(name, node);
        Ok(())
    }

    /// Jumps to a named snapshot tag via LCA checkout.
    pub fn checkout_snapshot(
        &mut self,
        wb: &mut Workbook,
        name: &str,
    ) -> Result<usize, String> {
        let &id = self
            .snapshots
            .get(name)
            .ok_or_else(|| format!("snapshot not found: {name}"))?;
        self.checkout(wb, id)
    }

    pub fn list_snapshots(&self) -> Vec<(String, HistoryNodeId)> {
        self.snapshots
            .iter()
            .map(|(k, &v)| (k.clone(), v))
            .collect()
    }

    /// Returns all nodes along the current branch path (newest first) that modified `(sheet, coord)`.
    pub fn blame_cell(&self, sheet: usize, coord: CellCoord) -> Vec<HistoryNodeId> {
        let mut hits = Vec::new();
        let mut cur = Some(self.head);
        while let Some(id) = cur {
            let node = &self.nodes[id.0];
            if let Some(cmd) = &node.forward {
                if command_touches_cell(cmd, sheet, coord) {
                    hits.push(id);
                }
            }
            cur = node.parent;
        }
        hits
    }

    /// Exports the history DAG topology, head pointer, and snapshots as compact JSON.
    pub fn export_log_json(&self) -> String {
        let nodes_json = self
            .nodes
            .iter()
            .map(|n| {
                let parent = match n.parent {
                    Some(p) => p.0.to_string(),
                    None => "null".to_owned(),
                };
                let children = n
                    .children
                    .iter()
                    .map(|c| c.0.to_string())
                    .collect::<Vec<_>>()
                    .join(",");
                format!(
                    "{{\"id\":{},\"parent\":{parent},\"children\":[{children}],\"label\":\"{}\",\"author\":\"{}\"}}",
                    n.id.0,
                    json_escape(&n.label),
                    json_escape(&n.author)
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let snaps_json = self
            .snapshots
            .iter()
            .map(|(k, v)| format!("\"{}\":{}", json_escape(k), v.0))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "{{\"head\":{},\"nodes\":[{nodes_json}],\"snapshots\":{{{snaps_json}}}}}",
            self.head.0
        )
    }
}

fn command_touches_cell(cmd: &Command, sheet: usize, coord: CellCoord) -> bool {
    match cmd {
        Command::SetCell {
            sheet: s,
            coord: c,
            ..
        } => *s == sheet && *c == coord,
        Command::Batch(items) => items.iter().any(|c| command_touches_cell(c, sheet, coord)),
        _ => false,
    }
}

fn json_escape(val: &str) -> String {
    let mut esc = String::with_capacity(val.len());
    for c in val.chars() {
        match c {
            '\\' => esc.push_str("\\\\"),
            '"' => esc.push_str("\\\""),
            '\n' => esc.push_str("\\n"),
            '\r' => esc.push_str("\\r"),
            '\t' => esc.push_str("\\t"),
            c => esc.push(c),
        }
    }
    esc
}
