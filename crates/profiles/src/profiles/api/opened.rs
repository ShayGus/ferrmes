//! The two databases of the HTTP interface: the answers that a client can read again, and the keys of the runs.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, except},
    busy::{NONE, made},
    python::{is_exact, json_dumps_compact, sorted},
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Items, Object, Plain, is_true},
    },
    turn::tools::{all_of, each_of, given, quiet, set_all, tell},
};

macro_rules! answers {
    ($name:literal) => {
        concat!("gateway.platforms.api_server_response_store:", $name)
    };
}
macro_rules! runs {
    ($name:literal) => {
        concat!("gateway.platforms.api_server_run_idempotency:", $name)
    };
}

const WITH_LOCK: &str = answers!("_locked.<locals>._call");

pub(in crate::profiles) const RULES: &[Rule] = &[
    flow!(answers!("_locked"), |call| async {
        let method = Live::argument(call, "method");
        let known = json!({"method": method});
        let locked = method
            .callback(WITH_LOCK, known, &["*args", "**kwargs"])
            .await?;
        method
            .made_by("functools:update_wrapper", (locked, &method))
            .await
    }),
    // One connection serves all threads. So the steps of two threads must not mix.
    inner!(WITH_LOCK, |call| async {
        let method = Live::argument(call, "method");
        let mut args = each_of(&method.given("args")).await?;
        let store = match Live::optional(call, "self") {
            Some(store) => {
                args.insert(0, json!(store));
                store
            }
            None => method.given("args").part_of("__getitem__", [0]).await?,
        };
        let work = method.make_named("", args, all_of(call, "kwargs").await?.into());
        store.hold("_lock", work).await
    }),
    flow!(answers!("ResponseStore.__init__"), |call| async {
        open_answers(&Live::argument(call, "self")).await
    }),
    flow!(answers!("ResponseStore.atomically"), |call| async {
        let this = Live::argument(call, "self");
        let args = each_of(&this.given("args")).await?;
        let work = this
            .given("fn")
            .make_named("", args, all_of(call, "kwargs").await?.into());
        this.hold("_lock", work).await
    }),
    flow!(answers!("ResponseStore.off_loop"), |call| async {
        let this = Live::argument(call, "self");
        let mut args = vec![given("self.atomically"), given("fn")];
        args.extend(each_of(&this.given("args")).await?);
        let named = all_of(call, "kwargs").await?.into();
        match this.child("_drain_gate").await? {
            Some(gate) => gate.make_named("to_thread", args, named).await,
            None => {
                let run = this.other("gateway.platforms.api_server_drain:to_thread");
                run.make_named("", args, named).await
            }
        }
    }),
    flow!(answers!("ResponseStore.close"), |call| async {
        let this = Live::argument(call, "self");
        quiet(tell(&this, "_conn.close", ()).await).map(drop)
    }),
    Rule::plain(runs!("_encode_status"), &[], |call| {
        let Plain(status) = call.get("status")?;
        let status = sorted(status);
        let is_plain = is_exact(&status);
        Some(
            json_dumps_compact(&status)
                .ok()
                .filter(|_| is_plain)?
                .into(),
        )
    }),
    Rule::plain(
        runs!("RunIdempotencyStore.durable"),
        &["_db_path"],
        |call| Some((!call.need::<Value>("_db_path")?.is_null()).into()),
    ),
    flow!(runs!("RunIdempotencyStore.__init__"), |call| async {
        open_runs(&Live::argument(call, "self")).await
    }),
    flow!(
        runs!("RunIdempotencyStore._tighten_permissions"),
        |call| async {
            let this = Live::argument(call, "self");
            let path: Value = this.field("_db_path").await?;
            if !is_true(&path) {
                return Ok(());
            }
            let named = json!({"best_effort_log": Object::name(runs!("logger"))});
            let secure = this.other(runs!("secure_db_files"));
            secure
                .call_named("", [made("pathlib:Path", &[path])], named)
                .await
        }
    ),
    flow!(runs!("RunIdempotencyStore.close"), |call| async {
        let this = Live::argument(call, "self");
        this.hold("_lock", tell(&this, "_conn.close", ())).await
    }),
    flow!(
        "gateway.platforms.api_server_store:delete_session",
        |call| async { delete(&Live::argument(call, "store")).await }
    ),
];

const IN_MEMORY: &str = ":memory:";

/// The file with this name in the home of the profile. Without a home the database is only in the memory.
async fn file(this: &Live<'_>, name: &str) -> Done<Value> {
    let path: Value = this.given("db_path").field("").await?;
    if !path.is_null() {
        return Ok(path);
    }
    let home = made("hermes_cli.config:get_hermes_home", &NONE);
    let path = made("builtins:str", &[made("operator:truediv", &(home, name))]);
    let path = this.function::<Value>("builtins:str", [path]).await;
    Ok(except(path)?.unwrap_or_else(|_| IN_MEMORY.into()))
}

/// Makes the tables and their newer columns.
async fn make_tables(this: &Live<'_>, tables: &[&str]) -> Done<()> {
    for table in tables {
        tell(this, "_conn.execute", [table]).await?;
    }
    Ok(())
}

async fn open_answers(this: &Live<'_>) -> Done<()> {
    const COLUMNS: [(&str, &str); 3] = [
        ("model_json", "model_json TEXT"),
        ("settled_at", "settled_at REAL"),
        ("response_id", "response_id TEXT"),
    ];
    let rows = [
        ("_lock", made("threading:RLock", &NONE)),
        ("_max_size", given("max_size")),
        ("_max_identities", given("max_identities")),
        ("_drain_gate", given("drain_gate")),
    ];
    set_all(this, &rows).await?;
    let path = file(this, "response_store.db").await?;
    let own = Some(&path).filter(|path| **path != IN_MEMORY);
    this.set("_db_path", own).await?;
    let connect = this.other(answers!("sqlite3.connect"));
    let threads = json!({"check_same_thread": false});
    let open = async {
        let mut path = path.clone();
        let system: String = this.other(answers!("os.name")).field("").await?;
        if own.is_some_and(is_true) && system != "nt" {
            // The profile keeps its own path. The rights belong to the files that the database really opens.
            let real = this.other("pathlib:Path").part_of("", [&path]).await?;
            let real = real.part_of("resolve", ()).await?;
            tell(this, "_tighten_file_permissions", [&real]).await?;
            path = this.function("builtins:str", [real]).await?;
        }
        let connection = connect.make_named("", [path], threads.clone()).await?;
        this.set("_conn", connection).await
    };
    if let Err(error) = except(open.await)? {
        tracing::warn!(
            "Could not prepare or open response_store.db ({}). Using memory only: prior responses are unavailable and \
             new ones will not survive a restart.",
            error.class_name()
        );
        let connection = connect.make_named("", [IN_MEMORY], threads).await?;
        this.set("_conn", connection).await?;
        this.set("_db_path", Value::Null).await?;
    }
    if !this.field::<Value>("_db_path").await?.is_null() {
        let named = json!({"db_label": "response_store.db"});
        let log = this.other(answers!("apply_wal_with_fallback"));
        log.call_named::<()>("", [given("self._conn")], named)
            .await?;
    }
    make_tables(
        this,
        &[
            "CREATE TABLE IF NOT EXISTS responses (response_id TEXT PRIMARY KEY, data TEXT NOT NULL, accessed_at REAL \
             NOT NULL)",
            "CREATE TABLE IF NOT EXISTS conversations (name TEXT PRIMARY KEY, response_id TEXT NOT NULL)",
            // The key of a request stays longer than the text of its answer. So a second request with the same key
            // cannot get the answer of another chat.
            "CREATE TABLE IF NOT EXISTS response_keys (request_key TEXT PRIMARY KEY, fingerprint TEXT NOT NULL, \
             created_at INTEGER NOT NULL)",
            "CREATE TABLE IF NOT EXISTS response_admissions (request_key TEXT PRIMARY KEY, admission_id TEXT NOT NULL)",
            "CREATE TABLE IF NOT EXISTS response_output_order (request_key TEXT NOT NULL, item_id TEXT NOT NULL, \
             output_index INTEGER NOT NULL, PRIMARY KEY(request_key,item_id), UNIQUE(request_key,output_index))",
        ],
    )
    .await?;
    let add = this.other(answers!("add_column_if_missing"));
    for (name, column) in COLUMNS {
        add.call::<()>("", (given("self._conn"), "response_keys", name, column))
            .await?;
    }
    make_tables(
        this,
        &[
            "CREATE INDEX IF NOT EXISTS response_keys_settled ON response_keys(settled_at)",
            "CREATE INDEX IF NOT EXISTS response_keys_response ON response_keys(response_id)",
        ],
    )
    .await?;
    // An older version did not write that a request ended. It ended if its answer is still there.
    tell(this, "_mark_settled", ("1", made("builtins:tuple", &NONE))).await?;
    tell(this, "_settle_terminal_admissions", ()).await?;
    // The limit holds from the start, and not only after the next write.
    tell(this, "_evict_and_commit", ()).await
}

async fn open_runs(this: &Live<'_>) -> Done<()> {
    const COLUMNS: [(&str, &str); 4] = [
        ("owner_pid", "INTEGER NOT NULL DEFAULT 0"),
        ("owner_started", "INTEGER NOT NULL DEFAULT 0"),
        ("retention_until", "REAL NOT NULL DEFAULT 0"),
        ("acknowledged_at", "REAL"),
    ];
    const TABLE: &str = "CREATE TABLE IF NOT EXISTS run_idempotency (
                scope TEXT NOT NULL,
                idempotency_key TEXT NOT NULL,
                fingerprint TEXT NOT NULL,
                run_id TEXT NOT NULL,
                status_json TEXT NOT NULL,
                owner_pid INTEGER NOT NULL DEFAULT 0,
                owner_started INTEGER NOT NULL DEFAULT 0,
                retention_until REAL NOT NULL DEFAULT 0,
                acknowledged_at REAL,
                created_at REAL NOT NULL,
                updated_at REAL NOT NULL,
                PRIMARY KEY (scope, idempotency_key)
            )";
    let path = file(this, "runs_idempotency.db").await?;
    this.set("_db_path", Some(&path).filter(|path| **path != IN_MEMORY))
        .await?;
    let connect = this.other(runs!("sqlite3.connect"));
    let named = json!({"check_same_thread": false, "timeout": 30});
    let connection = match except(connect.make_named("", [path], named).await)? {
        Ok(connection) => connection,
        Err(error) => {
            tracing::warn!(
                "Run idempotency storage is unavailable; falling back to process memory, so replay will not survive a \
                 restart: {}",
                error.text()
            );
            this.set("_db_path", Value::Null).await?;
            connect
                .make_named("", [IN_MEMORY], json!({"check_same_thread": false}))
                .await?
        }
    };
    this.set("_conn", connection).await?;
    let named = json!({"db_label": "runs_idempotency.db"});
    let log = this.other(runs!("apply_wal_with_fallback"));
    log.call_named::<()>("", [given("self._conn")], named)
        .await?;
    make_tables(this, &[TABLE]).await?;
    let table = made(
        "operator:call",
        &(
            given("self._conn.execute"),
            "PRAGMA table_info(run_idempotency)",
        ),
    );
    let table: Vec<Items<Value>> = this.function("builtins:list", [table]).await?;
    let add = this.other(runs!("add_column_if_missing"));
    for (name, kind) in COLUMNS {
        if !table
            .iter()
            .any(|Items(row)| row.get(1).is_some_and(|known| known == name))
        {
            let args = (
                given("self._conn"),
                "run_idempotency",
                name,
                format!("{name} {kind}"),
            );
            add.call::<()>("", args).await?;
        }
    }
    make_tables(
        this,
        &["CREATE UNIQUE INDEX IF NOT EXISTS run_idempotency_run_id ON run_idempotency(run_id)"],
    )
    .await?;
    tell(this, "_conn.commit", ()).await?;
    this.set("_lock", made("threading:Lock", &NONE)).await?;
    tell(this, "_tighten_permissions", ()).await
}

/// Deletes a chat with the chats that came from it, and then its files. A chat that somebody uses now gives an error.
async fn delete(store: &Live<'_>) -> Done<bool> {
    let root = made("gateway.session_ingress_media:native_inputs_root", &NONE);
    let named = json!({"refuse_guarded": true, "media_root": made("builtins:str", &[root])});
    let chat = given("session_id");
    let Some(removed) = store.make_named("sessions.delete", [&chat], named).await? else {
        return Ok(false);
    };
    let after = store.other("session_retention:after_sessions_removed");
    let named = json!({"reason": "delete", "primary": chat, "sessions_dir": given("sessions_dir")});
    after
        .call_named::<()>(
            "",
            (store, given("store.scope.profile_dir"), &removed),
            named,
        )
        .await?;
    removed.is_true().await
}
