//! Launcher option table for the pipe-to-shell sink and fetch-exec matchers.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/pipe_launchers.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::sync::LazyLock;

pub(crate) const PIPE_LAUNCHER_VALUE_FLAGS: &[(&str, &str, &[&str])] = &[
    (
        "sudo",
        "ugUCDhpRrtT",
        &[
            "user",
            "group",
            "other-user",
            "close-from",
            "chdir",
            "host",
            "prompt",
            "role",
            "type",
            "command-timeout",
            "chroot",
        ],
    ),
    ("doas", "uC", &[]),
    ("env", "uCa", &["unset", "chdir", "argv0"]),
    ("exec", "a", &[]),
    ("command", "", &[]),
    ("nohup", "", &[]),
    ("nice", "n", &["adjustment"]),
    ("time", "fo", &["format", "output"]),
    ("timeout", "sk", &["signal", "kill-after"]),
    ("stdbuf", "ioe", &["input", "output", "error"]),
    ("busybox", "", &[]),
    ("setsid", "", &[]),
    (
        "ionice",
        "cnpPu",
        &["class", "classdata", "pid", "pgid", "uid"],
    ),
];

pub(crate) fn pipe_launcher_re(name: &str, short: &str, long_opts: &[&str], ws: &str) -> String {
    let mut parts = Vec::new();
    if !short.is_empty() {
        parts.push(format!(
            r"(?-i:-[^\W{short}\d-]*+[{short}]){ws}++[^\s|;&<>]++"
        ));
    }
    if !long_opts.is_empty() {
        parts.push(format!(r"--(?:{}){ws}++[^\s|;&<>]++", long_opts.join("|")));
    }
    let duration = r"(?:infinity|\d++(?:\.\d++)?(?:e\d++)?|\.\d++)[smhd]?(?=\s)";
    parts.push(r"-[^\s|;&<>]++".to_owned());
    parts.push(r"\w++=[^\s|;&<>]*+".to_owned());
    parts.push(duration.to_owned());
    let args = parts.join("|");
    format!(r"{name}(?:{ws}++(?>{args}))*+")
}

pub(crate) const PIPE_PATH_PREFIX_RE: &str = r"(?>(?:[a-zA-Z]:)?(?:[.\w~-]*+[/\\])*+)";

pub(crate) fn launcher_wrappers_re(ws: &str) -> String {
    let launchers = PIPE_LAUNCHER_VALUE_FLAGS
        .iter()
        .map(|&(name, short, long_opts)| pipe_launcher_re(name, short, long_opts, ws))
        .collect::<Vec<_>>()
        .join("|");
    format!(r"(?>{PIPE_PATH_PREFIX_RE}(?:{launchers}){ws}++)*+")
}

pub(crate) static PIPE_WRAPPERS_RE: LazyLock<String> =
    LazyLock::new(|| launcher_wrappers_re(r"\s"));
