//! What a terminal offers after `/`: the commands and the skills that fit to the typed letters.

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use super::{
    super::{
        loose::{to_text, whole},
        step::{Step, each, except, new, read_each},
    },
    commands::VERBOSE,
};
use crate::gateway::{
    python::{strip, words},
    rules::{
        Rule,
        live::Live,
        values::{Set, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.command_discovery:slash_completions", |call| {
        let any = Live::name(&call, "agent.skill_commands:__dict__");
        let typed: String = call.get("text")?;
        let scope = Live::optional(&call, "scope");
        offers(&any, &typed, scope.as_ref()).await
    })
    .alone(),
    function!(
        "tui_gateway.command_discovery:_rank_slash_completions",
        |call| {
            let asked = Asked {
                usage: Live::argument(&call, "usage"),
                origin: Live::argument(&call, "origin_of"),
                score: Live::optional(&call, "score_of"),
                commands: Live::optional(&call, "registry_command_names"),
            };
            asked
                .ranked(&Live::argument(&call, "items"), call.get("browsing")?)
                .await
        }
    ),
    function!(
        "tui_gateway.command_discovery:_details_completions",
        |call| {
            let typed: String = call.get("text")?;
            let command: String = call.get("command")?;
            Step::Ok(for_details(&typed, &command))
        }
    ),
    function!(
        "tui_gateway.command_discovery:_tui_verbose_mode_completions",
        |call| {
            let typed: String = call.get("text")?;
            Step::Ok(for_verbose(&typed))
        }
    ),
    function!("tui_gateway.slash_fuzzy:tokenize_search_text", |call| {
        let value: String = call.get("value")?;
        Step::Ok(parts(&value))
    }),
    function!(
        "tui_gateway.slash_fuzzy:normalize_slash_search_query",
        |call| {
            let query: String = call.get("query")?;
            Step::Ok(search_word(&query))
        }
    ),
    function!(
        "tui_gateway.slash_fuzzy:score_slash_completion_item",
        |call| {
            let item: Map<String, Value> = call.get("item")?;
            let query: String = call.get("query")?;
            let field = |name: &str| item.get(name).map_or_default(to_text);
            let score = score(&field("text"), &field("meta"), &query);
            Step::Ok(score.map_or_else(|| json!({"$float": "inf"}), |score| json!(score)))
        }
    ),
];

/// The most commands and the most skills in one list.
const MOST: usize = 30;

/// How a person uses a skill, and where it came from.
#[derive(Default)]
pub(super) struct Skills {
    used: Map<String, Value>,
    built_in: HashSet<String>,
    from_hub: HashSet<String>,
}

impl Skills {
    /// It is `tui_gateway.command_discovery:_skill_usage_lookup` of Hermes. Without the files, no skill was used.
    pub(super) async fn read(any: &Live<'_>) -> Step<Self> {
        let read = async {
            let used = any.function("tools.skill_usage:load_usage", ()).await?;
            let names = async |function| {
                let names: Set<String> = any.function(function, ()).await?;
                Step::Ok(names.items.into_iter().collect())
            };
            Ok(Self {
                used,
                built_in: names("tools.skill_usage:_read_bundled_names").await?,
                from_hub: names("tools.skill_usage:_read_hub_installed_names").await?,
            })
        };
        Ok(except(read.await)?.unwrap_or_else(|error| {
            tracing::debug!("skill usage lookup unavailable: {}", error.text());
            Self::default()
        }))
    }

    pub(super) fn uses(&self, name: &str) -> i64 {
        let record = self.used.get(name).and_then(Value::as_object);
        let record = record.into_iter();
        let numbers = record.flat_map(|record| {
            ["use_count", "view_count", "patch_count"].map(|kind| record.get(kind).map_or(0, whole))
        });
        numbers.sum()
    }

    pub(super) fn origin(&self, name: &str) -> &'static str {
        if self.from_hub.contains(name) {
            "hub"
        } else if self.built_in.contains(name) {
            "bundled"
        } else {
            "local"
        }
    }
}

struct Offer {
    text: String,
    display: String,
    meta: String,
    is_skill: bool,
    /// How well it fits. A lower number fits better.
    score: Option<u8>,
}

impl Offer {
    /// The name without `/`, as the lists of the skills have it.
    fn name(&self) -> String {
        name_of(&self.text)
    }

    fn shown(&self) -> Value {
        let kind = if self.is_skill { "skill" } else { "command" };
        json!({"text": self.text, "display": self.display, "meta": self.meta, "kind": kind})
    }
}

fn name_of(command: &str) -> String {
    strip(command).trim_start_matches('/').to_lowercase()
}

async fn offers(any: &Live<'_>, typed: &str, scope: Option<&Live<'_>>) -> Step<Value> {
    if !typed.starts_with('/') {
        return Ok(json!({"items": []}));
    }
    let book = async {
        let copy = async |function| {
            let all = any.made_by(function, ()).await?;
            any.other("builtins:dict").part_of("", [all]).await
        };
        Step::Ok((
            copy("agent.skill_commands:get_interactive_skill_commands").await?,
            copy("agent.skill_bundles:get_skill_bundles").await?,
        ))
    };
    let (skills, bundles) = match scope {
        Some(scope) => scope.hold("", book).await?,
        None => book.await?,
    };
    let finder = Finder::new(any, &skills, &bundles).await?;
    let mut found = finder.find(typed).await?;
    let last = typed.rsplit(' ').next().unwrap_or(typed);
    if last.starts_with('/') {
        if !typed.contains(' ') && typed.chars().count() > 1 {
            let all = finder.find("/").await?;
            found = fitting(found, all, &search_word(typed));
        }
        let use_of_skills = Skills::read(any).await?;
        found = ranked(any, found, &use_of_skills, typed == "/").await?;
    } else {
        found.truncate(MOST);
    }
    let mut items: Vec<_> = found.iter().map(Offer::shown).collect();
    for (command, meta) in EXTRA {
        let is_there = found.iter().any(|offer| offer.text == command);
        if command.starts_with(&typed.to_lowercase()) && !is_there {
            items.push(command_of_terminal(command, meta));
        }
    }
    items.extend(for_verbose(typed));
    let after_space = typed.rfind(' ').map(|end| typed[..=end].chars().count());
    if let Some(details) = for_details(typed, DETAILS) {
        // Each text brings its own space when the person typed none.
        let has_more = typed.chars().count() > DETAILS.len();
        let start = if has_more {
            after_space.unwrap_or_default()
        } else {
            typed.chars().count()
        };
        return Ok(json!({"items": details, "replace_from": start}));
    }
    Ok(json!({"items": items, "replace_from": after_space.unwrap_or(1)}))
}

/// The commands that only a terminal has.
const EXTRA: [(&str, &str); 2] = [
    ("/logs", "Show recent gateway log lines"),
    (
        "/mouse",
        "Set mouse tracking preset [on|off|toggle|wheel|buttons|all]",
    ),
];

fn command_of_terminal(command: &str, meta: &str) -> Value {
    json!({"text": command, "display": command, "meta": meta, "kind": "command"})
}

/// What finds the commands that begin with the typed letters. It is the same as in the command line of Hermes.
struct Finder<'a> {
    list: Live<'a>,
    /// The names of the skills and of the groups of skills, without `/`.
    skills: HashSet<String>,
}

impl<'a> Finder<'a> {
    async fn new(any: &Live<'a>, skills: &Live<'a>, bundles: &Live<'a>) -> Step<Self> {
        let class = any.other("hermes_cli.commands_completion:SlashCommandCompleter");
        let providers = json!({
            "skill_commands_provider": skills.part("copy").await?,
            "skill_bundles_provider": bundles.part("copy").await?,
        });
        let list = class.part_of_named("", (), providers).await?;
        let mut names: Vec<String> = any.function("builtins:list", [skills]).await?;
        names.extend(
            any.function::<Vec<String>>("builtins:list", [bundles])
                .await?,
        );
        let names = names.iter().map(|name| name.trim_start_matches('/'));
        let skills = names.map(str::to_lowercase).collect();
        Ok(Self { list, skills })
    }

    async fn find(&self, typed: &str) -> Step<Vec<Offer>> {
        type Found = Vec<Tuple<(String, Value, Value)>>;
        let place = (typed, typed.chars().count());
        let document = new("prompt_toolkit.document:Document", place, json!({}));
        let found = (document, Value::Null);
        let found = self.list.part_of("get_completions", found).await?;
        let found: Found = read_each(&found, &["text", "display", "display_meta"]).await?;
        let offers = found.into_iter().map(|Tuple { items }| {
            let (text, display, meta) = items;
            let is_skill = self.skills.contains(&name_of(&text));
            Offer {
                display: written(&display).unwrap_or_else(|| text.clone()),
                meta: written(&meta).unwrap_or_default(),
                text,
                is_skill,
                score: None,
            }
        });
        Ok(offers.collect())
    }
}

/// The letters of a text with colours. `None` when it has no part.
fn written(text: &Value) -> Option<String> {
    let parts = text.as_array().filter(|parts| !parts.is_empty())?;
    let parts = parts.iter().filter_map(|part| part["$tuple"].as_array());
    // Some parts are only signs for the terminal.
    let is_shown = |part: &&Vec<Value>| {
        let style = part.first().and_then(Value::as_str);
        !style.is_some_and(|style| style.contains("[ZeroWidthEscape]"))
    };
    let parts = parts.filter(is_shown);
    Some(parts.filter_map(|part| part.get(1)?.as_str()).collect())
}

/// The commands that begin with the word, and those that have it in their name or in their description. It is
/// `tui_gateway.slash_fuzzy:fuzzy_rank_slash_items` of Hermes.
fn fitting(found: Vec<Offer>, all: Vec<Offer>, word: &str) -> Vec<Offer> {
    let known: HashSet<_> = found
        .iter()
        .map(|offer| strip(&offer.text).to_owned())
        .collect();
    let others = all
        .into_iter()
        .filter(|offer| !known.contains(strip(&offer.text)));
    let fits = |mut offer: Offer| {
        offer.score = Some(score(&offer.text, &offer.meta, word)?);
        Some(offer)
    };
    let mut fitting: Vec<_> = found.into_iter().chain(others).filter_map(fits).collect();
    fitting.sort_by_key(|offer| offer.score);
    fitting
}

/// 0 is the same name, 1 is the start of a name, 2 is a part of it. The description gives 3 more.
/// It is `tui_gateway.slash_fuzzy:_score_fields` of Hermes.
fn score(name: &str, meta: &str, word: &str) -> Option<u8> {
    let of = |text: &str| {
        let parts = parts(text);
        let has = |is_fit: &dyn Fn(&str) -> bool| parts.iter().any(|part| is_fit(part));
        let slash = |part: &str| format!("/{part}");
        if has(&|part| part == word || slash(part) == word) {
            Some(0)
        } else if has(&|part| part.starts_with(word) || slash(part).starts_with(word)) {
            Some(1)
        } else {
            has(&|part| part.contains(word)).then_some(2)
        }
    };
    let name = of(strip(name).trim_start_matches('/'));
    let meta = of(meta).map(|score| score + 3);
    name.or(meta)
}

/// The text in small letters, and then each word of it.
fn parts(text: &str) -> Vec<String> {
    let text = text.to_lowercase();
    let is_end = |letter: char| !letter.is_ascii_lowercase() && !letter.is_ascii_digit();
    let words = text.split(is_end).filter(|word| !word.is_empty());
    let words: Vec<_> = words.map(str::to_owned).collect();
    [vec![text], words].concat()
}

fn search_word(typed: &str) -> String {
    name_of(typed)
}

/// The best commands and the best skills. While the person only looks, a skill of Hermes that they never used does not
/// show.
async fn ranked(
    any: &Live<'_>,
    offers: Vec<Offer>,
    use_of_skills: &Skills,
    is_looking: bool,
) -> Step<Vec<Offer>> {
    let (mut skills, commands): (Vec<_>, Vec<_>) =
        offers.into_iter().partition(|offer| offer.is_skill);
    skills.retain(|offer| {
        let name = offer.name();
        !is_looking || use_of_skills.origin(&name) != "bundled" || use_of_skills.uses(&name) > 0
    });
    skills.sort_by_cached_key(|offer| {
        let name = offer.name();
        (offer.score, -use_of_skills.uses(&name), name)
    });
    skills.truncate(MOST);
    let known = if is_looking {
        known_commands(any).await?
    } else {
        HashSet::new()
    };
    let mut commands = shortest(commands, |offer| known.contains(&offer.name()));
    commands.append(&mut skills);
    Ok(commands)
}

async fn known_commands(any: &Live<'_>) -> Step<HashSet<String>> {
    let known = any.other("hermes_cli.commands:GATEWAY_KNOWN_COMMANDS");
    let known: Set<String> = known.field("").await?;
    Ok(known.items.into_iter().collect())
}

/// All commands that always show, and then some of the others.
fn shortest<T>(commands: Vec<T>, is_always_shown: impl Fn(&T) -> bool) -> Vec<T> {
    let (mut shown, others): (Vec<_>, Vec<_>) = commands.into_iter().partition(is_always_shown);
    shown.extend(others.into_iter().take(MOST));
    shown
}

/// The same choice for other code of Hermes. It gives functions that know the skills.
struct Asked<'a> {
    usage: Live<'a>,
    origin: Live<'a>,
    score: Option<Live<'a>>,
    commands: Option<Live<'a>>,
}

impl Asked<'_> {
    async fn ranked(self, all: &Live<'_>, is_looking: bool) -> Step<Vec<Map<String, Value>>> {
        let items: Vec<Map<String, Value>> = all.field("").await?;
        let name = |item: &Map<String, Value>| name_of(&item.get("text").map_or_default(to_text));
        let is_skill =
            |item: &Map<String, Value>| item.get("kind").is_some_and(|kind| kind == "skill");
        // The function can know an item by its identity, so it gets the items of Python.
        let scores: Vec<Value> = match &self.score {
            Some(score) => each(score, all).await?.field("").await?,
            None => vec![Value::Null; items.len()],
        };
        let is_scored_skill = |(item, _): &(Map<String, Value>, Value)| is_skill(item);
        let (skills, commands): (Vec<_>, Vec<_>) =
            items.into_iter().zip(scores).partition(is_scored_skill);
        let (skills, scores): (Vec<_>, Vec<_>) = skills.into_iter().unzip();
        let commands = commands.into_iter().map(|(item, _)| item).collect();
        let names: Vec<_> = skills.iter().map(name).collect();
        let uses: Vec<f64> = each(&self.usage, &names).await?.field("").await?;
        let origins: Vec<Value> = if is_looking {
            each(&self.origin, &names).await?.field("").await?
        } else {
            vec![Value::Null; names.len()]
        };
        let known = if !is_looking {
            HashSet::new()
        } else if let Some(names) = &self.commands {
            names.function("builtins:list", [names]).await?
        } else {
            known_commands(&self.usage).await?
        };
        let mut found: Vec<_> = skills
            .into_iter()
            .zip(names)
            .zip(uses.into_iter().zip(origins).zip(scores))
            .filter(|(_, ((uses, origin), _))| !is_looking || origin != "bundled" || *uses > 0.0)
            .map(|((item, name), ((uses, _), score))| {
                (score.as_f64().unwrap_or(f64::INFINITY), -uses, name, item)
            })
            .collect();
        found.sort_by(|one, other| {
            let numbers = one.0.total_cmp(&other.0).then(one.1.total_cmp(&other.1));
            numbers.then_with(|| one.2.cmp(&other.2))
        });
        let mut shown = shortest(commands, |item| known.contains(&name(item)));
        shown.extend(found.into_iter().take(MOST).map(|(.., item)| item));
        Ok(shown)
    }
}

const DETAILS: &str = "/verbose details";
const SECTIONS: [&str; 4] = ["thinking", "tools", "subagents", "activity"];
const MODES: [&str; 3] = ["hidden", "collapsed", "expanded"];

fn item(text: &str, meta: &str) -> Value {
    json!({"text": text, "display": text, "meta": meta})
}

/// What fits after `/verbose details [section] [mode]`. `None` when the person typed another command.
fn for_details(typed: &str, command: &str) -> Option<Vec<Value>> {
    let rest = typed.get(command.len()..)?;
    if typed[..command.len()].to_lowercase() != command {
        return None;
    }
    if !rest.is_empty() && !rest.starts_with(' ') {
        return None;
    }
    let mut names = words(rest);
    let (section, mode, another) = (names.next(), names.next(), names.next());
    let is_word_ended = typed.ends_with(' ');
    // It is `tui_gateway.command_discovery:_details_root_meta` of Hermes.
    let root = |name: &str| {
        if SECTIONS.contains(&name) {
            "section override"
        } else if name == "cycle" {
            "cycle global mode"
        } else {
            "global mode"
        }
    };
    let roots = MODES.iter().chain(&["cycle"]).chain(&SECTIONS);
    let Some(section) = section.map(str::to_lowercase) else {
        let space = if is_word_ended { "" } else { " " };
        let all = roots.map(|name| item(&format!("{space}{name}"), root(name)));
        return Some(all.collect());
    };
    let fits = |name: &str, start: &str| name.starts_with(start) && name != start;
    if mode.is_none() && !is_word_ended {
        let fitting = roots.filter(|name| fits(name, &section));
        return Some(fitting.map(|name| item(name, root(name))).collect());
    }
    if !SECTIONS.contains(&section.as_str()) || another.is_some() {
        return Some(Vec::new());
    }
    if mode.is_some() && is_word_ended {
        return Some(Vec::new());
    }
    let start = mode.map_or_default(str::to_lowercase);
    let modes = MODES.iter().chain(&["reset"]);
    let modes = modes.filter(|name| mode.is_none() || fits(name, &start));
    let modes = modes.map(|name| {
        let meta = if *name == "reset" {
            format!("clear {section} override")
        } else {
            format!("set {section}")
        };
        item(name, &meta)
    });
    Some(modes.collect())
}

/// The modes of `/verbose` that only a terminal has.
fn for_verbose(typed: &str) -> Vec<Value> {
    let Some((command, start)) = typed.split_once(' ') else {
        return Vec::new();
    };
    if command.to_lowercase() != "/verbose" || start.contains(' ') {
        return Vec::new();
    }
    let start = start.to_lowercase();
    let modes = VERBOSE
        .iter()
        .filter(|(name, _)| name.starts_with(&start) && *name != start);
    modes
        .map(|(name, meta)| command_of_terminal(name, meta))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{for_details, score};

    fn texts(typed: &str) -> Option<Vec<String>> {
        let items = for_details(typed, super::DETAILS)?;
        let text = |item: &serde_json::Value| item["text"].as_str().map(str::to_owned);
        items.iter().map(text).collect()
    }

    /// The results come from `_details_completions` of Hermes v1.0.8.
    #[test]
    fn details_have_sections_and_modes() {
        assert_eq!(texts("/verbose detail"), None);
        assert_eq!(texts("/verbose detailsx"), None);
        let all = [
            "hidden",
            "collapsed",
            "expanded",
            "cycle",
            "thinking",
            "tools",
            "subagents",
            "activity",
        ];
        assert_eq!(
            texts("/verbose details "),
            Some(all.map(str::to_owned).into())
        );
        let with_space = all.map(|name| format!(" {name}"));
        assert_eq!(texts("/verbose details"), Some(with_space.into()));
        assert_eq!(
            texts("/verbose details C"),
            Some(vec!["collapsed".into(), "cycle".into()])
        );
        let modes = ["hidden", "collapsed", "expanded", "reset"];
        assert_eq!(
            texts("/verbose details tools "),
            Some(modes.map(str::to_owned).into())
        );
        assert_eq!(
            texts("/verbose details tools r"),
            Some(vec!["reset".into()])
        );
        assert_eq!(texts("/verbose details tools reset "), Some(Vec::new()));
        assert_eq!(texts("/verbose details other "), Some(Vec::new()));
    }

    /// The results come from `score_slash_completion_item` of Hermes v1.0.8.
    #[test]
    fn a_name_fits_better_than_a_description() {
        let of = |word| score("/session-log", "Show the summary of a chat", word);
        assert_eq!(of("session-log"), Some(0));
        assert_eq!(of("log"), Some(0));
        assert_eq!(of("sess"), Some(1));
        assert_eq!(of("ssion"), Some(2));
        assert_eq!(of("summary"), Some(3));
        assert_eq!(of("summ"), Some(4));
        assert_eq!(of("ummary"), Some(5));
        assert_eq!(of("nothing"), None);
    }
}
