//! All secrets of a profile in one table, with the place where each of them came from. It is
//! `hermes_cli.secret_snapshot`.

use std::path::PathBuf;

use serde_json::{Map, Value, json};

use super::{
    elsewhere::is_elsewhere,
    env_files::{self, is_global, is_of_launch, is_of_process},
    load::{Ask, cleaned, layers as files},
    sources,
};
use crate::{
    helpers::{homes::active, paths::sent},
    python::{is_space, str_of},
    rules::{HermesError, Rule, live::Live, macros::flow, values::AnyPath},
    settings::managed,
    step::{Step, except},
};

macro_rules! snapshot {
    ($name:literal) => {
        concat!("hermes_cli.secret_snapshot:", $name)
    };
}

type Table = Map<String, Value>;

/// The places of a secret. A later place wins over an earlier one.
const PLACES: [&str; 6] = [
    "LAUNCH_ENV",
    "ALLOW_ALL_BRIDGE",
    "SOURCE_FILL",
    "PROFILE_DOTENV",
    "SECRET_SOURCES",
    "MANAGED_DOTENV",
];
const FILL: usize = 2;
const FILE: usize = 3;
const OVER: usize = 4;
const MANAGED: usize = 5;

const CLASS: &str = snapshot!("ProfileSecretSnapshot");

pub(super) const RULES: &[Rule] = &[
    flow!(
        snapshot!("ProfileSecretSnapshot.__post_init__"),
        |call| async {
            let me = Live::argument(call, "self");
            let set = me.other("builtins:object.__setattr__");
            for name in ["values", "provenance"] {
                let copy = me
                    .other("builtins:dict")
                    .part_of("", [me.part(name).await?])
                    .await?;
                let view = me
                    .other("types:MappingProxyType")
                    .part_of("", [copy])
                    .await?;
                set.call::<Value>("", (&me, name, view)).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(snapshot!("ProfileSecretSnapshot.as_env"), |call| async {
        let me = Live::argument(call, "self");
        me.function::<Value>("builtins:dict", [me.part("values").await?])
            .await
    }),
    flow!(
        snapshot!("build_profile_secret_snapshot"),
        |call,
         hermes_home: AnyPath,
         process_home: Option<bool>,
         template_env: Option<Table>,
         launch_env: Option<Value>| async move {
            let near = Live::name(call, CLASS);
            let launch = match launch_env {
                Some(_) => {
                    near.function::<Table>("builtins:dict", [Live::argument(call, "launch_env")])
                        .await?
                }
                None => Table::new(),
            };
            let ask = Snapshot {
                home: hermes_home.0,
                is_process: process_home,
                templates: template_env,
                globals: &[FILE],
            };
            ask.build(&near, launch).await
        }
    )
    .alone(),
    flow!(snapshot!("current_profile_secret_snapshot"), |call| async {
        let near = Live::name(call, CLASS);
        let bound: Option<String> = near
            .function("agent.secret_scope:current_secret_scope_home", ())
            .await?;
        let home = match bound.filter(|home| !home.is_empty()) {
            Some(home) => PathBuf::from(home),
            None => active(&near).await?,
        };
        if crate::settings::worker(&near).await?.is_some() {
            return near
                .part_of("", (sent(home), Table::new(), Table::new()))
                .await;
        }
        let scope: Value = near
            .function("agent.secret_scope:current_secret_scope", ())
            .await?;
        if super::scope::is_multiplex(&near).await? && scope.is_null() {
            let own = env_files::load(&near, &home.join(".env"), false).await?;
            let from = own.iter().map(|(name, _)| (name.clone(), FILE)).collect();
            return made(&near, home, own, from).await;
        }
        let is_process = is_of_process(&near, &home).await?;
        let globals: &[usize] = if is_process { &[FILE, MANAGED] } else { &[] };
        let ask = Snapshot {
            home,
            is_process: Some(is_process),
            templates: None,
            globals,
        };
        ask.build(&near, Table::new()).await
    })
    .alone(),
    flow!(
        snapshot!("prefer_profile_value"),
        |call, name: String| async move {
            let values = Live::argument(call, "values");
            let value: Option<String> = values.call("get", [&name]).await?;
            let value = cleaned(&name, &value.unwrap_or_default());
            let fallback = Live::argument(call, "fallback");
            if value.trim_start_matches(is_space).starts_with("op://") {
                let other: Option<String> = fallback.call("", [name]).await?;
                return Ok(Some(other.filter(|it| !it.is_empty()).unwrap_or(value)));
            }
            if value.trim_matches(is_space).is_empty() {
                return fallback.call("", [name]).await;
            }
            Ok::<_, HermesError>(Some(value))
        }
    ),
];

async fn made<'a>(
    near: &Live<'a>,
    home: PathBuf,
    values: Table,
    from: Vec<(String, usize)>,
) -> Step<Live<'a>> {
    let layer = near.other(snapshot!("Layer"));
    let mut places = Vec::new();
    for place in PLACES {
        places.push(layer.part(place).await?);
    }
    let from: Map<_, _> = from
        .into_iter()
        .map(|(name, place)| (name, json!(places[place])))
        .collect();
    near.part_of("", (sent(home), values, from)).await
}

struct Snapshot<'t> {
    home: PathBuf,
    is_process: Option<bool>,
    templates: Option<Table>,
    /// The files that can set a name of the whole program.
    globals: &'t [usize],
}

impl Snapshot<'_> {
    /// It is `hermes_cli.secret_snapshot:_owns` of Hermes.
    async fn is_process(&self, near: &Live<'_>) -> Step<bool> {
        match self.is_process {
            Some(is_process) => Ok(is_process),
            None => is_of_process(near, &self.home).await,
        }
    }

    fn of_file(&self, place: usize, mut values: Table) -> Table {
        let with_globals = self.globals.contains(&place);
        values.retain(|name, _| !is_of_launch(name) && (with_globals || !is_global(name)));
        values
    }

    /// The table of each place. It is `hermes_cli.secret_snapshot:_layers` of Hermes.
    async fn layers(&self, near: &Live<'_>, launch: Table) -> Step<[Table; 6]> {
        let own = self.of_file(
            FILE,
            env_files::load(near, &self.home.join(".env"), false).await?,
        );
        let managed = self.of_file(MANAGED, managed::variables(near).await?);
        let (mut given, wins) =
            except(sources::record(near, &self.home).await)?.unwrap_or_default();
        given.retain(|name, _| !is_global(name));
        if is_elsewhere(near, &self.home).await? {
            given.clear();
        }
        let grant: Value = near
            .other("gateway.config_loader:_BRIDGED_ALLOW_ALL_USERS")
            .field("")
            .await?;
        let grant = if grant.is_string() {
            grant
        } else {
            near.function("gateway.config_loader:bridged_allow_all_users", ())
                .await?
        };
        let mut bridge = Table::new();
        if !grant.is_null() && self.is_process(near).await? {
            bridge.insert("GATEWAY_ALLOW_ALL_USERS".to_owned(), grant);
        }
        let (over, fill) = given.into_iter().partition(|(name, _)| wins.contains(name));
        Ok([launch, bridge, fill, own, over, managed])
    }

    /// It is `hermes_cli.secret_snapshot:_walk` of Hermes.
    async fn build<'a>(self, near: &Live<'a>, launch: Table) -> Step<Live<'a>> {
        let layers = self.layers(near, launch).await?;
        let (mut values, mut from) = (Table::new(), Map::new());
        for (place, layer) in layers.iter().enumerate() {
            for (name, value) in layer {
                values.insert(name.clone(), value.clone());
                from.insert(name.clone(), place.into());
            }
        }
        self.expand(near, &mut values, &from, &layers).await?;
        for (name, value) in &layers[FILL] {
            let own = values.get(name).map(str_of).unwrap_or_default();
            if from.get(name) == Some(&json!(FILE)) && cleaned(name, &own).is_empty() {
                values.insert(name.clone(), value.clone());
                from.insert(name.clone(), FILL.into());
            }
        }
        let place = |value: Value| {
            value
                .as_u64()
                .and_then(|it| usize::try_from(it).ok())
                .unwrap_or_default()
        };
        let from = from
            .into_iter()
            .map(|(name, value)| (name, place(value)))
            .collect();
        made(near, self.home, values, from).await
    }

    /// Puts the variables into the texts of the files. It is `hermes_cli.secret_snapshot:_expand_winning_templates` of
    /// Hermes.
    async fn expand(
        &self,
        near: &Live<'_>,
        values: &mut Table,
        from: &Map<String, Value>,
        layers: &[Table; 6],
    ) -> Step<()> {
        let is_open = |name: &String, value: &Value| {
            let is_of_file = [FILE, MANAGED]
                .iter()
                .any(|place| from.get(name) == Some(&json!(place)));
            is_of_file && value.as_str().is_some_and(|text| text.contains("${"))
        };
        let open: Vec<String> = values
            .iter()
            .filter(|(name, value)| is_open(name, value))
            .map(|(name, _)| name.clone())
            .collect();
        if open.is_empty() {
            return Ok(());
        }
        let owned = self.is_process(near).await?;
        let table = |place: usize| {
            if owned {
                Table::new()
            } else {
                layers[place].clone()
            }
        };
        let ask = Ask {
            with_managed: true,
            is_process: Some(owned),
            known: self.templates.clone().filter(|_| owned),
            live_names: (owned && self.templates.is_some())
                .then(|| near.other("hermes_cli.profile_env:is_global_env")),
            fill: table(FILL),
            overrides: table(OVER),
        };
        let (mut own, managed) = files(near, &self.home, ask).await?;
        own.extend(
            managed
                .iter()
                .filter(|(name, _)| !layers[MANAGED].contains_key(*name))
                .map(|(name, value)| (name.clone(), value.clone())),
        );
        for name in open {
            let found = if from.get(&name) == Some(&json!(FILE)) {
                &own
            } else {
                &managed
            };
            if let Some(value) = found.get(&name) {
                values.insert(name, value.clone());
            }
        }
        Ok(())
    }
}
