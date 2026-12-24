//! One chat app in the store, without the rest of the gateway. `test-kit/oracle/alone.py` starts it beside a false server
//! and does the same with Hermes.

use std::{env, future, io};

use ferrmes_objects::{Native, Result};
use tracing_subscriber::EnvFilter;

use super::*;

const NAMES: Names = &[(
    "ferrmes.test:answer",
    Native::Function(|args, world| {
        Box::pin(async move {
            let own = world.clone();
            Ok(world.later(async move { answer(&own, args.need(0, "event")?).await }))
        })
    }),
)];

/// What the bot says to a message. The words are the ones of `alone.py`.
async fn answer(world: &World, event: &Val) -> Result {
    let text = world.get(event, "text").await?.to_text();
    if let Some((_, long)) = text.split_once("Say ") {
        return Ok(env::var(format!("SAY_{}", long.trim()))
            .unwrap_or_default()
            .into());
    }
    let mut words = vec![text];
    for name in [
        "message_type.value",
        "source.chat_type",
        "source.user_id",
        "source.user_name",
        "media_types",
    ] {
        words.push(world.get(event, name).await?.repr());
    }
    Ok(words.join(" | ").into())
}

async fn connect(world: World) -> Result {
    let load = world.look_up("gateway.config:load_gateway_config").await?;
    let config = world.run(&load, Args::default()).await?;
    let platform = world.look_up("gateway.config:Platform").await?;
    let platform = world.run(&platform, Args::new([var("APP").into()])).await?;
    let platforms = world.get(&config, "platforms").await?;
    let settings = world.call(&platforms, "get", Args::new([platform])).await?;
    let check = world.look_up(&var("CHECK")).await?;
    let checked = world.run(&check, Args::default()).await?;
    eprintln!("CHECKED {}", checked.to_text());
    let class = world.look_up(&var("CLASS")).await?;
    let adapter = world.run(&class, Args::new([settings])).await?;
    let answer = world.look_up("ferrmes.test:answer").await?;
    world
        .call(&adapter, "set_message_handler", Args::new([answer]))
        .await?;
    let connected = world.call(&adapter, "connect", Args::default()).await?;
    eprintln!("CONNECTED {}", world.wait(connected).await?.to_text());
    future::pending().await
}

fn var(name: &str) -> String {
    env::var(name).unwrap()
}

#[test]
#[ignore = "alone.py starts it"]
fn one_chat_app() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_env("FERRMES_LOG"))
        .with_writer(io::stderr)
        .init();
    let world = World::with_rules(names().chain([NAMES]), pieces::with_helpers(), environ::get);
    world.connect(Arc::new(Agent::new(|| {
        launch::command(vec!["gateway".into(), "run".into()])
    })));
    let own = world.clone();
    let result = world.block_on(&Runtime::new().unwrap(), connect(own));
    panic!("{result:?}");
}
