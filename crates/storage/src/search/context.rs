//! The messages before and after each found one.

use ferrmes_types::{Content, Json, Role, Wtf8Buf};
use rusqlite::{params_from_iter, types::Value};

use crate::{
    StoreError,
    columns::Cells,
    hermes_format::{is_whitespace, json},
    messages::{read, warn_all},
    store::SearchPlace,
};

use super::{SearchContext, sql::Found};

const HITS_IN_ONE_READ: usize = 500;
const MOST_CHARS: usize = 200;

struct Neighbor {
    of: Value,
    role: String,
    content: Value,
}

/// A hit without its neighbors is still an answer, so an error only leaves them out.
pub(super) fn add(place: &SearchPlace<'_>, found: &mut [Found]) {
    for hits in found.chunks_mut(HITS_IN_ONE_READ) {
        let neighbors = neighbors(place, hits).unwrap_or_default();
        for found in hits {
            let own = neighbors.iter().filter(|neighbor| neighbor.of == found.id);
            found.hit.context = own.map(shown).collect::<Option<_>>().unwrap_or_default();
        }
    }
}

/// The statement is `_CONTEXT_WINDOW_SQL` of Hermes (MIT, see `test-kit/HERMES-LICENSE`).
fn neighbors(place: &SearchPlace<'_>, hits: &[Found]) -> Result<Vec<Neighbor>, StoreError> {
    let places = vec!["?"; hits.len()].join(",");
    let sql = format!(
        "WITH target AS (SELECT session_id, timestamp, id FROM messages WHERE id IN ({places}))
         SELECT t.id AS match_id, m.role, m.content
         FROM target t JOIN messages m ON m.id IN (
             t.id,
             (SELECT p.id FROM messages p
              WHERE p.session_id = t.session_id AND (p.timestamp, p.id) < (t.timestamp, t.id)
              ORDER BY p.timestamp DESC, p.id DESC LIMIT 1),
             (SELECT n.id FROM messages n
              WHERE n.session_id = t.session_id AND (n.timestamp, n.id) > (t.timestamp, t.id)
              ORDER BY n.timestamp, n.id LIMIT 1)
         )
         ORDER BY t.id, m.timestamp, m.id"
    );
    place.read_once(|conn| {
        let mut statement = conn.prepare_cached(&sql)?;
        let mut rows = statement.query(params_from_iter(hits.iter().map(|found| &found.id)))?;
        let mut neighbors = Vec::new();
        while let Some(row) = rows.next()? {
            let mut cells = Cells::new(row)?;
            neighbors.push(Neighbor {
                of: row.get("match_id")?,
                role: cells.text("role")?.unwrap_or_default(),
                content: row.get("content")?,
            });
        }
        Ok(neighbors)
    })
}

/// `None` if Hermes cannot show the content either.
fn shown(neighbor: &Neighbor) -> Option<SearchContext> {
    let mut warnings = Vec::new();
    let content = read::content((&neighbor.content).into(), &mut warnings);
    warn_all(warnings);
    let text = match content.ok()? {
        Content::Text(text) => text.into(),
        Content::Json(json) => match json.to_items() {
            Some(parts) => text_of(&parts)?,
            None => json.to_text().unwrap_or_default(),
        },
        Content::Empty | Content::Bytes(_) => Wtf8Buf::new(),
    };
    Some(SearchContext {
        role: Role::from(neighbor.role.as_str()),
        content: text.code_points().take(MOST_CHARS).collect(),
    })
}

/// The texts of a message that also has pictures or other parts.
fn text_of(parts: &[Json]) -> Option<Wtf8Buf> {
    let mut points = Vec::new();
    for part in parts {
        let kind = part.get("type").and_then(|kind| kind.to_text());
        let text = part.get("text").filter(json::is_truthy);
        let Some(text) = text.filter(|_| kind == Some("text".to_owned().into())) else {
            continue;
        };
        if !points.is_empty() {
            points.push(' '.into());
        }
        points.extend(text.to_text()?.code_points());
    }
    let is_space = |point: &ferrmes_types::CodePoint| point.to_char().is_some_and(is_whitespace);
    let start = points.iter().take_while(|point| is_space(point)).count();
    let end = points
        .iter()
        .rev()
        .take_while(|point| is_space(point))
        .count();
    if start == points.len() {
        return Some("[multimodal content]".to_owned().into());
    }
    Some(points[start..points.len() - end].iter().copied().collect())
}
