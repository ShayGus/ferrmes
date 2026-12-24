//! The account at Photon that `hermes photon setup` wrote. The gateway only reads it.

use serde_json::Value;

use crate::{
    apps::kit::read_text,
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Plain, Tuple},
    },
};

const HERE: &str = "plugins.platforms.photon.auth:";

fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{HERE}{name}"))
}

/// A function of the module.
macro_rules! file {
    ($name:literal, |$near:ident| $work:expr) => {
        flow!(
            concat!("plugins.platforms.photon.auth:", $name),
            |call| async move {
                let $near = &Live::name(call, HERE);
                $work.await
            }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    file!("_auth_json_path", |near| async {
        let home: HermesPath = own(near, "get_hermes_home").call("", ()).await?;
        Ok(HermesPath {
            path: home.path.join("auth.json"),
        })
    }),
    file!("_load_auth", |near| async {
        let HermesPath { path } = own(near, "_auth_json_path").call("", ()).await?;
        if !path.exists() {
            return Ok(Plain(Value::Object(serde_json::Map::new())));
        }
        let read = read_text(&path)
            .map_err(|error| HermesError::os(&error).text())
            .and_then(|text| {
                serde_json::from_str::<Value>(&text).map_err(|error| error.to_string())
            });
        Ok(Plain(match read {
            Ok(found) if is_true(&found) => found,
            Ok(_) => Value::Object(serde_json::Map::new()),
            Err(error) => {
                tracing::warn!("photon: could not read {}: {error}", path.display());
                Value::Object(serde_json::Map::new())
            }
        }))
    }),
    plain!(
        "plugins.platforms.photon.auth:_pool_first",
        &[],
        |_call, auth: Plain, key: String| {
            let pool = auth
                .0
                .get("credential_pool")
                .and_then(|pool| pool.get(&key));
            pool.and_then(|pool| pool.get(0)).cloned().map(Plain)
        }
    ),
    // The variables come first, and the file is for a program that does not have them.
    file!("load_project_credentials", |near| async {
        let secret = own(near, "_get_scoped_secret");
        let id: Value = secret.call("", ["PHOTON_PROJECT_ID"]).await?;
        let key: Value = secret.call("", ["PHOTON_PROJECT_SECRET"]).await?;
        if is_true(&id) && is_true(&key) {
            return Ok(Tuple { items: (id, key) });
        }
        let known: Plain = own(near, "_load_auth").call("", ()).await?;
        let first = own(near, "_pool_first");
        let first: Option<Plain> = first.call("", (known, "photon_project")).await?;
        let Some(Plain(entry)) = first else {
            return Ok(Tuple { items: (id, key) });
        };
        let or = |found: Value, names: &[&str]| {
            let known = names.iter().map(|name| entry.get(name).cloned());
            let known = known.map(Option::unwrap_or_default);
            let mut all = [found].into_iter().chain(known).peekable();
            let mut last = Value::Null;
            while let Some(one) = all.next() {
                if is_true(&one) {
                    return one;
                }
                last = one;
            }
            last
        };
        Ok(Tuple {
            items: (
                or(id, &["spectrum_project_id", "project_id"]),
                or(key, &["project_secret"]),
            ),
        })
    }),
];
