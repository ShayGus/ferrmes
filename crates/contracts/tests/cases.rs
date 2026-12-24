//! Compares each message in `cases.json` with the answer of `pydantic`. `test-kit/contract_cases.py` writes the file.

use ferrmes_objects::{Args, Val, World};
use serde_json::{Value, json};
use tokio::runtime::Runtime;

/// These end with a function of Hermes, and its Rust is in another package.
const WITH_A_FUNCTION: [&str; 3] = [
    "ConnectorsConnectParams",
    "BotRelayDeliverResult",
    "ApprovalRequestParams",
];

async fn answer(world: &World, class: &str, input: Value) -> Value {
    let class = world.class_value(class);
    let input = Args::new([Val::from_json(input)]);
    match world.call(&class, "model_validate", input).await {
        Ok(made) => {
            let dump = async |method, args: Args| world.call(&made, method, args).await.unwrap();
            let json = Args::default().with("mode", "json");
            json!({
                "json": dump("model_dump", json.clone()).await.to_json(),
                "text": dump("model_dump_json", Args::default().with("exclude_none", true)).await.to_json(),
                "alias": dump("model_dump", json.with("by_alias", true)).await.to_json(),
            })
        }
        Err(error) => {
            let text = error.text();
            let rows = world.call(&error.into(), "errors", Args::default()).await;
            let rows = rows.unwrap();
            let mut errors = Vec::new();
            for row in world.items(&rows).await.unwrap() {
                let Val::Dict(row) = row else { continue };
                let part = |name| row.get(name).unwrap().to_json().unwrap();
                errors.push(json!([part("type"), part("loc"), part("msg")]));
            }
            json!({"errors": errors, "text": text})
        }
    }
}

#[test]
fn the_messages_are_as_in_pydantic() {
    let mut cases: Vec<(String, Value, Value)> =
        serde_json::from_str(include_str!("cases.json")).unwrap();
    cases.retain(|(class, ..)| !WITH_A_FUNCTION.iter().any(|name| class.ends_with(name)));
    let world = World::new([ferrmes_contracts::NAMES]);
    let own = world.clone();
    let work = async move {
        let mut wrong = Vec::new();
        for (class, input, expected) in cases {
            let answer = answer(&own, &class, input.clone()).await;
            if answer != expected {
                wrong.push(format!("{class} {input}\n  is  {answer}\n  not {expected}"));
            }
        }
        Ok(wrong.join("\n").into())
    };
    let wrong = world.block_on(&Runtime::new().unwrap(), work).unwrap();
    assert!(!wrong.is_true(), "{}", wrong.to_text());
}
