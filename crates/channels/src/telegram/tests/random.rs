//! Generate a mixture of code, mentions, Markdown entities and unusual
//! Unicode, and compare directly with the locally installed Hermes pin.

use proptest::prelude::*;
use serde_json::json;

use super::markdown;
use crate::testing::{Oracle, compare_generated};

fn text() -> impl Strategy<Value = String> {
    let fragments = prop::sample::select(vec![
        "\n",
        "\n\n",
        "  ",
        "🌍",
        " * ",
        "**bold**",
        " *italic* ",
        "~~remove~~",
        "snake_case",
        "`x*y*z`",
        "https://example.test/a_(1)",
        "[link](https://example.test/)",
        "```rs\nlet a=2;\n```",
        "$$s^2$$",
        "> quoted",
        "- [x] done",
        "||hidden||",
        "_name_",
        "\u{200b}",
        "👩\u{200d}💻",
        "\\(",
        "a+b",
        "½",
        "<details>",
        "</details>",
    ])
    .prop_map(str::to_owned);
    prop::collection::vec(
        prop_oneof![fragments, ".{0,9}", "[a-zA-Z0-9!._-]{0,8}"],
        0..9,
    )
    .prop_map(|items| items.join(""))
}

#[test]
#[ignore = "requires the test-kit Python and Hermes pin"]
fn generated_telegram_text_matches_hermes() {
    let strategy = (
        prop::sample::select(vec!["markdown", "plain", "empty", "rich"]),
        text(),
    )
        .prop_map(|(section, input)| json!({"section":section,"input":input}));
    let oracle = Oracle::start("telegram_oracle.py", &["hermes", "serve"]);
    compare_generated(strategy, oracle, |case| {
        let input = case["input"].as_str().unwrap();
        match case["section"].as_str().unwrap() {
            "markdown" => json!(markdown::format(input)),
            "plain" => json!([markdown::plain(input), markdown::quotable(input, true)]),
            "empty" => json!(markdown::invisible(input)),
            "rich" => markdown::rich::payload(input),
            other => panic!("unhandled Telegram comparison {other}"),
        }
    });
}
