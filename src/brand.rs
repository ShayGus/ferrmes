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
/// Resolution order matches Hermes `skin_engine.py::load_skin` (MIT, see `test-kit/HERMES-LICENSE`):
/// 1. `<home>/skins/<name>.yaml`
/// 2. Built-in skin (`default`, `ares`, `mono`, `slate`, `daylight`, `warm-lightmode`, `poseidon`,
///    `sisyphus`, `charizard`) from `builtin_skins.json`
/// 3. Fallback to `default` (Forged Rust) with a warning logged on `hermes_cli.skin_engine`.
#[must_use]
pub fn resolve_skin_for(home: &Path, effective_config: &Yaml) -> Value {
    let skin_name = skin_name_from_config(effective_config);
    if is_safe_skin_name(&skin_name) {
        let user_path = home.join("skins").join(format!("{skin_name}.yaml"));
        if user_path.is_file()
            && let Some(yaml) = load_skin_yaml(&user_path)
        {
            return build_skin_json(&yaml);
        }
    }
    if skin_name == "default" {
        return default_skin_json();
    }
    if let Some(builtin) = builtin_skins().get(&skin_name) {
        return build_skin_json(builtin);
    }
    tracing::warn!(
        target: "hermes_cli.skin_engine",
        "Skin '{skin_name}' not found, using default"
    );
    default_skin_json()
}

fn builtin_skins() -> &'static Yaml {
    // Embedded built-in skins ported from Hermes v1.0.8 `hermes_cli/skin_engine.py`
    // (MIT, see `test-kit/HERMES-LICENSE`), with only Hermes-named branding replaced by ferrmes.
    static SKINS: std::sync::LazyLock<Yaml> = std::sync::LazyLock::new(|| {
        #[expect(
            clippy::expect_used,
            reason = "builtin_skins.json is a compile-time embedded static skin table"
        )]
        safe_load(include_str!("builtin_skins.json")).expect("valid builtin_skins.json")
    });
    &SKINS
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

fn yaml_python_type_name(value: &Yaml) -> &'static str {
    match value {
        Yaml::Null => "NoneType",
        Yaml::Bool(_) => "bool",
        Yaml::Integer(_) => "int",
        Yaml::Float(_) => "float",
        Yaml::Text(_) => "str",
        Yaml::Date(_) => "date",
        Yaml::Time(_) => "datetime",
        Yaml::List(_) | Yaml::ListAgain => "list",
        Yaml::Map(_) | Yaml::MapAgain => "dict",
    }
}

fn string_section(doc: &Yaml, skin_name: &str, key: &str) -> BTreeMap<String, String> {
    match doc.get(key) {
        Some(Yaml::Map(entries)) => entries
            .iter()
            .map(|(k, v)| (k.to_text(), v.to_text()))
            .collect(),
        Some(Yaml::Null) | None => BTreeMap::new(),
        Some(other) => {
            let ty = yaml_python_type_name(other);
            tracing::warn!(
                target: "hermes_cli.skin_engine",
                "Skin '{skin_name}' has invalid '{key}' section type ({ty}); ignoring section"
            );
            BTreeMap::new()
        }
    }
}

fn build_skin_json(doc: &Yaml) -> Value {
    let name = doc
        .get("name")
        .map_or_else(|| "unknown".to_owned(), Yaml::to_text);
    let mut colors = default_dark_colors();
    colors.extend(string_section(doc, &name, "colors"));
    // Paired palettes stay unmerged so a custom skin's polarity isn't mixed with default tokens.
    let light_colors = string_section(doc, &name, "light_colors");
    let dark_colors = string_section(doc, &name, "dark_colors");
    let mut branding = default_branding();
    branding.extend(string_section(doc, &name, "branding"));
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
