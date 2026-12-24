//! `test-kit/boundary.py` asked Hermes for the right results.

use ferrmes_objects::{Args, Dict, Val, World};
use ferrmes_stdlib::environ;
use serde_json::Value;
use std::sync::Arc;

use super::{client_reason, is_near, origin_reason, public_hosts, ticket_of};

/// The names of a case that are fields of the state of the listener.
const STATE: [&str; 6] = [
    "auth_required",
    "bound_host",
    "trusted_public_hosts",
    "loopback_companion",
    "bound_port",
    "trusted_public_origins",
];

fn hermes() -> Value {
    serde_json::from_str(include_str!("hermes.json")).unwrap()
}

fn world() -> World {
    World::new(crate::names().chain(ferrmes_stdlib::NAMES.iter().copied()))
}

async fn object(world: &World, fields: impl IntoIterator<Item = (&str, Val)>) -> Val {
    let args = fields
        .into_iter()
        .fold(Args::default(), |args, (name, value)| {
            args.with(name, value)
        });
    let class = world.function("types:SimpleNamespace");
    world.run(&class, args).await.unwrap()
}

fn members(list: &Value) -> Val {
    let list = list.as_array().into_iter().flatten();
    list.map(|member| match member.as_array() {
        Some(parts) => Val::tuple(parts.iter().cloned().map(Val::from_json)),
        None => Val::from_json(member.clone()),
    })
    .collect()
}

#[tokio::test]
async fn the_same_clients_and_pages_come_in_as_in_hermes() {
    let (hermes, world) = (hermes(), world());
    let lists = hermes["lists"].as_object().unwrap();
    let mut differences = Vec::new();
    for case in hermes["cases"].as_array().unwrap() {
        let places = case.as_array().unwrap();
        let place = |place: &Value| usize::try_from(place.as_u64().unwrap()).unwrap();
        let value = |name: &str| {
            let column = lists.keys().position(|other| other == name).unwrap();
            lists[name][place(&places[column])].clone()
        };
        environ::set("HERMES_DESKTOP_DEV_SERVER", value("developer").as_str());
        let fields = STATE.map(|name| {
            let value = value(name);
            let is_list = value.is_array();
            (
                name,
                if is_list {
                    members(&value)
                } else {
                    Val::from_json(value)
                },
            )
        });
        let state = object(&world, fields).await;
        let client = match value("client") {
            Value::Null => Val::None,
            host => object(&world, [("host", Val::from_json(host))]).await,
        };
        let headers = Arc::<Dict>::default();
        headers.put("host", Val::from_json(value("host")));
        headers.put("origin", Val::from_json(value("origin")));
        let fields = [("headers", Val::Dict(headers)), ("client", client)];
        let socket = object(&world, fields).await;
        let result = [
            client_reason(&socket, &state, &world).await.unwrap(),
            origin_reason(&socket, &state, &world).await.unwrap(),
        ];
        let right = &hermes["results"][place(places.last().unwrap())];
        if serde_json::to_value(&result).unwrap() != *right {
            let case: Vec<_> = lists.keys().map(|name| (name, value(name))).collect();
            differences.push(format!("{case:?}\n  Hermes {right}\n  Rust   {result:?}"));
        }
    }
    assert!(
        differences.is_empty(),
        "{} differ, such as\n{}",
        differences.len(),
        differences[..differences.len().min(9)].join("\n")
    );
}

#[tokio::test]
async fn the_same_listeners_ask_for_a_sign_in() {
    let (hermes, world) = (hermes(), world());
    let ask = async |name: &str, args: Args| {
        let function = world.function(&format!("hermes_cli.web_server_boundary:{name}"));
        world.run(&function, args).await.unwrap().is_true()
    };
    for case in hermes["listeners"].as_array().unwrap() {
        let host = || Val::from_json(case[0].clone());
        let public = || members(&case[1]);
        let result = [
            ask("should_require_auth", Args::new([host()])).await,
            ask("public_hosts_engage_gate", Args::new([public()])).await,
            ask("listener_auth_required", Args::new([host(), public()])).await,
        ];
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            Value::from(&case.as_array().unwrap()[2..]),
            "{case}"
        );
        assert_eq!(is_near(case[0].as_str().unwrap()), !result[0]);
    }
    // The private gateway of the Desktop app has a key.
    environ::set("HERMES_DESKTOP", Some("1"));
    for (key, right) in [("x", 0), ("", 1)] {
        environ::set("HERMES_DASHBOARD_SESSION_TOKEN", Some(key));
        let public = members(&serde_json::json!(["hermes.example"]));
        let result = ask(
            "listener_auth_required",
            Args::new(["127.0.0.1".into(), public]),
        )
        .await;
        assert_eq!(hermes["of_desktop"][right], result);
    }
}

#[test]
fn a_ticket_must_be_clear() {
    for case in hermes()["tickets"].as_array().unwrap() {
        let result = ticket_of(case[0].as_str().unwrap());
        assert_eq!(serde_json::to_value(result).unwrap(), case[1], "{case}");
    }
}

#[tokio::test]
async fn only_a_right_address_gives_a_public_name() {
    let world = world();
    for case in hermes()["urls"].as_array().unwrap() {
        let hosts = public_hosts(&Val::from_json(case[0].clone()), &world).await;
        let hosts = super::members(&hosts.unwrap());
        let hosts: Vec<_> = hosts.iter().map(|host| host.text().unwrap()).collect();
        assert_eq!(serde_json::to_value(hosts).unwrap(), case[1], "{case}");
    }
}
