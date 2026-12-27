use ferrmes_types::{
    NewSession, Role, SessionId, Source as SessionSource, ToolMessage, UserMessage,
};
use rusqlite::functions::FunctionFlags;
use serde_json::{Value, json};

use super::*;
use crate::{
    StoreOptions,
    disk_space::{RESERVE_NAME, Reserve},
    testing::{Log, is_alone, name_in_hermes},
};

fn stored(home: &Path, config: &str) -> Store {
    let options = StoreOptions {
        home: Some(home.to_owned()),
        database: DatabaseSettings::from_config(config, |text| text),
        ..StoreOptions::default()
    };
    let mut store = Store::open(&home.join("state.db"), options).unwrap();
    let id = SessionId::new("deployment").unwrap();
    store
        .create_session(&NewSession::new(
            id.clone(),
            SessionSource::new("cli").unwrap(),
        ))
        .unwrap();
    store
        .append(&id, &UserMessage::new("the deploy is ready").into())
        .unwrap();
    store
        .append(&id, &ToolMessage::new("the deploy finished").into())
        .unwrap();
    Reserve::at(home).ensure(1);
    assert!(home.join(RESERVE_NAME).exists());
    store
}

fn refuse_message_content(conn: &Connection) {
    conn.create_scalar_function("full_content", 0, FunctionFlags::SQLITE_UTF8, |_| {
        let scratch = Connection::open_in_memory()?;
        scratch.execute_batch("CREATE TABLE pages (body BLOB); PRAGMA max_page_count = 2;")?;
        scratch.execute("INSERT INTO pages VALUES (zeroblob(1048576))", [])
    })
    .unwrap();
    // The word index can still find a message. Only a scan or a context read projects this content column.
    conn.execute_batch(
        "CREATE TEMP VIEW messages AS
         SELECT id, session_id, timestamp, role, full_content() AS content, tool_name, tool_calls, display_kind
         FROM main.messages",
    )
    .unwrap();
}

fn answer(case: &str) -> Value {
    let hermes: Value =
        serde_json::from_str(include_str!("../../../tests/hermes/search-reserve.json")).unwrap();
    hermes[case].clone()
}

fn notices(log: &Log) -> usize {
    log.lines()
        .iter()
        .filter(|line| line.contains("deleted its emergency reserve"))
        .count()
}

// DISK-002, Hermes search_reserve_oracle.py: a full disk ending a live search frees the reserve and warns once.
#[test]
fn disk_watchdog_a_live_long_search_releases_the_reserve() {
    if !is_alone(
        "store::search::reserve_tests::disk_watchdog_a_live_long_search_releases_the_reserve",
    ) {
        return;
    }
    let log = Log::start();
    let home = tempfile::tempdir().unwrap();
    let store = stored(home.path(), "");
    let reader = store.long_reader().unwrap();
    let Source::Alone {
        alone,
        live: Some(_),
    } = &reader.source
    else {
        panic!("the live long reader fell back to the shared store");
    };
    let search = MessageSearch {
        roles: vec![Role::Tool],
        with_inactive: true,
        ..MessageSearch::new("deploy")
    };
    assert_eq!(reader.search_messages(&search).unwrap().len(), 1);
    refuse_message_content(&alone.conn);
    let error = reader.search_messages(&search).unwrap_err();
    assert_eq!(
        json!({"error": name_in_hermes(error.sqlite_problem().unwrap()),
               "reserve_exists": home.path().join(RESERVE_NAME).exists(), "notices": notices(&log)}),
        answer("escaping_full")
    );
}

// DISK-002, Hermes search_reserve_oracle.py: a full disk ending a shared store search frees the reserve and warns once.
#[test]
fn disk_watchdog_a_shared_store_search_releases_the_reserve() {
    if !is_alone(
        "store::search::reserve_tests::disk_watchdog_a_shared_store_search_releases_the_reserve",
    ) {
        return;
    }
    let log = Log::start();
    let home = tempfile::tempdir().unwrap();
    let store = stored(home.path(), "database: {journal_mode: delete}");
    let search = MessageSearch {
        roles: vec![Role::Tool],
        with_inactive: true,
        ..MessageSearch::new("deploy")
    };
    assert_eq!(store.search_messages(&search).unwrap().len(), 1);
    store.with_conn(refuse_message_content);
    let error = store.search_messages(&search).unwrap_err();
    assert_eq!(
        json!({"error": name_in_hermes(error.sqlite_problem().unwrap()),
               "reserve_exists": home.path().join(RESERVE_NAME).exists(), "notices": notices(&log)}),
        answer("escaping_full")
    );
}

// DISK-002, Hermes search_reserve_oracle.py: missing optional context neither frees the reserve nor warns.
#[test]
fn disk_watchdog_a_search_with_missing_context_keeps_the_reserve() {
    if !is_alone(
        "store::search::reserve_tests::disk_watchdog_a_search_with_missing_context_keeps_the_reserve",
    ) {
        return;
    }
    let log = Log::start();
    let home = tempfile::tempdir().unwrap();
    let store = stored(home.path(), "database: {journal_mode: delete}");
    let search = MessageSearch {
        with_inactive: true,
        ..MessageSearch::new("ready")
    };
    assert_ne!(
        store.search_messages(&search).unwrap()[0].context,
        [] as [crate::SearchContext; 0],
    );
    store.with_conn(refuse_message_content);
    let hits = store.search_messages(&search).unwrap();
    assert_eq!(
        json!({"hits": hits.len(), "context_rows": hits[0].context.len(),
               "reserve_exists": home.path().join(RESERVE_NAME).exists(), "notices": notices(&log)}),
        answer("context_full")
    );
}
