//! Same-string download-then-run detection and heredoc scan source selection.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/fetch_exec.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::collections::HashMap;
use std::sync::LazyLock;

use ferrmes_redact::pattern::{Flags, Found};
use ferrmes_redact::python::is_space;

use crate::detection::patterns::SHELL_NAMES;
use crate::detection::pipe_launchers::{PIPE_PATH_PREFIX_RE, launcher_wrappers_re};
use crate::detection::shell_heredoc::mask_heredoc_bodies_for_shell_scan;
use crate::re::Re;

const H: &str = r"[^\S\n]";
const TERMINATOR: &str = r#"(?=[\s;&|)`'\"]|$)"#;
const SCRIPT_INTERPRETERS_RE: &str = r"python[0-9.]*+|perl|ruby|node|php|pwsh|powershell|cmd";
static FETCH_RE: LazyLock<Re> =
    LazyLock::new(|| Re::with(r"\b(?:curl|wget)\b", Flags::IGNORE_CASE));

static CAT_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"\bcat\b"));

static SEGMENT_END_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"[\n;&|]"));

static TARGET_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::with(
        r#"(?:\s-[a-z]*o\s*+|\s--output(?:-document)?(?:=|\s++)|>[>|]?\s*+)['\"]?([^\s;&|<>'\"`()]++)"#,
        Flags::IGNORE_CASE,
    )
});

static REDIRECT_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"\d*+[<>]++&?+\s*+[^\s<>]*+"));

static ARGS_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"(?:[^\n;&|)`]|(?<=[<>])&)*+"));

static STDIN_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"(?<![<\S])0?<(?![<(&])\s*+([^\s<>]++)"));

static LOOKUP_ONLY_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::with(
        r"\bcommand(?:\s+-[a-uw-zA-UW-Z]+)*\s+-[a-zA-Z]*[vV]",
        Flags::IGNORE_CASE,
    )
});

static CURL_REMOTE_NAME_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"\s(?:-([A-Za-z]++)|--remote-name(?:-all)?)(?=\s|$)"));

static URL_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::with(
        r#"(?<![a-z0-9+.-])[a-z][a-z0-9+.-]*+://[^\s;&|<>'\"`()]++"#,
        Flags::IGNORE_CASE,
    )
});

static PS_READ_RUN_RE: LazyLock<Re> = LazyLock::new(|| {
    let read = |name| {
        format!(
            r#"\b(?:gc|get-content|cat|type)(?:[^\S\n]++-\w++)*+[^\S\n]++['\"]?(?P<{name}>[^\s;&|<>'\"`()]++)"#
        )
    };
    Re::with(
        &format!(
            concat!(
                r#"\b(?:iex|invoke-expression)\b(?:[^\S\n]++-command\b)?(?:[($'\"]|[^\S\n])*+{iex}"#,
                r#"|\[scriptblock\]::create\((?:[($'\"]|[^\S\n])*+{block}"#,
                r#"|{piped}['\"]?(?:[^\S\n]++-\w++)*+[^\S\n]*+\|[^\S\n]*+(?:iex|invoke-expression)\b"#,
                r#"|(?<=[\"'{{;(])[^\S\n]*+[.&][^\S\n]++['\"]?(?P<sourced>[^\s;&|<>'\"`()]++)"#,
            ),
            iex = read("iex"),
            block = read("block"),
            piped = read("piped"),
        ),
        Flags::IGNORE_CASE,
    )
});

static STDIN_FLAG_RE: LazyLock<Re> =
    LazyLock::new(|| Re::whole(r"-[a-zA-Z]*s[a-zA-Z]*", Flags::NONE));

macro_rules! whole {
    ($pattern:expr) => {{
        static RE: LazyLock<Re> = LazyLock::new(|| Re::whole($pattern, Flags::NONE));
        &*RE
    }};
}

/// The flags that only check the syntax of a script.
fn check_flag(tool: &str, shell: bool) -> Option<&'static Re> {
    if shell {
        return Some(whole!(r"-[vx]*+n[nvx]*+"));
    }
    match tool {
        "node" => Some(whole!(r"-c|--check")),
        "ruby" => Some(whole!(r"-w?c[cw]*+")),
        "php" => Some(whole!(r"-l")),
        _ => None,
    }
}

/// The options whose next word is their value.
fn value_flag(tool: &str, shell: bool) -> Option<&'static Re> {
    if shell {
        return Some(whole!(r"[-+][a-zA-Z]*[oO]"));
    }
    if tool.starts_with("python") {
        return Some(whole!(r"-[WX]"));
    }
    match tool {
        "node" => Some(whole!(r"-r|--require|--import")),
        "ruby" => Some(whole!(r"-[rI]")),
        "pwsh" | "powershell" => Some(whole!(r"(?i:-(?:ep|ex\w*|w\w*|config\w*))")),
        _ => None,
    }
}

fn option_word(tool: &str, shell: bool) -> &'static Re {
    if shell {
        whole!(r"[-+]\S*")
    } else if tool == "cmd" {
        whole!(r"/\S*|(?i:call)")
    } else {
        whole!(r"-\S*")
    }
}

fn split_words(text: &str) -> Vec<&str> {
    text.split(is_space)
        .filter(|word| !word.is_empty())
        .collect()
}

fn base_name(path: &str) -> &str {
    let trimmed = path.trim_end_matches('/');
    trimmed.rsplit('/').next().unwrap_or(trimmed)
}

pub(crate) struct DownloadThenRunMatcher {
    writer_re: &'static LazyLock<Re>,
    shell_names: &'static [&'static str],
    run_re: Re,
    read_run_re: Re,
}

impl DownloadThenRunMatcher {
    #[must_use]
    pub(crate) fn new_fetch(shell_names: &'static [&'static str]) -> Self {
        Self::new(shell_names, &FETCH_RE)
    }

    fn new(shell_names: &'static [&'static str], writer_re: &'static LazyLock<Re>) -> Self {
        let sn = shell_names.join("|");
        let lw = launcher_wrappers_re(H);
        let pp = PIPE_PATH_PREFIX_RE;
        let si = SCRIPT_INTERPRETERS_RE;
        let start = format!(
            r"[;&|\n(]\s*+(?:(?:[{{!]|if|then|do|else|elif|while|until){H}++)*+(?:\w++=\S*+{H}++)*+"
        );
        let carrier = format!(
            r#"(?:['\"]?{pp}(?:{sn}|pwsh|powershell|cmd|su)(?:\.exe)?['\"]?(?:{H}++[^\s'\";&|)`]++)*?{H}++[-/](?:[a-z]*c|command){H}++['\"]{H}*+{lw})?"#
        );
        let run = format!(
            concat!(
                r#"{start}{lw}{carrier}(?:(?P<prog>['\"]?{pp}(?P<tool>{sn}|{si})(?:\.exe)?['\"]?){H}++"#,
                r"(?P<flags>(?:-\S++{H}++)*+)(?:<{H}*+)?|(?:source|\.|call){H}++)?",
                r#"['\"]?(?:\./)?(?P<file>[^\s;&|<>'\"`()]++){TERMINATOR}"#,
            ),
            start = start,
            lw = lw,
            carrier = carrier,
            pp = pp,
            sn = sn,
            si = si,
            H = H,
            TERMINATOR = TERMINATOR,
        );
        let read = r#"(?:\$\(\s*+(?:cat\s++|<\s*+)|`\s*+cat\s++|<\(\s*+cat\s++)['\"]?(?:\./)?(?P<file>[^\s;&|<>'\"`()]++)"#;
        let tool = |name| format!(r#"['\"]?{pp}(?P<{name}>{sn}|{si})(?:\.exe)?['\"]?"#);
        let read_run = format!(
            concat!(
                r#"{start}{lw}{carrier}(?:(?:(?:eval|source|\.|{rtool}(?P<rflags>(?:{H}++(?![$`<'\"])[^\s;&|)`]++)*?)){H}++)?"#,
                r#"['\"]?{read}|cat{H}++['\"]?(?:\./)?(?P<piped>[^\s;&|<>'\"`()]++)['\"]?{H}*+\|(?!\|)&?\s*+"#,
                r"{lw}{ptool}{TERMINATOR}(?P<pargs>(?:{H}++[^\s;&|)`]++)*+))",
            ),
            start = start,
            lw = lw,
            carrier = carrier,
            rtool = tool("rtool"),
            ptool = tool("ptool"),
            read = read,
            H = H,
            TERMINATOR = TERMINATOR,
        );
        Self {
            writer_re,
            shell_names,
            run_re: Re::with(&run, Flags::IGNORE_CASE),
            read_run_re: Re::with(&read_run, Flags::IGNORE_CASE),
        }
    }

    fn is_shell(&self, tool: &str) -> bool {
        self.shell_names.contains(&tool)
    }

    /// The options, and the words from the operand on.
    fn split_args<'w>(&self, tool: &str, words: &[&'w str]) -> (Vec<&'w str>, Vec<&'w str>) {
        let shell = self.is_shell(tool);
        let (option, value) = (option_word(tool, shell), value_flag(tool, shell));
        let mut flags = Vec::new();
        let mut i = 0;
        while let Some(word) = words.get(i).filter(|word| option.is_match(word)) {
            flags.push(*word);
            i += if value.is_some_and(|value| value.is_match(word)) {
                2
            } else {
                1
            };
        }
        (flags, words.get(i..).unwrap_or_default().to_vec())
    }

    fn check_only(&self, tool: &str, flags: &[&str]) -> bool {
        check_flag(tool, self.is_shell(tool))
            .is_some_and(|check| !flags.is_empty() && flags.iter().all(|flag| check.is_match(flag)))
    }

    /// `bash -o pipefail job.sh`: the real operand.
    fn operand_ran(&self, run: &Found<'_>, text: &str, targets: &Targets) -> bool {
        let (Some(tool), Some(prog)) = (run.named("tool"), run.named("prog")) else {
            return false;
        };
        let tool = tool.as_str().to_lowercase();
        let args = ARGS_RE
            .match_at(text, prog.end())
            .map_or("", |args| &text[args.place(0)]);
        let cleaned = REDIRECT_RE.replace_all(args, |_| " ".to_owned());
        let (flags, rest) = self.split_args(&tool, &split_words(&cleaned));
        let stdin = STDIN_RE.find(args, 0).and_then(|stdin| stdin.get(1));
        let Some(operand) = rest.first().copied().or(stdin.map(|file| file.as_str())) else {
            return false;
        };
        if self.check_only(&tool, &flags) {
            return false;
        }
        let operand = operand.trim_matches(['\'', '"']).replace('\\', "/");
        targets.written_before(&operand, run.place(0).start)
    }

    /// `bash -n <(cat f)`, `cat f | bash -n` and `cat f | python3 -m json.tool` don't run f.
    fn runs_content(&self, read: &Found<'_>) -> bool {
        let either = |a, b| {
            read.named(a)
                .or_else(|| read.named(b))
                .map_or("", |part| part.as_str())
        };
        let tool = either("rtool", "ptool").to_lowercase();
        let cleaned = REDIRECT_RE.replace_all(either("rflags", "pargs"), |_| " ".to_owned());
        let (flags, rest) = self.split_args(&tool, &split_words(&cleaned));
        if self.check_only(&tool, &flags) {
            return false;
        }
        rest.is_empty()
            || read.named("piped").is_some()
                && flags.iter().any(|flag| {
                    *flag == "-" || (self.is_shell(&tool) && STDIN_FLAG_RE.is_match(flag))
                })
    }

    /// The written files, and where the writing of each one ends.
    fn targets(&self, text: &str) -> Targets {
        let mut targets = Targets {
            ends: HashMap::new(),
            text_len: text.len(),
        };
        let mut pos = 0;
        while let Some(fetch) = self.writer_re.find(text, pos).map(|fetch| fetch.place(0)) {
            let seg_end = SEGMENT_END_RE
                .find(text, fetch.end)
                .map_or(text.len(), |end| end.place(0).start);
            let segment = &text[..seg_end];
            let mut at = fetch.end;
            while let Some(target) = TARGET_RE.find(segment, at) {
                at = target.place(0).end;
                if let Some(file) = target.get(1) {
                    targets.add(base_name(file.as_str()), at);
                }
            }
            if text[fetch.clone()].to_lowercase() == "curl" && uses_remote_name(segment, fetch.end)
            {
                let mut at = fetch.end;
                while let Some(url) = URL_RE.find(segment, at).map(|url| url.place(0)) {
                    at = url.end;
                    let path = segment[url].split(['?', '#']).next().unwrap_or_default();
                    let name = base_name(path);
                    if !name.is_empty() {
                        targets.add(name, seg_end);
                    }
                }
            }
            pos = seg_end;
        }
        targets
    }

    /// True if `text` downloads (or via `cat`, writes) a file and executes it later in the same string.
    #[must_use]
    pub(crate) fn is_match(&self, text: &str) -> bool {
        let targets = self.targets(text);
        let Some(&first) = targets.ends.values().min() else {
            return false;
        };
        let mut at = first;
        while let Some(run) = self.run_re.find(text, at) {
            let place = run.place(0);
            let part = |name| run.named(name).map_or("", |part| part.as_str());
            let prog = part("prog").trim_matches(['\'', '"']);
            let tool = part("tool").to_lowercase();
            let ran = (prog.contains('/') && targets.written_before(prog, place.start))
                || (targets.written_before(part("file"), place.start)
                    && !self.check_only(&tool, &split_words(part("flags"))))
                || self.operand_ran(&run, text, &targets);
            if ran && !LOOKUP_ONLY_RE.is_match(&text[place.clone()]) {
                return true;
            }
            at = place.end;
        }
        let mut at = first;
        while let Some(read) = self.read_run_re.find(text, at) {
            let place = read.place(0);
            let file = read
                .named("file")
                .or_else(|| read.named("piped"))
                .map_or("", |file| file.as_str());
            if targets.written_before(file, place.start) && self.runs_content(&read) {
                return true;
            }
            at = place.end;
        }
        let mut at = first;
        while let Some(read) = PS_READ_RUN_RE.find(text, at) {
            let place = read.place(0);
            let file = ["iex", "block", "piped", "sourced"]
                .into_iter()
                .find_map(|name| read.named(name))
                .map_or("", |file| file.as_str())
                .replace('\\', "/");
            if targets.written_before(&file, place.start) {
                return true;
            }
            at = place.end;
        }
        false
    }
}

fn uses_remote_name(segment: &str, from: usize) -> bool {
    let mut at = from;
    while let Some(option) = CURL_REMOTE_NAME_RE.find(segment, at) {
        if option
            .get(1)
            .is_none_or(|short| short.as_str().contains('O'))
        {
            return true;
        }
        at = option.place(0).end;
    }
    false
}

struct Targets {
    ends: HashMap<String, usize>,
    text_len: usize,
}

impl Targets {
    fn add(&mut self, name: &str, end: usize) {
        self.ends.entry(name.to_owned()).or_insert(end);
    }

    /// A file that nothing wrote counts as written at the end of the text.
    fn written_before(&self, path: &str, at: usize) -> bool {
        at >= self
            .ends
            .get(base_name(path))
            .copied()
            .unwrap_or(self.text_len)
    }
}

static CAT_WRITER: LazyLock<DownloadThenRunMatcher> =
    LazyLock::new(|| DownloadThenRunMatcher::new(SHELL_NAMES, &CAT_RE));

/// Body-dropped copies, plus the raw command when floors or when a dropped `cat` body's file runs
/// later in the string.
#[must_use]
pub(crate) fn heredoc_scan_sources(command: &str, floors: bool) -> Vec<String> {
    let data_dropped = mask_heredoc_bodies_for_shell_scan(command, false);
    let code_dropped = mask_heredoc_bodies_for_shell_scan(command, true);
    let mut out = Vec::new();
    let mut push_unique = |s: String| {
        if !out.contains(&s) {
            out.push(s);
        }
    };
    if floors {
        push_unique(data_dropped);
        push_unique(code_dropped);
        push_unique(command.to_owned());
        return out;
    }
    let runs_written = data_dropped != command && CAT_WRITER.is_match(&data_dropped);
    push_unique(data_dropped);
    push_unique(code_dropped);
    if runs_written {
        push_unique(command.to_owned());
    }
    out
}
