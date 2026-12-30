//! ferrmes visual identity, Forged Rust color palette, ANSI styling, and gateway skin resolution.
//!
//! Default Forged Rust branding is approved under Beads decision `ferrmes-mma.48`.
//! Built-in alternate palettes (`ares`, `mono`, `slate`, `daylight`, `warm-lightmode`,
//! `poseidon`, `sisyphus`, `charizard`) are ported from `hermes_cli/skin_engine.py` of
//! Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`), with ferrmes branding text.

use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, IsTerminal as _},
    path::Path,
};

use ferrmes_yaml::{Yaml, safe_load};
use serde_json::{Map, Value, json};

/// Primary brand emblem (U+2756, East Asian Width Neutral, 1 cell).
pub const EMBLEM: &str = "❖";
/// Interactive prompt symbol.
pub const PROMPT_SYMBOL: &str = "▸";
/// Tool/response gutter rail.
pub const TOOL_PREFIX: &str = "│";
/// Display name for user-facing surfaces.
pub const AGENT_NAME: &str = "ferrmes";
/// One-line tagline.
pub const TAGLINE: &str = "❖ ferrmes · Autonomous AI agent";
/// Help header text.
pub const HELP_HEADER: &str = "❖ ferrmes Commands";
/// Default interactive welcome message.
pub const WELCOME: &str = "Welcome to ferrmes. Type your message or /help for commands.";
/// Default interactive goodbye message.
pub const GOODBYE: &str = "Goodbye. ❖";
/// Response label in interactive chrome.
pub const RESPONSE_LABEL: &str = " ❖ ferrmes ";

/// 59-column `FERRMES` block wordmark with Forged Rust Rich markup.
pub const BANNER_LOGO: &str = concat!(
    "[bold #F06A3E]███████╗███████╗██████╗ ██████╗ ███╗   ███╗███████╗███████╗[/]\n",
    "[bold #F06A3E]██╔════╝██╔════╝██╔══██╗██╔══██╗████╗ ████║██╔════╝██╔════╝[/]\n",
    "[#E8874F]█████╗  █████╗  ██████╔╝██████╔╝██╔████╔██║█████╗  ███████╗[/]\n",
    "[#E8874F]██╔══╝  ██╔══╝  ██╔══██╗██╔══██╗██║╚██╔╝██║██╔══╝  ╚════██║[/]\n",
    "[#B85637]██║     ███████╗██║  ██║██║  ██║██║ ╚═╝ ██║███████╗███████║[/]\n",
    "[#B85637]╚═╝     ╚══════╝╚═╝  ╚═╝╚═╝  ╚═╝╚═╝     ╚═╝╚══════╝╚══════╝[/]"
);

/// 28-column by 12-line `Fe` (26 / 55.845) periodic-table crest with Forged Rust Rich markup.
pub const BANNER_HERO: &str = concat!(
    "[#B85637]      ╭──────────────╮      [/]\n",
    "[#E8874F]    ╭─┤   ❖  Fe  ❖   ├─╮    [/]\n",
    "[#B85637]  ╭─┘ ╰──────────────╯ └─╮  [/]\n",
    "[bold #F06A3E]  │  ███████╗            │  [/]\n",
    "[bold #F06A3E]  │  ██╔════╝  ██████╗   │  [/]\n",
    "[#E8874F]  │  █████╗   ██╔═══██╗  │  [/]\n",
    "[#E8874F]  │  ██╔══╝   ███████╔╝  │  [/]\n",
    "[#B85637]  │  ██║      ██╔════╝   │  [/]\n",
    "[#B85637]  │  ╚═╝      ╚██████╗   │  [/]\n",
    "[#B85637]  ╰─┐ ╭──────────────╮ ┌─╯  [/]\n",
    "[#9A918A]    ╰─┤  26  55.845  ├─╯    [/]\n",
    "[#9A918A]      ╰──────────────╯      [/]"
);

/// 59-column Gateway startup box.
pub const GATEWAY_BOX: &str = "\
┌─────────────────────────────────────────────────────────┐
│              ❖ ferrmes Gateway Starting...              │
├─────────────────────────────────────────────────────────┤
│  Messaging platforms + cron scheduler                   │
│  Press Ctrl+C to stop                                   │
└─────────────────────────────────────────────────────────┘";

/// 59-column Doctor header box lines.
pub const DOCTOR_BOX_LINES: [&str; 3] = [
    "┌─────────────────────────────────────────────────────────┐",
    "│                    ❖ ferrmes Doctor                     │",
    "└─────────────────────────────────────────────────────────┘",
];

/// Forged Rust CLI ANSI truecolor primary (`#F06A3E`, RGB 240,106,62).
pub const ANSI_PRIMARY_TRUECOLOR: &str = "\x1b[38;2;240;106;62m";
/// Forged Rust CLI ANSI 256-color primary fallback (color 209).
pub const ANSI_PRIMARY_256: &str = "\x1b[38;5;209m";
/// Forged Rust CLI ANSI truecolor accent (`#E8874F`, RGB 232,135,79).
pub const ANSI_ACCENT_TRUECOLOR: &str = "\x1b[38;2;232;135;79m";
/// Forged Rust CLI ANSI 256-color accent fallback (color 209).
pub const ANSI_ACCENT_256: &str = "\x1b[38;5;209m";

/// Maximum byte length of `customCSS` in a skin payload (matches Hermes `skin_engine.py`).
const MAX_CUSTOM_CSS_BYTES: usize = 32_768;

/// Terminal color capability for CLI output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMode {
    /// No ANSI color escapes (`NO_COLOR` set, `TERM=dumb`, or non-TTY).
    Plain,
    /// 256-color ANSI escapes.
    Ansi256,
    /// 24-bit truecolor ANSI escapes (`COLORTERM` contains `truecolor` or `24bit`).
    TrueColor,
}

impl ColorMode {
    /// Detects stdout color support from `NO_COLOR`, `TERM`, `COLORTERM`, and TTY state.
    #[must_use]
    pub fn of_stdout() -> Self {
        Self::detect(
            io::stdout().is_terminal(),
            env::var_os("NO_COLOR").is_some(),
            env::var("TERM").ok().as_deref(),
            env::var("COLORTERM").ok().as_deref(),
        )
    }

    /// Pure detection helper for deterministic tests.
    #[must_use]
    pub fn detect(
        is_tty: bool,
        no_color: bool,
        term: Option<&str>,
        colorterm: Option<&str>,
    ) -> Self {
        if !is_tty || no_color || term == Some("dumb") {
            return Self::Plain;
        }
        let is_truecolor = colorterm.is_some_and(|value| {
            let lower = value.to_ascii_lowercase();
            lower.contains("truecolor") || lower.contains("24bit")
        });
        if is_truecolor {
            Self::TrueColor
        } else {
            Self::Ansi256
        }
    }

    /// Whether ANSI escapes should be emitted.
    #[must_use]
    pub const fn is_colored(self) -> bool {
        !matches!(self, Self::Plain)
    }

    /// Primary Forged Rust ANSI escape sequence, or empty string when plain.
    #[must_use]
    pub const fn primary_ansi(self) -> &'static str {
        match self {
            Self::Plain => "",
            Self::Ansi256 => ANSI_PRIMARY_256,
            Self::TrueColor => ANSI_PRIMARY_TRUECOLOR,
        }
    }

    /// Accent Forged Rust ANSI escape sequence, or empty string when plain.
    #[must_use]
    pub const fn accent_ansi(self) -> &'static str {
        match self {
            Self::Plain => "",
            Self::Ansi256 => ANSI_ACCENT_256,
            Self::TrueColor => ANSI_ACCENT_TRUECOLOR,
        }
    }

    /// Paints `text` in the Forged Rust primary color when colored.
    #[must_use]
    pub fn paint_primary(self, text: &str) -> String {
        if self.is_colored() {
            format!("{}{text}\x1b[0m", self.primary_ansi())
        } else {
            text.to_owned()
        }
    }
}

/// Default Forged Rust dark color tokens (all text tokens >= 5.0:1 WCAG AA on `#111215`).
fn default_dark_colors() -> BTreeMap<String, String> {
    [
        ("banner_border", "#B85637"),
        ("banner_title", "#F06A3E"),
        ("banner_accent", "#E8874F"),
        ("banner_dim", "#9A918A"),
        ("banner_text", "#EDE9E4"),
        ("ui_primary", "#F06A3E"),
        ("ui_accent", "#E8874F"),
        ("ui_border", "#B85637"),
        ("ui_label", "#DF9F7A"),
        ("ui_ok", "#5EC27F"),
        ("ui_error", "#F26464"),
        ("ui_warn", "#E8B04A"),
        ("prompt", "#EDE9E4"),
        ("input_rule", "#B85637"),
        ("response_border", "#F06A3E"),
        ("status_bar_bg", "#1F1B1A"),
        ("status_bar_text", "#CFC9C2"),
        ("status_bar_strong", "#F06A3E"),
        ("status_bar_dim", "#9A918A"),
        ("status_bar_good", "#5EC27F"),
        ("status_bar_warn", "#E8B04A"),
        ("status_bar_bad", "#E8874F"),
        ("status_bar_critical", "#F26464"),
        ("session_label", "#DF9F7A"),
        ("session_border", "#B85637"),
        ("completion_menu_bg", "#1F1B1A"),
        ("completion_menu_current_bg", "#382520"),
        ("selection_bg", "#382520"),
        ("shell_dollar", "#E8874F"),
        ("voice_status_bg", "#1F1B1A"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect()
}

/// Default Forged Rust light color tokens (all text tokens >= 5.0:1 WCAG AA on `#FAF8F5`).
fn default_light_colors() -> BTreeMap<String, String> {
    [
        ("banner_border", "#8A3D24"),
        ("banner_title", "#B83B18"),
        ("banner_accent", "#9E4414"),
        ("banner_dim", "#5F5852"),
        ("banner_text", "#1E1B18"),
        ("ui_primary", "#B83B18"),
        ("ui_accent", "#9E4414"),
        ("ui_border", "#8A3D24"),
        ("ui_label", "#7A4225"),
        ("ui_ok", "#1E7A45"),
        ("ui_error", "#BE2828"),
        ("ui_warn", "#9A5306"),
        ("prompt", "#1E1B18"),
        ("input_rule", "#8A3D24"),
        ("response_border", "#B83B18"),
        ("status_bar_bg", "#EFEAE3"),
        ("status_bar_text", "#38322D"),
        ("status_bar_strong", "#B83B18"),
        ("status_bar_dim", "#5F5852"),
        ("status_bar_good", "#1E7A45"),
        ("status_bar_warn", "#9A5306"),
        ("status_bar_bad", "#9E4414"),
        ("status_bar_critical", "#BE2828"),
        ("session_label", "#7A4225"),
        ("session_border", "#8A3D24"),
        ("completion_menu_bg", "#EFEAE3"),
        ("completion_menu_current_bg", "#E8D4C8"),
        ("selection_bg", "#E8D4C8"),
        ("shell_dollar", "#9E4414"),
        ("voice_status_bg", "#EFEAE3"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect()
}

fn default_branding() -> BTreeMap<String, String> {
    [
        ("agent_name", AGENT_NAME),
        ("tagline", TAGLINE),
        ("welcome", WELCOME),
        ("goodbye", GOODBYE),
        ("response_label", RESPONSE_LABEL),
        ("prompt_symbol", PROMPT_SYMBOL),
        ("help_header", HELP_HEADER),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect()
}

/// Returns the default Forged Rust `runtime.describe.skin` JSON object.
#[must_use]
pub fn default_skin_json() -> Value {
    let branding = default_branding();
    let help_header = branding.get("help_header").cloned().unwrap_or_default();
    json!({
        "name": "default",
        "colors": default_dark_colors(),
        "light_colors": default_light_colors(),
        "dark_colors": Map::new(),
        "branding": branding,
        "banner_logo": BANNER_LOGO,
        "banner_hero": BANNER_HERO,
        "tool_prefix": TOOL_PREFIX,
        "help_header": help_header,
        "customCSS": "",
    })
}

/// Resolves the `runtime.describe.skin` JSON payload for `home` using already-loaded effective
/// configuration (`live_settings().all(home)`), honoring `${ENV}`, admin overrides, and last-good
/// config fallback.
///
/// Resolution order matches Hermes `skin_engine.py::load_skin`:
/// 1. `<home>/skins/<name>.yaml`
/// 2. Built-in skin (`default`, `ares`, `mono`, `slate`, `daylight`, `warm-lightmode`, `poseidon`,
///    `sisyphus`, `charizard`)
/// 3. Fallback to `default` (Forged Rust) with a warning logged on `hermes_cli.skin_engine`.
#[must_use]
pub fn resolve_skin_for(home: &Path, effective_config: &Yaml) -> Value {
    let skin_name = skin_name_from_config(effective_config);
    if is_safe_skin_name(&skin_name) {
        let user_path = home.join("skins").join(format!("{skin_name}.yaml"));
        if user_path.is_file()
            && let Some(yaml) = load_skin_yaml(&user_path)
        {
            return build_user_skin_json(&yaml);
        }
    }
    if let Some(builtin) = builtin_skin_json(&skin_name) {
        return builtin;
    }
    tracing::warn!(
        target: "hermes_cli.skin_engine",
        "Skin '{skin_name}' not found, using default"
    );
    default_skin_json()
}

/// Convenience wrapper reading `<home>/config.yaml` directly for standalone callers and tests.
#[must_use]
pub fn resolve_skin(home: &Path) -> Value {
    let doc = fs::read_to_string(home.join("config.yaml"))
        .ok()
        .and_then(|raw| safe_load(raw.strip_prefix('\u{feff}').unwrap_or(&raw)).ok())
        .unwrap_or(Yaml::Null);
    resolve_skin_for(home, &doc)
}

fn skin_name_from_config(doc: &Yaml) -> String {
    let Some(Yaml::Text(name)) = doc.get("display").and_then(|d| d.get("skin")) else {
        return "default".to_owned();
    };
    let trimmed = name.trim();
    if trimmed.is_empty() {
        "default".to_owned()
    } else {
        trimmed.to_owned()
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "flat lookup table for the 8 built-in palettes from Hermes skin_engine.py"
)]
fn builtin_skin_json(name: &str) -> Option<Value> {
    if name == "default" {
        return Some(default_skin_json());
    }
    let (palette, help_header_override, tool_prefix): (&[(&str, &str)], Option<&str>, &str) =
        match name {
            "ares" => (
                &[
                    ("banner_border", "#A93333"),
                    ("banner_title", "#C7A96B"),
                    ("banner_accent", "#DD4A3A"),
                    ("banner_dim", "#905151"),
                    ("banner_text", "#F1E6CF"),
                    ("ui_accent", "#DD4A3A"),
                    ("ui_label", "#C7A96B"),
                    ("ui_ok", "#4caf50"),
                    ("ui_error", "#ef5350"),
                    ("ui_warn", "#ffa726"),
                    ("prompt", "#F1E6CF"),
                    ("input_rule", "#A93333"),
                    ("response_border", "#C7A96B"),
                    ("status_bar_bg", "#2A1212"),
                    ("status_bar_text", "#F1E6CF"),
                    ("status_bar_strong", "#C7A96B"),
                    ("status_bar_dim", "#756054"),
                    ("status_bar_good", "#7BC96F"),
                    ("status_bar_warn", "#C7A96B"),
                    ("status_bar_bad", "#DD4A3A"),
                    ("status_bar_critical", "#EF5350"),
                    ("session_label", "#C7A96B"),
                    ("session_border", "#6E584B"),
                    ("completion_menu_bg", "#2A1212"),
                    ("completion_menu_current_bg", "#5C221D"),
                    ("selection_bg", "#692620"),
                    ("shell_dollar", "#DD4A3A"),
                    ("voice_status_bg", "#2A1212"),
                ],
                None,
                "╎",
            ),
            "mono" => (
                &[
                    ("banner_border", "#5E5E5E"),
                    ("banner_title", "#e6edf3"),
                    ("banner_accent", "#aaaaaa"),
                    ("banner_dim", "#606060"),
                    ("banner_text", "#c9d1d9"),
                    ("ui_accent", "#aaaaaa"),
                    ("ui_label", "#888888"),
                    ("ui_ok", "#888888"),
                    ("ui_error", "#cccccc"),
                    ("ui_warn", "#999999"),
                    ("prompt", "#c9d1d9"),
                    ("input_rule", "#606060"),
                    ("response_border", "#aaaaaa"),
                    ("status_bar_bg", "#1F1F1F"),
                    ("status_bar_text", "#C9D1D9"),
                    ("status_bar_strong", "#E6EDF3"),
                    ("status_bar_dim", "#777777"),
                    ("status_bar_good", "#B5B5B5"),
                    ("status_bar_warn", "#AAAAAA"),
                    ("status_bar_bad", "#D0D0D0"),
                    ("status_bar_critical", "#F0F0F0"),
                    ("session_label", "#888888"),
                    ("session_border", "#5E5E5E"),
                    ("completion_menu_bg", "#1F1F1F"),
                    ("completion_menu_current_bg", "#464646"),
                    ("selection_bg", "#505050"),
                    ("shell_dollar", "#aaaaaa"),
                    ("voice_status_bg", "#1F1F1F"),
                ],
                Some("[?] ferrmes Commands"),
                TOOL_PREFIX,
            ),
            "slate" => (
                &[
                    ("banner_border", "#4169e1"),
                    ("banner_title", "#7eb8f6"),
                    ("banner_accent", "#8EA8FF"),
                    ("banner_dim", "#545E6B"),
                    ("banner_text", "#c9d1d9"),
                    ("ui_accent", "#7eb8f6"),
                    ("ui_label", "#8EA8FF"),
                    ("ui_ok", "#63D0A6"),
                    ("ui_error", "#F7A072"),
                    ("ui_warn", "#e6a855"),
                    ("prompt", "#c9d1d9"),
                    ("input_rule", "#4169e1"),
                    ("response_border", "#7eb8f6"),
                    ("status_bar_bg", "#151C2F"),
                    ("status_bar_text", "#C9D1D9"),
                    ("status_bar_strong", "#7EB8F6"),
                    ("status_bar_dim", "#5D6672"),
                    ("status_bar_good", "#63D0A6"),
                    ("status_bar_warn", "#E6A855"),
                    ("status_bar_bad", "#F7A072"),
                    ("status_bar_critical", "#FF7A7A"),
                    ("session_label", "#7eb8f6"),
                    ("session_border", "#545E6B"),
                    ("completion_menu_bg", "#151C2F"),
                    ("completion_menu_current_bg", "#324867"),
                    ("selection_bg", "#3A5375"),
                    ("shell_dollar", "#7eb8f6"),
                    ("voice_status_bg", "#151C2F"),
                ],
                None,
                TOOL_PREFIX,
            ),
            "daylight" => (
                &[
                    ("banner_border", "#2563EB"),
                    ("banner_title", "#0F172A"),
                    ("banner_accent", "#1D4ED8"),
                    ("banner_dim", "#475569"),
                    ("banner_text", "#111827"),
                    ("ui_accent", "#2563EB"),
                    ("ui_label", "#0F766E"),
                    ("ui_ok", "#15803D"),
                    ("ui_error", "#B91C1C"),
                    ("ui_warn", "#B45309"),
                    ("prompt", "#111827"),
                    ("input_rule", "#6E94BE"),
                    ("response_border", "#2563EB"),
                    ("status_bar_bg", "#E5EDF8"),
                    ("status_bar_text", "#111827"),
                    ("status_bar_strong", "#2563EB"),
                    ("status_bar_dim", "#838890"),
                    ("status_bar_good", "#15803D"),
                    ("status_bar_warn", "#B45309"),
                    ("status_bar_bad", "#B45309"),
                    ("status_bar_critical", "#B91C1C"),
                    ("session_label", "#1D4ED8"),
                    ("session_border", "#64748B"),
                    ("completion_menu_bg", "#F8FAFC"),
                    ("completion_menu_current_bg", "#DBEAFE"),
                    ("completion_menu_meta_bg", "#EEF2FF"),
                    ("completion_menu_meta_current_bg", "#BFDBFE"),
                    ("selection_bg", "#D3E0FB"),
                    ("shell_dollar", "#2563EB"),
                    ("voice_status_bg", "#E5EDF8"),
                ],
                Some("[?] ferrmes Commands"),
                TOOL_PREFIX,
            ),
            "warm-lightmode" => (
                &[
                    ("banner_border", "#8B6914"),
                    ("banner_title", "#5C3D11"),
                    ("banner_accent", "#8B4513"),
                    ("banner_dim", "#8B7355"),
                    ("banner_text", "#2C1810"),
                    ("ui_accent", "#8B4513"),
                    ("ui_label", "#5C3D11"),
                    ("ui_ok", "#2E7D32"),
                    ("ui_error", "#C62828"),
                    ("ui_warn", "#E65100"),
                    ("prompt", "#2C1810"),
                    ("input_rule", "#8B6914"),
                    ("response_border", "#8B6914"),
                    ("status_bar_bg", "#F5F0E8"),
                    ("status_bar_text", "#2C1810"),
                    ("status_bar_strong", "#8B4513"),
                    ("status_bar_dim", "#8A8F98"),
                    ("status_bar_good", "#2E7D32"),
                    ("status_bar_warn", "#E65100"),
                    ("status_bar_bad", "#DA4D00"),
                    ("status_bar_critical", "#C62828"),
                    ("session_label", "#5C3D11"),
                    ("session_border", "#A0845C"),
                    ("completion_menu_bg", "#F5EFE0"),
                    ("completion_menu_current_bg", "#E8DCC8"),
                    ("completion_menu_meta_bg", "#F0E8D8"),
                    ("completion_menu_meta_current_bg", "#DFCFB0"),
                    ("selection_bg", "#E8DAD0"),
                    ("shell_dollar", "#8B4513"),
                    ("voice_status_bg", "#F5F0E8"),
                ],
                None,
                TOOL_PREFIX,
            ),
            "poseidon" => (
                &[
                    ("banner_border", "#2A6FB9"),
                    ("banner_title", "#A9DFFF"),
                    ("banner_accent", "#5DB8F5"),
                    ("banner_dim", "#44638F"),
                    ("banner_text", "#EAF7FF"),
                    ("ui_accent", "#5DB8F5"),
                    ("ui_label", "#A9DFFF"),
                    ("ui_ok", "#4caf50"),
                    ("ui_error", "#ef5350"),
                    ("ui_warn", "#ffa726"),
                    ("prompt", "#EAF7FF"),
                    ("input_rule", "#2A6FB9"),
                    ("response_border", "#5DB8F5"),
                    ("status_bar_bg", "#0F2440"),
                    ("status_bar_text", "#EAF7FF"),
                    ("status_bar_strong", "#A9DFFF"),
                    ("status_bar_dim", "#52708A"),
                    ("status_bar_good", "#6ED7B0"),
                    ("status_bar_warn", "#5DB8F5"),
                    ("status_bar_bad", "#3576BC"),
                    ("status_bar_critical", "#D94F4F"),
                    ("session_label", "#A9DFFF"),
                    ("session_border", "#496884"),
                    ("completion_menu_bg", "#0F2440"),
                    ("completion_menu_current_bg", "#254D73"),
                    ("selection_bg", "#2A587F"),
                    ("shell_dollar", "#5DB8F5"),
                    ("voice_status_bg", "#0F2440"),
                ],
                None,
                TOOL_PREFIX,
            ),
            "sisyphus" => (
                &[
                    ("banner_border", "#B7B7B7"),
                    ("banner_title", "#F5F5F5"),
                    ("banner_accent", "#E7E7E7"),
                    ("banner_dim", "#5C5C5C"),
                    ("banner_text", "#D3D3D3"),
                    ("ui_accent", "#E7E7E7"),
                    ("ui_label", "#D3D3D3"),
                    ("ui_ok", "#919191"),
                    ("ui_error", "#E7E7E7"),
                    ("ui_warn", "#B7B7B7"),
                    ("prompt", "#F5F5F5"),
                    ("input_rule", "#656565"),
                    ("response_border", "#B7B7B7"),
                    ("status_bar_bg", "#202020"),
                    ("status_bar_text", "#D3D3D3"),
                    ("status_bar_strong", "#F5F5F5"),
                    ("status_bar_dim", "#6D6D6D"),
                    ("status_bar_good", "#B7B7B7"),
                    ("status_bar_warn", "#D3D3D3"),
                    ("status_bar_bad", "#E7E7E7"),
                    ("status_bar_critical", "#F5F5F5"),
                    ("session_label", "#919191"),
                    ("session_border", "#656565"),
                    ("completion_menu_bg", "#202020"),
                    ("completion_menu_current_bg", "#585858"),
                    ("selection_bg", "#666666"),
                    ("shell_dollar", "#E7E7E7"),
                    ("voice_status_bg", "#202020"),
                ],
                None,
                TOOL_PREFIX,
            ),
            "charizard" => (
                &[
                    ("banner_border", "#C75B1D"),
                    ("banner_title", "#FFD39A"),
                    ("banner_accent", "#F29C38"),
                    ("banner_dim", "#C58A45"),
                    ("banner_text", "#FFF0D4"),
                    ("ui_accent", "#F29C38"),
                    ("ui_label", "#FFD39A"),
                    ("ui_ok", "#4caf50"),
                    ("ui_error", "#ef5350"),
                    ("ui_warn", "#ffa726"),
                    ("prompt", "#FFF0D4"),
                    ("input_rule", "#C75B1D"),
                    ("response_border", "#F29C38"),
                    ("status_bar_bg", "#2B160E"),
                    ("status_bar_text", "#FFF0D4"),
                    ("status_bar_strong", "#FFD39A"),
                    ("status_bar_dim", "#826144"),
                    ("status_bar_good", "#6BCB77"),
                    ("status_bar_warn", "#F29C38"),
                    ("status_bar_bad", "#E2832B"),
                    ("status_bar_critical", "#EF5350"),
                    ("session_label", "#FFD39A"),
                    ("session_border", "#7B593A"),
                    ("completion_menu_bg", "#0B0503"),
                    ("completion_menu_current_bg", "#4A1B07"),
                    ("completion_menu_meta_bg", "#120806"),
                    ("completion_menu_meta_current_bg", "#5A260D"),
                    ("selection_bg", "#5A260D"),
                    ("shell_dollar", "#F29C38"),
                    ("voice_status_bg", "#2B160E"),
                ],
                None,
                TOOL_PREFIX,
            ),
            _ => return None,
        };
    let mut colors = default_dark_colors();
    for (k, v) in palette {
        colors.insert((*k).to_owned(), (*v).to_owned());
    }
    let mut branding = default_branding();
    if let Some(header) = help_header_override {
        branding.insert("help_header".to_owned(), header.to_owned());
    }
    let help_header = branding.get("help_header").cloned().unwrap_or_default();
    Some(json!({
        "name": name,
        "colors": colors,
        "light_colors": Map::new(),
        "dark_colors": Map::new(),
        "branding": branding,
        "banner_logo": BANNER_LOGO,
        "banner_hero": BANNER_HERO,
        "tool_prefix": tool_prefix,
        "help_header": help_header,
        "customCSS": "",
    }))
}

fn is_safe_skin_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && !name.contains('\0')
}

fn load_skin_yaml(path: &Path) -> Option<Yaml> {
    let raw = fs::read_to_string(path).ok()?;
    let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let doc = safe_load(text).ok()?;
    let Yaml::Map(_) = doc else {
        return None;
    };
    doc.get("name")?;
    Some(doc)
}

fn string_section(doc: &Yaml, key: &str) -> BTreeMap<String, String> {
    let Some(Yaml::Map(entries)) = doc.get(key) else {
        return BTreeMap::new();
    };
    entries
        .iter()
        .map(|(k, v)| (k.to_text(), v.to_text()))
        .collect()
}

fn build_user_skin_json(doc: &Yaml) -> Value {
    let name = doc
        .get("name")
        .map_or_else(|| "unknown".to_owned(), Yaml::to_text);
    let mut colors = default_dark_colors();
    colors.extend(string_section(doc, "colors"));
    // Paired palettes stay unmerged so a custom skin's polarity isn't mixed with default tokens.
    let light_colors = string_section(doc, "light_colors");
    let dark_colors = string_section(doc, "dark_colors");
    let mut branding = default_branding();
    branding.extend(string_section(doc, "branding"));
    let tool_prefix = doc
        .get("tool_prefix")
        .map_or_else(|| TOOL_PREFIX.to_owned(), Yaml::to_text);
    let banner_logo = doc
        .get("banner_logo")
        .map(Yaml::to_text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| BANNER_LOGO.to_owned());
    let banner_hero = doc
        .get("banner_hero")
        .map(Yaml::to_text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| BANNER_HERO.to_owned());
    let help_header = branding.get("help_header").cloned().unwrap_or_default();
    let custom_css = doc
        .get("customCSS")
        .map(Yaml::to_text)
        .map_or_default(|raw| {
            let trimmed = raw.trim();
            if trimmed.len() <= MAX_CUSTOM_CSS_BYTES {
                trimmed.to_owned()
            } else {
                let mut end = MAX_CUSTOM_CSS_BYTES;
                while end > 0 && !trimmed.is_char_boundary(end) {
                    end -= 1;
                }
                trimmed[..end].to_owned()
            }
        });
    json!({
        "name": name,
        "colors": colors,
        "light_colors": light_colors,
        "dark_colors": dark_colors,
        "branding": branding,
        "banner_logo": banner_logo,
        "banner_hero": banner_hero,
        "tool_prefix": tool_prefix,
        "help_header": help_header,
        "customCSS": custom_css,
    })
}
