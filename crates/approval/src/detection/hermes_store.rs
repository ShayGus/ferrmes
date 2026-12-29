//! Shell-path patterns for the Hermes home and its protected stores.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/hermes_store.py` and
//! `hermes_cli/home_data_layout.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::sync::LazyLock;

use crate::re::escape;

pub const SECRET_CACHE_FILES: &[&str] = &[
    "bws_cache.json",
    "bws_cache.enc.json",
    "op_cache.json",
    "photon-sidecar.json",
];

pub const LEGACY_SECRET_CACHE_PATHS: &[&str] = &[
    "cache/bws_cache.json",
    "cache/bws_cache.enc.json",
    "cache/op_cache.json",
    "runtime/photon-sidecar.json",
];

pub const SECRET_CACHE_STORES: &[&str] = &[
    "bws_cache.json",
    "bws_cache.enc.json",
    "op_cache.json",
    "photon-sidecar.json",
    "cache/bws_cache.json",
    "cache/bws_cache.enc.json",
    "cache/op_cache.json",
    "runtime/photon-sidecar.json",
];

pub const PROXY_TOKEN_FILE: &str = "proxy_token";

pub const HOME_ENV_FILES: &[&str] = &[".env", ".op.env"];

pub const CREDENTIAL_STORE_DIRS: &[&str] = &[
    "mcp-tokens",
    "vault",
    "pairing",
    "platforms/pairing",
    "whatsapp/session",
    "platforms/whatsapp/session",
    "matrix/store",
    "platforms/matrix/store",
    "backend_migration",
];

pub const HERMES_PROTECTED_SUBPATHS: &[&str] = &[
    "state.db",
    "sessions",
    "browser-profile",
    "webapp",
    "mcp-tokens",
    "vault",
    "pairing",
    "platforms/pairing",
    "whatsapp/session",
    "platforms/whatsapp/session",
    "matrix/store",
    "platforms/matrix/store",
    "backend_migration",
];

pub(crate) const HERMES_HOME_ROOT: &str =
    r"(?:~/\.hermes|(?:\$home|\$\{home\})/\.hermes|(?:\$hermes_home|\$\{hermes_home\}))";
pub(crate) const PATH_WORD_END: &str = r#"["\']?(?=[\s"\'`;|&<>()]|$)"#;

pub(crate) static HERMES_STORE_FILE: LazyLock<String> = LazyLock::new(|| {
    let alts = HERMES_PROTECTED_SUBPATHS
        .iter()
        .map(|sub| {
            let esc = escape(sub);
            if *sub == "state.db" {
                format!(r"{esc}(?:-wal|-shm|-journal)?")
            } else {
                format!(r#"{esc}(?:/[^\s"\'`;|&<>()]*)?"#)
            }
        })
        .collect::<Vec<_>>()
        .join("|");
    format!(r"{HERMES_HOME_ROOT}/(?:{alts}){PATH_WORD_END}")
});

pub(crate) static HERMES_STORE_ROOT: LazyLock<String> = LazyLock::new(|| {
    let alts = HERMES_PROTECTED_SUBPATHS
        .iter()
        .map(|sub| {
            let esc = escape(sub);
            if *sub == "state.db" {
                format!(r"{esc}(?:-wal|-shm|-journal)?")
            } else if *sub == "sessions" {
                format!(r"{esc}/?")
            } else {
                format!(r#"{esc}(?:/[^\s"\'`;|&<>()]*)?"#)
            }
        })
        .collect::<Vec<_>>()
        .join("|");
    format!(r"{HERMES_HOME_ROOT}/(?:{alts}){PATH_WORD_END}")
});

pub(crate) static HERMES_HOME_BARE: LazyLock<String> =
    LazyLock::new(|| format!(r"{HERMES_HOME_ROOT}/?\*?{PATH_WORD_END}"));

pub(crate) static HERMES_STORE_PATH: LazyLock<String> = LazyLock::new(|| {
    format!(
        r"(?:{}|{})",
        HERMES_STORE_FILE.as_str(),
        HERMES_HOME_BARE.as_str()
    )
});
