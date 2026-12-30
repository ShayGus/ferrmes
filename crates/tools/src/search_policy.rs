//! The folders that a search in many folders leaves out.
//!
//! Ported from Hermes Agent v1.0.8 `agent/search_policy.py` (MIT, see `test-kit/HERMES-LICENSE`).

/// The names of folders with nothing that a person wrote: caches, copies, and what a program made or downloaded. A look
/// at the hidden files leaves them out, and rules in them do not count. They are in the order in which the call of
/// ripgrep has them.
pub const SEARCH_PRUNE_DIR_NAMES: &[&str] = &[
    ".Trash",
    ".archive",
    ".backups",
    ".cache",
    ".git",
    ".gradle",
    ".hg",
    ".m2",
    ".mypy_cache",
    ".next",
    ".nox",
    ".npm",
    ".nuget",
    ".nuxt",
    ".parcel-cache",
    ".pnpm-store",
    ".pytest_cache",
    ".ruff_cache",
    ".svelte-kit",
    ".svn",
    ".tox",
    ".turbo",
    ".venv",
    ".yarn",
    "__pycache__",
    "backup",
    "backups",
    "build",
    "coverage",
    "dist",
    "dist-packages",
    "node_modules",
    "out",
    "site-packages",
    "target",
    "third_party",
    "vendor",
    "venv",
];
