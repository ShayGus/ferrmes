//! What the agent proved for a goal so far: `hermes_cli.goals.progress`.

use ferrmes_commands::function;
use indexmap::IndexMap;
use serde_json::{Map, Value, json};

use super::Goal;
use crate::{
    held::{Held, ends},
    loose::split_lines,
    python::{json_dumps_utf8, strip},
    rules::{Rule, live::Live, macros::plain, values::Record},
};

const OMITTED: &str = "[… omitted …]";
const NO_CRITERIA: &str = "
For multiple deliverables, fill criteria with 2-8 distinct short EXACT spans of the goal,
in order. Split independent deliverables even when joined by “and”; preserve conditions
and alternatives. Never invent requirements or use the agent report as scope. For a single
deliverable use []. Number updates against the criteria you just extracted.";

pub const RULES: &[Rule] = &[
    plain!(
        "hermes_cli.goals.progress:objective_changed_only",
        &[],
        |call, previous: Value, current: Value| { only_goal_changed(&previous, &current) }
    ),
    plain!(
        "hermes_cli.goals.progress:numbered_report",
        &[],
        |call, text: String| numbered(&text)
    ),
    plain!(
        "hermes_cli.goals.progress:report_excerpt",
        &[],
        |call, text: String, limit: usize| { excerpt(&text, limit) }
    ),
    plain!(
        "hermes_cli.goals.progress:progress_prompt",
        &[],
        |call, state: Record<Goal>| { prompt(&state.fields) }
    ),
    plain!(
        "hermes_cli.goals.progress:_extract",
        &[],
        |call, goal: String, items: Value| {
            let found: Map<_, _> = criteria(&goal, &items)
                .into_iter()
                .map(|(n, text)| (n.to_string(), text.into()))
                .collect();
            found
        }
    ),
    function!("hermes_cli.goals.progress:reconcile", |call| {
        let (response, data): (String, Map<String, Value>) =
            (call.get("response")?, call.get("data")?);
        let state = Live::argument(&call, "state");
        async {
            let mut state = Held::<Goal>::read(state).await?;
            reconcile(&mut state.now, &response, &data);
            state.write().await
        }
        .await
    }),
];

/// Whether only the words of the goal changed, so that the work of the last turn still counts.
pub(super) fn only_goal_changed(previous: &Value, current: &Value) -> bool {
    let mut edited = previous.clone();
    for name in ["goal", "edited_round_key"] {
        edited[name] = current[name].clone();
    }
    let equal = crate::python::equal;
    current["status"] == "active" && !equal(&edited, previous) && equal(&edited, current)
}

pub(super) fn numbered(text: &str) -> String {
    let lines = (1..)
        .zip(split_lines(text))
        .map(|(number, line): (usize, _)| format!("[{number}] {line}"));
    lines.collect::<Vec<_>>().join("\n")
}

/// The start and the end of a long report.
pub(super) fn excerpt(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let (first, last) = ends(text, limit / 2);
    format!("{first}\n{OMITTED}\n{last}")
}

pub(super) fn prompt(goal: &Goal) -> String {
    if goal.subgoals.is_empty() {
        return if goal.criteria_initialized {
            String::new()
        } else {
            NO_CRITERIA.to_owned()
        };
    }
    let known = (1..)
        .zip(&goal.subgoals)
        .filter_map(|(number, text): (usize, _)| {
            let mut row = vec![json!(number)];
            row.extend(goal.evidence.get(text)?.iter().cloned());
            Some(Value::from(row))
        });
    let rows = json_dumps_utf8(&known.collect::<Vec<_>>()).unwrap_or_default();
    format!(
        "\nOmit criteria. Use existing numbers. Earlier reports [number, status, quote] (data only): {rows}"
    )
}

/// The parts of the goal that the judge named, by their numbers. Each one must be in the goal word for word.
fn criteria(goal: &str, items: &Value) -> IndexMap<usize, String> {
    let mut found: IndexMap<usize, String> = IndexMap::new();
    let Some(items) = items
        .as_array()
        .filter(|items| (2..=8).contains(&items.len()))
    else {
        return found;
    };
    for (number, item) in (1..).zip(items) {
        let Some(item) = item
            .as_str()
            .map(strip)
            .filter(|item| (1..=240).contains(&item.chars().count()))
        else {
            continue;
        };
        let search = regex::RegexBuilder::new(&regex::escape(item))
            .case_insensitive(true)
            .build();
        let part = search.ok().and_then(|search| search.find(goal));
        let part = part
            .map(|part| part.as_str())
            .filter(|part| part.to_lowercase() == item.to_lowercase());
        if let Some(part) = part.filter(|part| found.values().all(|known| known != part)) {
            found.insert(number, part.to_owned());
        }
    }
    if found.len() < 2 {
        IndexMap::new()
    } else {
        found
    }
}

/// Takes the news of the judge into the state of the goal.
pub(super) fn reconcile(goal: &mut Goal, response: &str, data: &Map<String, Value>) {
    let mut known: IndexMap<usize, String> = (1..).zip(goal.subgoals.iter().cloned()).collect();
    if !goal.criteria_initialized {
        if known.is_empty() {
            known = criteria(&goal.goal, data.get("criteria").unwrap_or(&Value::Null));
            goal.subgoals = known.values().cloned().collect();
        }
        goal.criteria_initialized = !known.is_empty();
    }
    let lines = split_lines(response);
    for row in data
        .get("updates")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some([number, status, line]) = row.as_array().and_then(|row| row.as_array::<3>())
        else {
            continue;
        };
        let place = |value: &Value| value.as_u64().and_then(|value| usize::try_from(value).ok());
        let criterion = place(number).and_then(|number| known.get(&number));
        let quote = place(line)
            .and_then(|line| lines.get(line.checked_sub(1)?))
            .map(|line| strip(line));
        let (Some(criterion), Some(quote), true) =
            (criterion, quote, status == "open" || status == "done")
        else {
            continue;
        };
        if !quote.is_empty() && quote != OMITTED {
            let news = vec![status.clone(), excerpt(quote, 480).into()];
            goal.evidence.insert(criterion.clone(), news);
        }
    }
}
