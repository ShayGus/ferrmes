//! Whether there is enough free memory for a screen: `bots.desktop.resources`.

use std::{collections::HashMap, path::Path};

use ferrmes_commands::function;
use serde::{Deserialize, Serialize};

use super::{is_number, read, settings};
use crate::{
    loose::split_lines,
    python::{strip, whole_number, words},
    rules::{
        Call, Rule,
        live::Live,
        values::{HermesPath, Record},
    },
    step::{Step, new},
};

const MIB: i64 = 1024 * 1024;
const LEAST: i64 = 1536;

#[derive(Default, Deserialize, Serialize)]
pub(super) struct Memory {
    #[serde(rename = "available_mb")]
    pub free: Option<i64>,
    #[serde(rename = "limit_mb")]
    pub limit: Option<i64>,
}

pub const RULES: &[Rule] = &[
    function!("bots.desktop.resources:memory_info", |call| {
        memory(&near(&call))
            .await
            .map(|memory| new("bots.desktop.resources:MemoryInfo", (), memory))
    }),
    function!("bots.desktop.resources:min_free_mb", |call| {
        least(&near(&call)).await
    }),
    function!("bots.desktop.resources:memory_blocker", |call| {
        let (memory, need): (Option<Record<Memory>>, Option<i64>) =
            (call.get("info")?, call.get("need")?);
        blocker(&near(&call), memory, need).await
    }),
];

fn near(call: &Call) -> Live<'_> {
    Live::name(call, "bots.desktop.resources:_MEMINFO")
}

async fn path_of(near: &Live<'_>, name: &str) -> Step<HermesPath> {
    let path = near.other(&format!("bots.desktop.resources:{name}"));
    path.field("").await
}

/// The number in a file. A word such as `max` is none.
fn number(file: &Path) -> Option<i64> {
    read(file).filter(|text| is_number(text))?.parse().ok()
}

/// The number after a name in a list such as `memory.stat`.
fn number_of(file: &Path, name: &str) -> Option<i64> {
    let text = read(file)?;
    let line = split_lines(&text).into_iter().find_map(|line| {
        let (key, number) = line.split_once(' ')?;
        (key == name).then_some(number)
    });
    strip(line?).parse().ok()
}

/// The numbers of the whole computer, in bytes.
fn of_computer(file: &Path) -> HashMap<String, i64> {
    let text = read(file).unwrap_or_default();
    let numbers = split_lines(&text).into_iter().filter_map(|line| {
        let (key, rest) = line.split_once(':')?;
        let count = words(rest).next().filter(|word| is_number(word))?;
        Some((key.to_owned(), count.parse::<i64>().ok()? * 1024))
    });
    numbers.collect()
}

async fn memory(near: &Live<'_>) -> Step<Memory> {
    let computer = of_computer(&path_of(near, "_MEMINFO").await?.path);
    let folder = path_of(near, "_CGROUP_V2").await?.path;
    let mut limit = number(&folder.join("memory.max"));
    let mut used = number(&folder.join("memory.current"));
    // The kernel can take back the memory of files that nobody reads now.
    let mut spare = number_of(&folder.join("memory.stat"), "inactive_file");
    if limit.is_none() && used.is_none() {
        let folder = path_of(near, "_CGROUP_V1").await?.path;
        // Without a limit it is a very large number.
        limit = number(&folder.join("memory.limit_in_bytes")).filter(|limit| *limit < 1 << 60);
        used = number(&folder.join("memory.usage_in_bytes"));
        spare = number_of(&folder.join("memory.stat"), "total_inactive_file");
    }
    let used = used.map(|used| match spare {
        Some(spare) if spare != 0 => (used - spare).max(0),
        _ => used,
    });
    let own = limit.zip(used).map(|(limit, used)| limit - used);
    let free = [computer.get("MemAvailable").copied(), own];
    let limit = limit.or_else(|| computer.get("MemTotal").copied());
    Ok(Memory {
        free: free
            .into_iter()
            .flatten()
            .min()
            .map(|free| free.div_euclid(MIB).max(0)),
        limit: limit.map(|limit| limit.div_euclid(MIB)),
    })
}

/// How much must be free. 0 is no limit.
async fn least(near: &Live<'_>) -> Step<i64> {
    let settings = settings(near).await?;
    let least = settings.get("min_free_memory_mb");
    Ok(least.map_or(LEAST, |least| whole_number(least).unwrap_or(LEAST).max(0)))
}

/// Why the screen must not start now. When nobody knows how much is free, it can start.
async fn blocker(
    near: &Live<'_>,
    memory: Option<Record<Memory>>,
    need: Option<i64>,
) -> Step<Option<String>> {
    let need = match need {
        Some(need) => need,
        None => {
            near.function("bots.desktop.resources:min_free_mb", ())
                .await?
        }
    };
    if need == 0 {
        return Ok(None);
    }
    let memory = match memory {
        Some(memory) => memory.fields,
        None => {
            let read = near.other("bots.desktop.resources:memory_info");
            read.call::<Record<Memory>>("", ()).await?.fields
        }
    };
    let Some(free) = memory.free.filter(|free| *free < need) else {
        return Ok(None);
    };
    let limit = memory.limit.filter(|limit| *limit != 0);
    let limit = limit.map(|limit| format!(" of {limit} MB"));
    let limit = limit.unwrap_or_default();
    Ok(Some(format!(
        "Not enough free memory for a desktop: {free} MB available{limit}, {need} MB needed \
         (bot_desktop.min_free_memory_mb)"
    )))
}
