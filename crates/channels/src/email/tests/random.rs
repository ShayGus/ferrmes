//! Optional live comparison of synthetic letters with Hermes v1.0.8.
//! Preserve minimized regressions in `email_cases.json` and record the answers.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use proptest::{prelude::*, sample::select};
use serde_json::{Value, json};

use super::{home, message_answer};
use crate::testing::{Oracle, compare_generated};

/// A usual sender, or one of the loose forms that `parseaddr` of Python reads.
fn senders() -> impl Strategy<Value = String> {
    let piece = select(vec![
        "a@example.test",
        "b@example.test",
        "<",
        ">",
        "<a@example.test>",
        "Bob",
        " ",
        "\"",
        ",",
        ";",
        ":",
        "(",
        ")",
        "\\",
        "@",
        ".",
        "[",
        "]",
        "\r\n ",
    ]);
    let loose = proptest::collection::vec(piece, 1..8).prop_map(|pieces| pieces.concat());
    prop_oneof![Just("Sender <a@example.test>".to_owned()), loose]
}

fn messages() -> impl Strategy<Value = Value> {
    let gap = select(vec![": ", ":", ":\t", ":\r\n ", ":\n\t", ": \r\n \r\n "]);
    let field = select(vec![
        "a",
        "Test ",
        "=?utf-8?Q?caf=C3=A9?=",
        "=?utf-8?B?5pel5pys?=",
        " café",
        "=?bad?Q?x?=",
        " =?utf-8?Q?=E2?=",
        "=?utf-8?Q?=82=AC?=",
    ]);
    let subject = proptest::collection::vec(field, 0..6);
    let line = select(vec!["\r\n", "\n", "\r"]);
    let content = select(vec![
        "text/plain",
        "text/html",
        "text/plain; charset=latin-1",
        "text/plain; charset=unknown-8bit",
        "text/plain; charset=us-ascii",
        "text/plain; charset=\"utf-8\"",
    ]);
    let encoding = select(vec![
        "8bit",
        "base64",
        "quoted-printable",
        "base64 ",
        "Base64\t",
        "quoted-printable  ",
    ]);
    let body = proptest::collection::vec(
        select(vec![
            "a", "€", "hello", " ", "<p>", "</p>", "&nbsp;", "<br />", "=20", "=", "\n",
        ]),
        0..18,
    );
    let file = select(vec![
        "x.pdf",
        "a b.txt",
        "=?utf-8?Q?caf=C3=A9?=.txt",
        "a;b.pdf",
        "résumé.txt",
        "x.png",
    ]);
    let split = select(vec![
        None,
        Some(""),
        Some("damaged"),
        Some("no close"),
        Some("no separator"),
    ]);
    let start = (senders(), gap, subject);
    (start, line, content, encoding, body, file, split, any::<bool>()).prop_map(
        |((sender, gap, subject), nl, content, encoding, body, file, split, skip)| {
            let value = subject.join("");
            let headers = format!(
                "From{gap}{sender}{nl}Authentication-Results{gap}mx.test; dmarc=pass{nl}Message-ID{gap}<1@example.test>{nl}Subject{gap}{value}{nl}"
            );
            let text = body.join("");
            // Encode literal equals signs for the live parity comparison.
            // A malformed '= ' soft break is the intentional ferrmes-zb1
            // difference, tested separately against both named recordings.
            let text = match encoding.trim_end() {
                "base64" | "Base64" => STANDARD.encode(text),
                "quoted-printable" => text.replace('=', "=3D"),
                _ => text,
            };
            let part = format!(
                "Content-Type: {content}{nl}Content-Transfer-Encoding{gap}{encoding}{nl}{nl}{text}"
            );
            let mail = if let Some(mode) = split {
                let marker = if mode == "damaged" { "B2" } else { "B1" };
                let end = if mode == "no close" { String::new() } else { format!("--B1--{nl}") };
                let gap = if mode == "no separator" { "" } else { nl };
                format!(
                    "{headers}Content-Type: multipart/mixed; boundary=\"{marker}\"{nl}{gap}\
                     --B1{nl}{part}{nl}--B1{nl}Content-Disposition: attachment; filename=\"{file}\"{nl}\
                     Content-Type: application/octet-stream{nl}{nl}file{nl}{end}"
                )
            } else {
                format!("{headers}{part}")
            };
            json!({"mail":mail,"skip":skip})
        }
    )
}

#[test]
#[ignore = "requires the local test-kit Hermes installation"]
fn random_email_messages() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let root = home();
    compare_generated(
        messages(),
        Oracle::start("email_oracle.py", &["hermes", "serve"]),
        |case| runtime.block_on(message_answer(case, root.path())),
    );
}
