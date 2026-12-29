// ClearGrid Studio — Static UI palettes, border styles, format presets, and tabs
export const TAB_KEYS = {
  "Home": "tab_home", "Insert": "tab_insert", "Draw": "tab_draw",
  "Page Layout": "tab_page_layout", "Formulas": "tab_formulas", "Data": "tab_data",
  "Review": "tab_review", "View": "tab_view", "Automate": "tab_automate", "Help": "tab_help",
};

export const TABS = ["Home", "Insert", "Draw", "Page Layout", "Formulas", "Data", "Review", "View", "Automate", "Help"];
// Unified 4-tier palette (ClearGrid original calibrated swatches):
// Row 0 = 10 base theme colors; Rows 1..5 = 5 calibrated tints/shades => 10x6 = 60 swatches.
export const THEME_COLORS_GRID = [
  // Row 0: Base
  "#FFFFFF", "#111827", "#E5E7EB", "#334155", "#0F7643", "#2563EB", "#D97706", "#DC2626", "#7C3AED", "#0D9488",
  // Row 1: Lightest tint
  "#F9FAFB", "#4B5563", "#D1D5DB", "#E2E8F0", "#DCFCE7", "#DBEAFE", "#FEF3C7", "#FEE2E2", "#EDE9FE", "#CCFBF1",
  // Row 2: Light tint
  "#F3F4F6", "#374151", "#9CA3AF", "#CBD5E1", "#BBF7D0", "#BFDBFE", "#FDE68A", "#FECACA", "#DDD6FE", "#99F6E4",
  // Row 3: Medium tint
  "#E5E7EB", "#1F2937", "#6B7280", "#94A3B8", "#86EFAC", "#93C5FD", "#FCD34D", "#FCA5A5", "#C4B5FD", "#5EEAD4",
  // Row 4: Shade
  "#D1D5DB", "#0F172A", "#4B5563", "#64748B", "#16A34A", "#3B82F6", "#F59E0B", "#EF4444", "#8B5CF6", "#14B8A6",
  // Row 5: Darkest shade
  "#9CA3AF", "#000000", "#374151", "#1E293B", "#064E3B", "#1E3A8A", "#78350F", "#7F1D1D", "#4C1D95", "#134E4A",
];
export const STANDARD_COLORS = [
  "#991B1B", "#DC2626", "#EA580C", "#EAB308", "#84CC16",
  "#16A34A", "#06B6D4", "#2563EB", "#1E3A8A", "#7C3AED",
];
export const LINE_STYLES = [
  { id: "none", labelKey: "bstyle_none", width: 0, dash: "" },
  { id: "hair", labelKey: "bstyle_hair", width: 1, dash: "1,1" },
  { id: "dotted", labelKey: "bstyle_dotted", width: 1.2, dash: "2,2" },
  { id: "dashDotDot", labelKey: "bstyle_dash_dot_dot", width: 1.3, dash: "6,2,1.5,2,1.5,2" },
  { id: "dashDot", labelKey: "bstyle_dash_dot", width: 1.3, dash: "6,2,1.5,2" },
  { id: "dashed", labelKey: "bstyle_dashed", width: 1.3, dash: "5,3" },
  { id: "thin", labelKey: "bstyle_thin", width: 1.2, dash: "" },
  { id: "mediumDashDotDot", labelKey: "bstyle_med_ddd", width: 2.2, dash: "7,2.5,1.5,2.5,1.5,2.5" },
  { id: "slantDashDot", labelKey: "bstyle_slant_dd", width: 2.2, dash: "8,2,2,2" },
  { id: "mediumDashDot", labelKey: "bstyle_med_dd", width: 2.2, dash: "7,2.5,1.5,2.5" },
  { id: "mediumDashed", labelKey: "bstyle_med_dash", width: 2.2, dash: "6,3" },
  { id: "medium", labelKey: "bstyle_medium", width: 2.5, dash: "" },
  { id: "thick", labelKey: "bstyle_thick", width: 3.5, dash: "" },
  { id: "double", labelKey: "bstyle_double", width: 3, dash: "", dbl: true },
];
export const BORDER_GLYPH_MAP = {
  bottom: "g-bottom", top: "g-top", left: "g-left", right: "g-right",
  none: "g-none", all: "g-all", outside: "g-outside", thick_box: "g-thick",
  double_bottom: "g-double-bottom", thick_bottom: "g-thick-bottom",
  top_thin_bottom_thin: "g-top-thin-bottom", top_thick_bottom: "g-top-thick-bottom",
  top_bottom: "g-tb", inside: "g-inside",
};
export const SYMBOLS = ["±", "×", "÷", "≈", "≠", "≤", "≥", "∞", "√", "∑", "∏", "π", "Δ", "α", "β", "γ", "€", "£", "¥", "₴", "$", "¢", "©", "®", "™", "°", "→", "←", "↑", "↓", "✓", "★"];
export const FMT_PRESETS = {
  General: ["general"],
  Number: ["0.00", "#,##0", "#,##0.00", "0", "#,##0;[Red]-#,##0"],
  Currency: ["$#,##0.00", "$#,##0", "$#,##0.00;[Red]($#,##0.00)"],
  Accounting: ["_($* #,##0.00_);_($* (#,##0.00);_($* \"-\"??_);_(@_)", "$#,##0.00;($#,##0.00)"],
  Date: ["d-mmm-yy", "m/d/yyyy", "dddd, mmmm d, yyyy"],
  Time: ["hh:mm", "h:mm AM/PM", "hh:mm:ss"],
  Percentage: ["0%", "0.00%", "+0.0%;-0.0%;0.0%"],
  Fraction: ["# ?/?", "# ??/??"],
  Scientific: ["0.00E+00", "0.0E+00"],
  Text: ["@"],
  Special: ["00000", "000-00-0000", "(###) ###-####"],
  Custom: ["#,##0;[Red]-#,##0", "0.00", "#,##0.00", "$#,##0.00;($#,##0.00)", "0.0%"],
};
export const PATTERN_STYLES = [
  ["none", "pat_none"], ["solid", "pat_solid"], ["gray75", "pat_gray75"],
  ["gray50", "pat_gray50"], ["gray25", "pat_gray25"], ["stripe_h", "pat_stripe_h"],
  ["stripe_v", "pat_stripe_v"], ["stripe_dd", "pat_stripe_dd"], ["stripe_du", "pat_stripe_du"],
  ["grid", "pat_grid"], ["trellis", "pat_trellis"],
];
