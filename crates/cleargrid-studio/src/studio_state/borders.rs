use super::*;

impl StudioState {
    #[allow(dead_code)]
    fn apply_border_to_selection(&mut self, mode: &str) {
        self.apply_border_to_selection_styled(mode, "", "");
    }

    pub(super) fn apply_border_to_selection_styled(&mut self, mode: &str, line_style: &str, color: &str) {
        let (r0, c0, r1, c1) = self.selection_bounds();
        self.apply_border_to_bounds(r0, c0, r1, c1, mode, line_style, color);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_border_to_bounds(
        &mut self,
        r0: u32,
        c0: u32,
        r1: u32,
        c1: u32,
        mode: &str,
        line_style: &str,
        color: &str,
    ) {
        let clean_style = line_style.trim();
        let clean_color = normalize_border_color(color);
        let base_edge = |default_style: &str| -> BorderEdge {
            let st = if !clean_style.is_empty() && clean_style != "none" {
                clean_style
            } else {
                default_style
            };
            BorderEdge {
                style: st.to_owned(),
                color: clean_color.clone(),
            }
        };
        let area = u64::from(r1.saturating_sub(r0).saturating_add(1))
            .saturating_mul(u64::from(c1.saturating_sub(c0).saturating_add(1)));
        let ex = self.active_extra_mut();
        if mode == "none" {
            if area <= 100_000 {
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        if let Some(m) = ex.meta.get_mut(&(r, c)) {
                            m.border = "none".to_owned();
                        }
                    }
                }
                if r0 > 0 {
                    for c in c0..=c1 {
                        if let Some(m) = ex.meta.get_mut(&(r0 - 1, c)) {
                            let mut full = parse_border_full(&m.border);
                            if full.b.is_some() {
                                full.b = None;
                                m.border = format_border_full(&full);
                            }
                        }
                    }
                }
                if let Some(r_next) = r1.checked_add(1) {
                    for c in c0..=c1 {
                        if let Some(m) = ex.meta.get_mut(&(r_next, c)) {
                            let mut full = parse_border_full(&m.border);
                            if full.t.is_some() {
                                full.t = None;
                                m.border = format_border_full(&full);
                            }
                        }
                    }
                }
                if c0 > 0 {
                    for r in r0..=r1 {
                        if let Some(m) = ex.meta.get_mut(&(r, c0 - 1)) {
                            let mut full = parse_border_full(&m.border);
                            if full.r.is_some() {
                                full.r = None;
                                m.border = format_border_full(&full);
                            }
                        }
                    }
                }
                if let Some(c_next) = c1.checked_add(1) {
                    for r in r0..=r1 {
                        if let Some(m) = ex.meta.get_mut(&(r, c_next)) {
                            let mut full = parse_border_full(&m.border);
                            if full.l.is_some() {
                                full.l = None;
                                m.border = format_border_full(&full);
                            }
                        }
                    }
                }
            } else {
                let r_prev = r0.checked_sub(1);
                let r_next = r1.checked_add(1);
                let c_prev = c0.checked_sub(1);
                let c_next = c1.checked_add(1);
                for (&(r, c), m) in ex.meta.iter_mut() {
                    if r >= r0 && r <= r1 && c >= c0 && c <= c1 {
                        m.border = "none".to_owned();
                    } else if r_prev == Some(r) && c >= c0 && c <= c1 {
                        let mut full = parse_border_full(&m.border);
                        if full.b.is_some() {
                            full.b = None;
                            m.border = format_border_full(&full);
                        }
                    } else if r_next == Some(r) && c >= c0 && c <= c1 {
                        let mut full = parse_border_full(&m.border);
                        if full.t.is_some() {
                            full.t = None;
                            m.border = format_border_full(&full);
                        }
                    } else if c_prev == Some(c) && r >= r0 && r <= r1 {
                        let mut full = parse_border_full(&m.border);
                        if full.r.is_some() {
                            full.r = None;
                            m.border = format_border_full(&full);
                        }
                    } else if c_next == Some(c) && r >= r0 && r <= r1 {
                        let mut full = parse_border_full(&m.border);
                        if full.l.is_some() {
                            full.l = None;
                            m.border = format_border_full(&full);
                        }
                    }
                }
            }
            return;
        }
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
            let mut full = parse_border_full(&m.border);
            match mode {
                    "all" => {
                        let e = base_edge("thin");
                        full.t = Some(e.clone());
                        full.r = Some(e.clone());
                        full.b = Some(e.clone());
                        full.l = Some(e);
                    }
                    "outside" => {
                        let e = base_edge("thin");
                        if r == r0 { full.t = Some(e.clone()); }
                        if r == r1 { full.b = Some(e.clone()); }
                        if c == c0 { full.l = Some(e.clone()); }
                        if c == c1 { full.r = Some(e); }
                    }
                    "thick_box" => {
                        let e = BorderEdge { style: "medium".to_owned(), color: clean_color.clone() };
                        if r == r0 { full.t = Some(e.clone()); }
                        if r == r1 { full.b = Some(e.clone()); }
                        if c == c0 { full.l = Some(e.clone()); }
                        if c == c1 { full.r = Some(e); }
                    }
                    "inside" => {
                        let e = base_edge("thin");
                        if r > r0 { full.t = Some(e.clone()); }
                        if r < r1 { full.b = Some(e.clone()); }
                        if c > c0 { full.l = Some(e.clone()); }
                        if c < c1 { full.r = Some(e); }
                    }
                    "inside_h" => {
                        let e = base_edge("thin");
                        if r > r0 { full.t = Some(e.clone()); }
                        if r < r1 { full.b = Some(e); }
                    }
                    "inside_v" => {
                        let e = base_edge("thin");
                        if c > c0 { full.l = Some(e.clone()); }
                        if c < c1 { full.r = Some(e); }
                    }
                    "top" => {
                        if r == r0 { full.t = Some(base_edge("thin")); }
                    }
                    "bottom" => {
                        if r == r1 { full.b = Some(base_edge("thin")); }
                    }
                    "double_bottom" => {
                        if r == r1 {
                            full.b = Some(BorderEdge { style: "double".to_owned(), color: clean_color.clone() });
                        }
                    }
                    "thick_bottom" => {
                        if r == r1 {
                            full.b = Some(BorderEdge { style: "medium".to_owned(), color: clean_color.clone() });
                        }
                    }
                    "left" => {
                        if c == c0 { full.l = Some(base_edge("thin")); }
                    }
                    "right" => {
                        if c == c1 { full.r = Some(base_edge("thin")); }
                    }
                    "top_bottom" => {
                        if r == r0 {
                            full.t = Some(BorderEdge { style: "thin".to_owned(), color: clean_color.clone() });
                        }
                        if r == r1 {
                            full.b = Some(BorderEdge { style: "double".to_owned(), color: clean_color.clone() });
                        }
                    }
                    "top_thin_bottom_thin" => {
                        if r == r0 {
                            full.t = Some(BorderEdge { style: "thin".to_owned(), color: clean_color.clone() });
                        }
                        if r == r1 {
                            full.b = Some(BorderEdge { style: "thin".to_owned(), color: clean_color.clone() });
                        }
                    }
                    "top_thick_bottom" => {
                        if r == r0 {
                            full.t = Some(BorderEdge { style: "thin".to_owned(), color: clean_color.clone() });
                        }
                        if r == r1 {
                            full.b = Some(BorderEdge { style: "medium".to_owned(), color: clean_color.clone() });
                        }
                    }
                    "diag_down" => {
                        full.dd = Some(base_edge("thin"));
                    }
                    "diag_up" => {
                        full.du = Some(base_edge("thin"));
                    }
                    other => {
                        full = parse_border_full(other);
                    }
                }
                m.border = format_border_full(&full);
        }
    }

    pub(super) fn set_single_border_edge(&mut self, row: u32, col: u32, edge: &str, line_style: &str, color: &str) {
        let st = if line_style.is_empty() || line_style == "none" { "thin" } else { line_style };
        let be = BorderEdge {
            style: st.to_owned(),
            color: normalize_border_color(color),
        };
        let ex = self.active_extra_mut();
        let m = ex.meta.entry((row, col)).or_default();
        let mut full = parse_border_full(&m.border);
        match edge {
            "t" => full.t = Some(be),
            "r" => full.r = Some(be),
            "b" => full.b = Some(be),
            "l" => full.l = Some(be),
            "dd" => full.dd = Some(be),
            "du" => full.du = Some(be),
            _ => {}
        }
        m.border = format_border_full(&full);
    }

    pub(super) fn clear_single_border_edge(&mut self, row: u32, col: u32, edge: &str) {
        let ex = self.active_extra_mut();
        if let Some(m) = ex.meta.get_mut(&(row, col)) {
            let mut full = parse_border_full(&m.border);
            match edge {
                "t" => full.t = None,
                "r" => full.r = None,
                "b" => full.b = None,
                "l" => full.l = None,
                "dd" => full.dd = None,
                "du" => full.du = None,
                _ => {}
            }
            m.border = format_border_full(&full);
        }
        let neighbor = match edge {
            "t" if row > 0 => Some((row - 1, col, "b")),
            "b" => Some((row + 1, col, "t")),
            "l" if col > 0 => Some((row, col - 1, "r")),
            "r" => Some((row, col + 1, "l")),
            _ => None,
        };
        if let Some((nr, nc, nedge)) = neighbor
            && let Some(m) = ex.meta.get_mut(&(nr, nc)) {
                let mut full = parse_border_full(&m.border);
                match nedge {
                    "t" => full.t = None,
                    "r" => full.r = None,
                    "b" => full.b = None,
                    "l" => full.l = None,
                    _ => {}
                }
                m.border = format_border_full(&full);
            }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BorderEdge {
    pub(super) style: String,
    pub(super) color: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct BorderFull {
    pub(super) t: Option<BorderEdge>,
    pub(super) r: Option<BorderEdge>,
    pub(super) b: Option<BorderEdge>,
    pub(super) l: Option<BorderEdge>,
    pub(super) dd: Option<BorderEdge>,
    pub(super) du: Option<BorderEdge>,
}

pub(super) fn normalize_border_color(color: &str) -> String {
    let c = color.trim();
    if c.is_empty() {
        return String::new();
    }
    let hex = c.trim_start_matches('#');
    if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        format!("#{}", hex.to_ascii_uppercase())
    } else if hex.len() == 3 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        let mut out = String::from("#");
        for b in hex.bytes() {
            let ch = (b as char).to_ascii_uppercase();
            out.push(ch);
            out.push(ch);
        }
        out
    } else {
        String::new()
    }
}

pub(super) fn parse_border_full(key: &str) -> BorderFull {
    if let Some(spec) = key.strip_prefix("x:") {
        let mut out = BorderFull::default();
        for part in spec.split(';') {
            let Some((k, v)) = part.split_once('=') else { continue };
            let (st, col) = match v.split_once('@') {
                Some((s, c)) => (s.trim(), normalize_border_color(c)),
                None => (v.trim(), String::new()),
            };
            if st.is_empty() || st == "none" {
                continue;
            }
            let edge = Some(BorderEdge { style: st.to_owned(), color: col });
            match k.trim() {
                "t" => out.t = edge,
                "r" => out.r = edge,
                "b" => out.b = edge,
                "l" => out.l = edge,
                "dd" => out.dd = edge,
                "du" => out.du = edge,
                _ => {}
            }
        }
        return out;
    }
    let (t, r, b, l) = parse_border_key(key);
    let to_edge = |n: u8| -> Option<BorderEdge> {
        let st = match n {
            1 => "thin",
            2 => "medium",
            3 => "double",
            _ => return None,
        };
        Some(BorderEdge { style: st.to_owned(), color: String::new() })
    };
    BorderFull {
        t: to_edge(t),
        r: to_edge(r),
        b: to_edge(b),
        l: to_edge(l),
        dd: None,
        du: None,
    }
}

pub(super) fn format_border_full(full: &BorderFull) -> String {
    let is_legacy = |e: &Option<BorderEdge>| match e {
        None => true,
        Some(ed) => ed.color.is_empty() && matches!(ed.style.as_str(), "thin" | "medium" | "double"),
    };
    if full.dd.is_none()
        && full.du.is_none()
        && is_legacy(&full.t)
        && is_legacy(&full.r)
        && is_legacy(&full.b)
        && is_legacy(&full.l)
    {
        let code = |e: &Option<BorderEdge>| match e.as_ref().map(|x| x.style.as_str()) {
            Some("thin") => 1u8,
            Some("medium") => 2u8,
            Some("double") => 3u8,
            _ => 0u8,
        };
        return format_border_key(code(&full.t), code(&full.r), code(&full.b), code(&full.l));
    }
    let mut parts = Vec::new();
    let push_e = |out: &mut Vec<String>, k: &str, e: &Option<BorderEdge>| {
        if let Some(ed) = e
            && !ed.style.is_empty() && ed.style != "none" {
                if ed.color.is_empty() {
                    out.push(format!("{k}={}", ed.style));
                } else {
                    out.push(format!("{k}={}@{}", ed.style, ed.color));
                }
            }
    };
    push_e(&mut parts, "t", &full.t);
    push_e(&mut parts, "r", &full.r);
    push_e(&mut parts, "b", &full.b);
    push_e(&mut parts, "l", &full.l);
    push_e(&mut parts, "dd", &full.dd);
    push_e(&mut parts, "du", &full.du);
    if parts.is_empty() {
        "none".to_owned()
    } else {
        format!("x:{}", parts.join(";"))
    }
}

pub(super) fn parse_border_key(key: &str) -> (u8, u8, u8, u8) {
    match key {
        "all" => (1, 1, 1, 1),
        "thick_box" => (2, 2, 2, 2),
        "top" => (1, 0, 0, 0),
        "bottom" => (0, 0, 1, 0),
        "left" => (0, 0, 0, 1),
        "right" => (0, 1, 0, 0),
        "top_bottom" => (1, 0, 3, 0),
        s if s.starts_with("e:") => {
            let (mut t, mut r, mut b, mut l) = (0u8, 0u8, 0u8, 0u8);
            let bytes = &s.as_bytes()[2..];
            let mut i = 0;
            while i < bytes.len() {
                match bytes[i] {
                    b't' => t = 1,
                    b'T' => t = 2,
                    b'r' => r = 1,
                    b'R' => r = 2,
                    b'b' => {
                        if i + 1 < bytes.len() && bytes[i + 1] == b'd' {
                            b = 3;
                            i += 1;
                        } else {
                            b = 1;
                        }
                    }
                    b'B' => b = 2,
                    b'l' => l = 1,
                    b'L' => l = 2,
                    _ => {}
                }
                i += 1;
            }
            (t, r, b, l)
        }
        _ => (0, 0, 0, 0),
    }
}

pub(super) fn format_border_key(t: u8, r: u8, b: u8, l: u8) -> String {
    match (t, r, b, l) {
        (0, 0, 0, 0) => "none".to_owned(),
        (1, 1, 1, 1) => "all".to_owned(),
        (2, 2, 2, 2) => "thick_box".to_owned(),
        (1, 0, 0, 0) => "top".to_owned(),
        (0, 0, 1, 0) => "bottom".to_owned(),
        (0, 0, 0, 1) => "left".to_owned(),
        (0, 1, 0, 0) => "right".to_owned(),
        (1, 0, 3, 0) => "top_bottom".to_owned(),
        _ => {
            let mut out = String::from("e:");
            match t { 1 => out.push('t'), 2 => out.push('T'), _ => {} }
            match r { 1 => out.push('r'), 2 => out.push('R'), _ => {} }
            match b { 1 => out.push('b'), 2 => out.push('B'), 3 => out.push_str("bd"), _ => {} }
            match l { 1 => out.push('l'), 2 => out.push('L'), _ => {} }
            if out.len() == 2 { "none".to_owned() } else { out }
        }
    }
}
