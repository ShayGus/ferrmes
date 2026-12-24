//! The requests `projects.*` of a client.

use serde_json::{Map, Value, json};

use super::{
    super::step::Step,
    build::{self, Wanted},
    paging, plain,
    policy::{self, Policy},
};
use crate::{
    python::{is_true, str_of},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Plain, Tuple},
    },
};

/// A request that reads or changes the projects. Its Python code opens the database.
macro_rules! project {
    ($name:literal, |$one:ident| $work:expr) => {
        function!(
            concat!("tui_gateway.methods_projects:_.projects.", $name),
            |call| {
                let $one = Request::of(&call)?;
                $work.await
            }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    project!("list", |one| one.all()),
    project!("get", |one| async {
        let project = one.project().await?;
        Step::Ok(one.any.ok(json!({"project": shown(Some(&project)).await?})))
    }),
    project!("create", |one| one.create()),
    project!("set_agents", |one| async {
        let id = one.id().await?;
        let agents = one.agents().await?.unwrap_or_default();
        let new = one
            .projects("set_project_agents")
            .part_of("", (&one.connection, id, agents))
            .await?;
        Step::Ok(one.any.ok(json!({"project": shown(Some(&new)).await?})))
    }),
    project!("archive", |one| async {
        let step = if one.any.is_set("restore") {
            "restore_project"
        } else {
            "archive_project"
        };
        let id = one.id().await?;
        one.projects(step)
            .call::<Value>("", (&one.connection, id))
            .await?;
        one.all().await
    }),
    project!("delete", |one| async {
        let id = one.id().await?;
        one.projects("delete_project")
            .call::<Value>("", (&one.connection, id))
            .await?;
        one.all().await
    }),
    project!("set_active", |one| async {
        let id = if one.any.is_set("id") {
            Some(one.id().await?)
        } else {
            None
        };
        one.projects("set_active")
            .call::<Value>("", (&one.connection, id))
            .await?;
        let active: Value = one
            .projects("get_active_id")
            .call("", [&one.connection])
            .await?;
        Step::Ok(one.any.ok(json!({"active_id": active})))
    }),
    project!("for_cwd", |one| one.of_folder()),
    project!("update", |one| {
        let names = ["name", "description", "icon", "color", "board_slug"];
        one.change("update_project", None, one.picked(&names))
    }),
    project!("add_folder", |one| {
        let is_first = one.any.is_set("is_primary");
        let named = json!({"label": one.any.given("label"), "is_primary": is_first});
        one.change("add_folder", Some(one.text("path")), named)
    }),
    project!("remove_folder", |one| {
        one.change("remove_folder", Some(one.text("path")), json!({}))
    }),
    project!("set_primary", |one| {
        one.change("set_primary", Some(one.text("path")), json!({}))
    }),
    function!(
        "tui_gateway.methods_config:_.projects.discover_repos",
        |call| { found(&super::Request::of(&call)?).await }
    ),
    function!(
        "tui_gateway.methods_config:_.projects.record_repos",
        |call| { record(&super::Request::of(&call)?).await }
    ),
    function!("tui_gateway.methods_config:_.projects.tree", |call| {
        tree(&super::Request::of(&call)?).await
    }),
    function!(
        "tui_gateway.methods_config:_.projects.project_sessions",
        |call| { chats(&super::Request::of(&call)?).await }
    ),
];

struct Request<'a> {
    any: super::Request<'a>,
    connection: Live<'a>,
}

async fn shown(project: Option<&Live<'_>>) -> Step<Value> {
    match project {
        Some(project) => Ok(project.call::<Plain>("to_dict", ()).await?.into()),
        None => Ok(Value::Null),
    }
}

impl<'a> Request<'a> {
    fn of(call: &'a Call) -> Option<Self> {
        let any = super::Request::of(call)?;
        let connection = Live::argument(call, "conn");
        Some(Self { any, connection })
    }

    fn projects(&self, name: &str) -> Live<'a> {
        self.connection
            .other(&format!("hermes_cli.projects_db:{name}"))
    }

    fn text(&self, name: &str) -> String {
        let value = self.any.get(name);
        if is_true(value) {
            str_of(value)
        } else {
            String::new()
        }
    }

    /// The project of the request. It is `tui_gateway.methods_projects:_require_project` of Hermes.
    async fn project(&self) -> Step<Live<'a>> {
        let project = self
            .projects("get_project")
            .make("", (&self.connection, self.text("id")))
            .await?;
        project.ok_or_else(|| HermesError::new("tui_gateway.methods_projects:_NoProject", ()))
    }

    async fn id(&self) -> Step<Value> {
        self.project().await?.field("id").await
    }

    /// All projects. It is `tui_gateway.methods_projects:_projects_payload` of Hermes.
    async fn all(&self) -> Step<Value> {
        let named = json!({"include_archived": true});
        let all = build::projects(&self.connection, &self.connection, named).await?;
        let active: Value = self
            .projects("get_active_id")
            .call("", [&self.connection])
            .await?;
        Ok(self
            .any
            .ok(plain(json!({"projects": all, "active_id": active}))))
    }

    /// The profiles that work on a project. It is `tui_gateway.methods_projects:_validated_agents` of Hermes.
    async fn agents(&self) -> Step<Option<Vec<String>>> {
        let wrong = |why: String| HermesError::new("builtins:ValueError", why);
        let agents = match self.any.get("agents") {
            Value::Null => return Ok(None),
            Value::Array(agents) => agents,
            _ => return Err(wrong("agents must be a list of profile names".to_owned())),
        };
        let mut names = Vec::with_capacity(agents.len());
        for agent in agents {
            let name = "hermes_cli.profiles:normalize_profile_name";
            let name: String = self
                .connection
                .function(name, [Plain(agent.clone())])
                .await?;
            let exists = "hermes_cli.profiles:profile_exists";
            if name != "default" && !self.connection.function::<bool>(exists, [&name]).await? {
                return Err(wrong(format!("unknown agent: {name}")));
            }
            names.push(name);
        }
        Ok(Some(names))
    }

    /// These fields of the request, as arguments. It is `tui_gateway.methods_projects:_pick` of Hermes.
    fn picked(&self, names: &[&str]) -> Value {
        let field = |name: &&str| (name.to_string(), self.any.given(name).unwrap_or_default());
        Value::Object(names.iter().map(field).collect())
    }

    /// Changes a project, and shows what it is then.
    /// It is `tui_gateway.methods_projects:_register_project_mutator` of Hermes.
    async fn change(&self, step: &str, path: Option<String>, named: Value) -> Step<Value> {
        let id = self.id().await?;
        let mut args = vec![json!(self.connection), id.clone()];
        args.extend(path.map(Value::from));
        self.projects(step)
            .call_named::<Value>("", args, named)
            .await?;
        let project = self.projects("get_project");
        let project = project.part_of("", (&self.connection, id)).await?;
        Ok(self
            .any
            .ok(json!({"project": shown(Some(&project)).await?})))
    }

    async fn create(&self) -> Step<Value> {
        let folders = self
            .any
            .given("folders")
            .filter(is_true)
            .unwrap_or_else(|| json!([]));
        let mut named = self.picked(&[
            "slug",
            "primary_path",
            "description",
            "icon",
            "color",
            "board_slug",
        ]);
        named["name"] = self.text("name").into();
        named["folders"] = folders;
        named["agents"] = json!(self.agents().await?);
        let id: Value = self
            .projects("create_project")
            .call_named("", [&self.connection], named)
            .await?;
        if self.any.is_set("use") {
            self.projects("set_active")
                .call::<Value>("", (&self.connection, &id))
                .await?;
        }
        let count = "hermes_cli.observability.shared_metrics_signals:record_feature_used";
        self.connection
            .function::<Value>(count, ["projects"])
            .await?;
        let project = self
            .projects("get_project")
            .make("", (&self.connection, id))
            .await?;
        Ok(self
            .any
            .ok(json!({"project": shown(project.as_ref()).await?})))
    }

    /// The project that owns a folder.
    async fn of_folder(&self) -> Step<Value> {
        let mut wish = Map::new();
        if self.any.is_set("cwd") {
            wish.insert("cwd".to_owned(), self.any.text("cwd").into());
        }
        let folder: String = self.any.server("_completion_cwd").call("", [wish]).await?;
        let project = self
            .projects("project_for_path")
            .make("", (&self.connection, &folder))
            .await?;
        let branch: String = self
            .connection
            .function("tui_gateway.git_probe:branch", [&folder])
            .await?;
        let project = shown(project.as_ref()).await?;
        Ok(self
            .any
            .ok(json!({"project": project, "cwd": folder, "branch": branch})))
    }
}

/// Does the work with the store of the profile in the request. There is none when it cannot be opened.
async fn with_store<T>(
    request: &super::Request<'_>,
    work: impl AsyncFnOnce(Option<Live<'_>>) -> Step<T>,
) -> Step<T> {
    let place = request.server("_profile_db");
    let params = [Plain(json!(request.params))];
    let place = place.open("", params, json!({})).await?;
    let done = work(place.object().ok()).await;
    place.leave(done).await
}

/// Does the work with the database of the projects.
async fn with_projects<T>(any: &Live<'_>, work: impl AsyncFnOnce(Live<'_>) -> Step<T>) -> Step<T> {
    let place = any.other("hermes_cli.projects_db:connect_closing");
    let place = place.open("", (), json!({})).await?;
    let done = async { work(place.object()?).await };
    let done = done.await;
    place.leave(done).await
}

/// The repositories of the chats and of the search. The store can be missing, and the search has its own database.
async fn repositories(
    any: &Live<'_>,
    db: Option<&Live<'_>>,
    connection: Option<&Live<'_>>,
) -> Step<Value> {
    let place = any.other("tui_gateway.server:_persistence_for");
    let place = place.open("", [db], json!({})).await?;
    let store = place.object().ok();
    let found = build::repositories(any, store.as_ref(), connection, true).await;
    Ok(plain(place.leave(found).await?))
}

async fn found(request: &super::Request<'_>) -> Step<Value> {
    let any = &request.any;
    with_store(request, async |db| {
        let policy = Policy::now(any).await?;
        let found = with_projects(any, async |connection| {
            policy::keep(any, &connection, &policy).await?;
            // The app on another computer cannot see this disk, so the gateway searches it.
            if request.is_set("scan") && policy.enabled {
                policy::search(any, &connection, &policy).await?;
            }
            let cache = policy.enabled.then_some(&connection);
            repositories(any, db.as_ref(), cache).await
        });
        let found = found.await?;
        Ok(request.ok(json!({"repos": found, "discovery_policy": policy})))
    })
    .await
}

/// Keeps the repositories that the app found on its own disk. The app and the gateway must have the same policy.
async fn record(request: &super::Request<'_>) -> Step<Value> {
    let any = &request.any;
    let policy = Policy::now(any).await?;
    let is_same = match request.get("discovery_policy") {
        own @ Value::Object(_) => {
            Policy::of(any, own.clone()).await?.key(any).await? == policy.key(any).await?
        }
        _ => policy.is_usual(any).await?,
    };
    let is_same = is_same && policy.enabled;
    let pairs = request
        .get("repos")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| match one {
            Value::String(root) => Some((root.clone(), Value::Null)),
            Value::Object(one) => {
                let root = one.get("root").filter(|root| is_true(root))?;
                let label = one.get("label").cloned().unwrap_or_default();
                Some((str_of(root), Plain(label).into()))
            }
            _ => None,
        });
    let pairs: Vec<_> = pairs.map(|items| Tuple { items }).collect();
    with_projects(any, async |connection| {
        policy::keep(any, &connection, &policy).await?;
        let key = policy.key(any).await?;
        if is_same {
            let write = any.other("hermes_cli.projects_db:record_discovered_repos");
            let named = json!({"replace": true, "policy_key": key});
            write
                .call_named::<Value>("", (&connection, &pairs), named)
                .await?;
        } else if !policy.enabled {
            let clear = any.other("hermes_cli.projects_db:clear_discovered_repos");
            let named = json!({"policy_key": key});
            clear.call_named::<Value>("", [&connection], named).await?;
        }
        Ok(())
    })
    .await?;
    with_store(request, async |db| {
        let found = if policy.enabled {
            with_projects(any, async |connection| {
                repositories(any, db.as_ref(), Some(&connection)).await
            })
            .await?
        } else {
            repositories(any, db.as_ref(), None).await?
        };
        let answer = json!({"repos": found, "accepted": is_same, "discovery_policy": policy});
        Ok(request.ok(answer))
    })
    .await
}

/// Reads the store in one look, with all of its chats at the same moment.
async fn look<T>(
    any: &Live<'_>,
    db: &Live<'_>,
    work: impl AsyncFnOnce(Live<'_>) -> Step<T>,
) -> Step<T> {
    let place = any.other("persistence_assembly:open_long_read");
    let place = place.open("", [db], json!({})).await?;
    let done = async { work(place.object()?).await };
    let done = done.await;
    place.leave(done).await
}

/// The tree for a client that does not know pages. Clients with the same question share it.
/// It is `tui_gateway.methods_config:_stamped_project_tree` of Hermes.
async fn whole(
    request: &super::Request<'_>,
    db: &Live<'_>,
    wanted: Wanted,
) -> Step<(Value, Value)> {
    let any = &request.any;
    let home = any
        .other("hermes_constants:get_hermes_home")
        .part_of("", ())
        .await?;
    let home: String = any.function("builtins:str", [home]).await?;
    let profile = request.text("profile");
    let key = json!([
        home,
        profile,
        wanted.previews,
        wanted.has_rows,
        wanted.limit,
        wanted.has_found,
        wanted.only
    ]);
    let build = async {
        look(any, db, async |reader| {
            let built = build::tree(any, &reader, wanted).await?;
            let name: String = request
                .server("_response_profile_name")
                .call("", [request.given("profile")])
                .await?;
            let mut tree = json!(built.tree);
            stamp(&mut tree["projects"], &name);
            Ok((plain(tree), built.active))
        })
        .await
    };
    build::shared(key.to_string(), build).await
}

/// Writes the name of the profile into each chat of a tree. It is `tui_gateway.project_tree:stamp_profile` of Hermes.
fn stamp(tree: &mut Value, profile: &str) {
    match tree {
        Value::Array(items) => items.iter_mut().for_each(|item| stamp(item, profile)),
        Value::Object(node) => {
            for (name, value) in node {
                let is_list = matches!(
                    name.as_str(),
                    "previewSessions" | "shelfSessions" | "sessions"
                );
                if let (true, Value::Array(rows)) = (is_list, &mut *value) {
                    for row in rows.iter_mut().filter_map(Value::as_object_mut) {
                        row.insert("profile".to_owned(), profile.into());
                    }
                } else if matches!(name.as_str(), "repos" | "groups") {
                    stamp(value, profile);
                }
            }
        }
        _ => {}
    }
}

async fn tree(request: &super::Request<'_>) -> Step<Value> {
    with_store(request, async |db| {
        let Some(db) = db else {
            let nothing = json!({"projects": [], "active_id": null, "scoped_session_ids": []});
            return Ok(request.ok(nothing));
        };
        if !request.get("per_project_limit").is_null() {
            return look(&request.any, &db, async |db| paging::all(request, db).await).await;
        }
        let wanted = Wanted {
            previews: request.number("preview_limit", 3)?,
            has_rows: false,
            limit: Some(request.number("session_limit", 2000)?),
            has_found: true,
            only: None,
            is_paged: false,
        };
        let (mut tree, active) = whole(request, &db, wanted).await?;
        tree["active_id"] = active;
        Ok(request.ok(tree))
    })
    .await
}

async fn chats(request: &super::Request<'_>) -> Step<Value> {
    let id = request.get("project_id");
    let id = if is_true(id) {
        str_of(id)
    } else {
        String::new()
    };
    if id.is_empty() {
        return Ok(request.no(5063, "project_id required"));
    }
    with_store(request, async |db| {
        let Some(db) = db else {
            return Ok(request.ok(json!({"project": null})));
        };
        if !request.get("limit").is_null() || !request.get("cursor").is_null() {
            return look(&request.any, &db, async |db| {
                paging::one(request, db, &id).await
            })
            .await;
        }
        let wanted = Wanted {
            previews: 0,
            has_rows: true,
            limit: Some(request.number("session_limit", 5000)?),
            has_found: false,
            only: Some(id.clone()),
            is_paged: false,
        };
        let (mut tree, _) = whole(request, &db, wanted).await?;
        let project = tree["projects"]
            .as_array_mut()
            .filter(|all| !all.is_empty());
        let project = project.map(|all| all.swap_remove(0));
        Ok(request.ok(json!({"project": project})))
    })
    .await
}
