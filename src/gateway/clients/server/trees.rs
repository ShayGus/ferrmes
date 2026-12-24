//! The saved trees of helper agents, and the commands that need a terminal of their own.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write as _},
};

use serde_json::json;

use super::{own, pets::make_folder};
use crate::gateway::{
    busy::NONE,
    python::{NoValue, parse, strip, write_json_line},
    rules::{
        HermesError, Rule,
        live::Live,
        log::blocking,
        macros::{flow, for_python, plain},
        values::{HermesPath, Plain},
    },
};

/// The list of the trees of one chat, with one line for each tree.
const LIST: &str = "tui_gateway.server:_SPAWN_TREE_INDEX";

pub(super) const RULES: &[Rule] = &[
    flow!("tui_gateway.server:_spawn_trees_root", |call| async {
        let home = Live::name(call, "tui_gateway.server:get_hermes_home");
        let HermesPath { path } = home.call("", NONE).await?;
        make_folder(path.join("spawn-trees")).await
    }),
    flow!(
        "tui_gateway.server:_spawn_tree_session_dir",
        |call, session_id: String| async {
            let any = Live::argument(call, "session_id");
            let HermesPath { path } = own(&any, "_spawn_trees_root").call("", NONE).await?;
            let is_safe = |letter: char| letter.is_alphanumeric() || matches!(letter, '-' | '_');
            let name = session_id.chars();
            let name: String = name
                .map(|letter| if is_safe(letter) { letter } else { '_' })
                .collect();
            let name = if name.is_empty() { "unknown" } else { &name };
            make_folder(path.join(name)).await
        }
    ),
    flow!(
        "tui_gateway.server:_append_spawn_tree_index",
        |call, session_dir: HermesPath, entry: Plain| async {
            let list: String = Live::name(call, LIST).field("").await?;
            let path = session_dir.path.join(list);
            let add = move || -> io::Result<()> {
                let mut file = OpenOptions::new().append(true).create(true).open(path)?;
                let mut line = Vec::new();
                write_json_line(&mut line, &entry.0)?;
                line.push(b'\n');
                file.write_all(&line)
            };
            if let Err(error) = blocking(add).await? {
                // The list only saves time, so the tree is saved anyway.
                let error = HermesError::os(&error);
                let log = Live::name(call, "tui_gateway.server:logger");
                let line = json!(["spawn_tree index append failed: %s", error]);
                log.call::<()>("debug", line).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "tui_gateway.server:_read_spawn_tree_index",
        |call, session_dir: HermesPath| async {
            let list: String = Live::name(call, LIST).field("").await?;
            let path = session_dir.path.join(list);
            let text = match blocking(move || fs::read_to_string(path)).await? {
                Ok(text) => text,
                Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                    return Err(for_python());
                }
                Err(_) => return Ok(Vec::new()),
            };
            let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
            let mut entries = Vec::new();
            for line in text.split(['\n', '\r']).map(strip) {
                match parse(line) {
                    Ok(entry) => entries.push(entry),
                    Err(NoValue::Broken) => {}
                    Err(NoValue::OnlyPython) => return Err(for_python()),
                }
            }
            Ok(entries)
        }
    ),
    plain!("tui_gateway.server:_cli_exec_blocked", &[], |call,
                                                         argv: Vec<
        String,
    >| {
        let words: Vec<_> = argv.iter().map(|word| word.to_lowercase()).collect();
        match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            [] => Some(
                "bare `hermes` is interactive — use `/hermes chat -q …` or run `hermes` in another terminal",
            ),
            ["setup", ..] => Some("`hermes setup` needs a full terminal — run it outside the TUI"),
            ["gateway", ..] => {
                Some("`hermes gateway` is long-running — run it in another terminal")
            }
            ["sessions", "browse", ..] => Some(
                "`hermes sessions browse` is interactive — use /resume here, or run browse in another terminal",
            ),
            ["config", "edit", ..] => Some("`hermes config edit` needs $EDITOR in a real terminal"),
            _ => None,
        }
    }),
];
