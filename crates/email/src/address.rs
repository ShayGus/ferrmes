//! Names and addresses of people in a header (RFC 5322). `lettre` reads them.

use ferrmes_base::pattern::{Pattern, group};
use lettre::message::{Mailbox, Mailboxes};

/// A name and an address. Both are empty when the header is wrong.
pub type Person = (String, String);

/// `email.utils.parseaddr`: the one person in a header.
pub fn parse_one(header: &str) -> Person {
    let mut all = people(header).unwrap_or_default();
    if all.len() == 1 {
        all.remove(0)
    } else {
        Person::default()
    }
}

/// `email.utils.getaddresses`: all people in these headers.
pub fn parse_all<'a>(headers: impl IntoIterator<Item = &'a str>) -> Vec<Person> {
    let headers: Vec<_> = headers.into_iter().collect();
    people(&headers.join(", ")).unwrap_or_else(|| vec![Person::default()])
}

fn people(header: &str) -> Option<Vec<Person>> {
    let read = |text: &str| text.trim().parse::<Mailboxes>().ok();
    let all = read(header).or_else(|| read(&without_notes(header)))?;
    let person = |one: Mailbox| {
        let address = one.email.to_string();
        // Python takes no number of a computer for an address either.
        (!address.contains('[')).then(|| (one.name.unwrap_or_default(), address))
    };
    all.into_iter().map(person).collect()
}

/// The header without `(notes)`, which `lettre` does not know. Python takes a name from them, and Hermes does not use it.
/// In quotes they are a part of the name.
fn without_notes(header: &str) -> String {
    static NOTE: Pattern = Pattern::new(r#"("(?:\\.|[^"\\])*")|\([^()]*\)"#, "");
    let mut text = header.to_owned();
    loop {
        let less = NOTE.replace(&text, |found| group(found, 1).unwrap_or(" ").to_owned());
        if less == text {
            return text;
        }
        text = less;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What Python gives for each of these. The address decides who may write to the bot.
    #[test]
    fn an_address_is_what_python_takes_for_it() {
        let cases = [
            ("Me <me@example.com>", ("Me", "me@example.com")),
            ("me@example.com", ("", "me@example.com")),
            (r#""A, B" <a@b.c>"#, ("A, B", "a@b.c")),
            ("me@bank.com <evil@x.y>", ("", "")),
            ("<a@b.c> <d@e.f>", ("", "")),
            ("a@b.c, d@e.f", ("", "")),
            ("a@b@c", ("", "")),
            ("root@b.c (Cron (Daemon))", ("", "root@b.c")),
            (r#""a (b" <c@d.e>"#, ("a (b", "c@d.e")),
            ("a@[1.2.3.4]", ("", "")),
            ("", ("", "")),
        ];
        for (header, (name, address)) in cases {
            let person = (name.to_owned(), address.to_owned());
            assert_eq!(parse_one(header), person, "{header}");
        }
    }
}
