//! Optional comparison against live Hermes in the isolated test environment.
use crate::testing::{Oracle, compare_generated};
use proptest::{prelude::*, sample::select};
use serde_json::{Value, json};

fn cases() -> impl Strategy<Value = Value> {
    let words = proptest::collection::vec(
        select(vec![
            "",
            "ok",
            "bird",
            "🌲",
            "É",
            "\n",
            "\t",
            "\u{7f}",
            "{event_type}",
            "{__raw__}",
            "'",
            "\u{2028}",
            "{other}",
            "\\",
            "א",
            "a b",
            "\"",
        ]),
        0..12,
    );
    let template = proptest::collection::vec(
        select(vec![
            "{x}",
            "{obj.key}",
            "{id}",
            "{event_type}",
            "{missing}",
            "{__raw__}",
            "{items}",
            "{items.0}",
            "{odd-key}",
            "[",
            "]",
            " ",
            "{}",
            "\n",
            "{data}",
        ]),
        0..13,
    );
    let group = select(vec![
        "x",
        "id",
        "{obj.key}.{id}",
        "{absent}",
        " {event_type} ",
    ]);
    let field = select(vec![
        "id",
        "items.2",
        "items.0",
        "payload.obj.key",
        "obj",
        "headers.X",
        "event",
        "x",
        "missing",
    ]);
    let operator = select(vec![
        "equals",
        "not_equals",
        "in",
        "contains",
        "exists",
        "missing",
    ]);
    let value = select(vec![
        json!(1),
        json!(1.0),
        json!(true),
        json!(null),
        json!("ok"),
        json!([true, 1, null]),
        json!(false),
        json!(0),
    ]);
    (words,template,group,field,operator,value,any::<bool>(),-1000_i32..1000).prop_map(
        |(words,template,group,field,op,value,mcp,n)|{
            let x=words.join("");
            json!({"payload":{"id":n,"x":x,"obj":{"key":x},"items":[1,n,true,null],"data":{"x":x}},
                "headers":{"X":"ok"},"filters":{"field":field,op:value},"template":template.join(""),
                "coalesce":group,"extra":{"to":"{x}.{id}","event":"{event_type}"},"mcp":mcp})
        })
}

#[test]
#[ignore = "requires the local test-kit Hermes installation"]
fn random_webhook_templates_and_filters() {
    let runner = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let home = tempfile::tempdir().unwrap();
    let oracle = Oracle::start("webhook_oracle.py", &["hermes", "serve"]);
    compare_generated(cases(), oracle, |v| {
        runner.block_on(super::transform(v, home.path()))
    });
}
