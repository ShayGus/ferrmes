//! The setup shows the same texts, asks the same questions and saves the same `.env` as Hermes.
//!
//! `test-kit/whatsapp_business_setup_oracle.py` recorded `hermes/whatsapp_business_setup.json` with Hermes v1.0.8.

use std::{cell::RefCell, collections::VecDeque, fs, rc::Rc};

use pretty_assertions::assert_eq;
use serde::Deserialize;
use serde_json::json;

use super::*;
use crate::testing::apply_brand_json;

#[derive(Deserialize)]
struct Case {
    name: String,
    #[serde(default)]
    env: String,
    answers: VecDeque<Option<String>>,
    shown: String,
    questions: Vec<(String, bool)>,
    result: u8,
    env_after: String,
    left: usize,
}

/// A terminal: what the wizard writes, each question and each answer that it shows.
struct Terminal {
    shown: Rc<RefCell<String>>,
    answers: VecDeque<Option<String>>,
    questions: Vec<(String, bool)>,
}

impl Terminal {
    fn ask(&mut self, question: &str, hides: bool) -> Option<String> {
        self.questions.push((question.to_owned(), hides));
        let mut shown = self.shown.borrow_mut();
        shown.push_str(question);
        let answer = self.answers.pop_front().flatten()?;
        if !hides {
            shown.push_str(&answer);
        }
        shown.push('\n');
        Some(answer)
    }
}

impl Answers for Terminal {
    fn line(&mut self, question: &str) -> io::Result<Option<String>> {
        Ok(self.ask(question, false))
    }

    fn secret(&mut self, question: &str) -> io::Result<Option<String>> {
        Ok(self.ask(question, true))
    }
}

struct Screen(Rc<RefCell<String>>);

impl Write for Screen {
    fn write(&mut self, text: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().push_str(str::from_utf8(text).unwrap());
        Ok(text.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn the_setup_goes_as_in_hermes() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("../../../hermes/whatsapp_business_setup.json")).unwrap();
    assert_eq!(cases.len(), 11);
    for case in cases {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join(".env"), &case.env).unwrap();
        let shown = Rc::default();
        let mut terminal = Terminal {
            shown: Rc::clone(&shown),
            answers: case.answers,
            questions: Vec::new(),
        };
        let is_done = Wizard {
            home: home.path(),
            variables: env_values(home.path(), &BTreeMap::new()).unwrap(),
            answers: &mut terminal,
            output: &mut Screen(Rc::clone(&shown)),
        }
        .run()
        .unwrap();
        let env = fs::read_to_string(home.path().join(".env")).unwrap();
        let token = env
            .lines()
            .find_map(|line| line.strip_prefix("WHATSAPP_CLOUD_VERIFY_TOKEN="));
        // A new token is random.
        let token = token.filter(|token| !case.env.contains(*token));
        let same = |text: &str| {
            token.map_or_else(|| text.to_owned(), |token| text.replace(token, "TOKEN"))
        };
        let shown = same(&shown.borrow());
        let found = json!({
            "name": case.name,
            "shown": shown,
            "questions": terminal.questions,
            "result": u8::from(!is_done),
            "env_after": same(&env),
            "left": terminal.answers.len(),
        });
        let wanted = apply_brand_json(json!({
            "name": case.name,
            "shown": case.shown,
            "questions": case.questions,
            "result": case.result,
            "env_after": case.env_after,
            "left": case.left,
        }));
        assert_eq!(found, wanted);
    }
}
