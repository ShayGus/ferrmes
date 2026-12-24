//! Names and addresses of people in a header (RFC 5322), as `email.utils` of Python reads them.

use ferrmes_base::python::strip;

/// A name and an address. Both are empty when the header is wrong.
pub type Person = (String, String);

const SPECIAL: &str = "()<>@,:;.\"[]";

fn ends_atom(letter: char) -> bool {
    SPECIAL.contains(letter) || " \t\r\n".contains(letter)
}

fn ends_phrase(letter: char) -> bool {
    letter != '.' && ends_atom(letter)
}

/// `email.utils.quote`.
fn quote(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// `email.utils.parseaddr`: the one person in a header.
pub fn parse_one(header: &str) -> Person {
    let mut all = checked(read_all(if has_right_parentheses(header) {
        header
    } else {
        WRONG
    }));
    if all.len() == 1 {
        all.remove(0)
    } else {
        Person::default()
    }
}

/// `email.utils.getaddresses`: all people in these headers.
pub fn parse_all<'a>(headers: impl IntoIterator<Item = &'a str>) -> Vec<Person> {
    let headers: Vec<_> = headers
        .into_iter()
        .map(|header| {
            if has_right_parentheses(header) {
                header
            } else {
                WRONG
            }
        })
        .collect();
    let all = checked(read_all(&headers.join(", ")));
    let commas = |header: &&str| 1 + without_quoted_names(header).matches(',').count();
    if all.len() == headers.iter().map(commas).sum::<usize>() {
        all
    } else {
        vec![Person::default()]
    }
}

/// What Python reads in place of a header with wrong parentheses.
const WRONG: &str = "('', '')";

fn checked(people: Vec<Person>) -> Vec<Person> {
    let check = |person: Person| {
        if person.1.contains('[') {
            Person::default()
        } else {
            person
        }
    };
    people.into_iter().map(check).collect()
}

/// Each letter with its place. A letter after `\` is never a sign.
fn signs(text: &str) -> impl Iterator<Item = (usize, char)> {
    let mut is_escaped = false;
    text.char_indices().filter(move |(_, letter)| {
        let is_sign = !is_escaped && *letter != '\\';
        is_escaped = !is_escaped && *letter == '\\';
        is_sign
    })
}

fn without_quoted_names(text: &str) -> String {
    let (mut start, mut open, mut out) = (0, None, String::new());
    for (place, _) in signs(text).filter(|(_, letter)| *letter == '"') {
        if let Some(open) = open.take() {
            out.push_str(&text[start..open]);
            start = place + 1;
        } else {
            open = Some(place);
        }
    }
    out.push_str(&text[start..]);
    out
}

fn has_right_parentheses(text: &str) -> bool {
    let mut open = 0_usize;
    for (_, letter) in signs(&without_quoted_names(text)) {
        match letter {
            '(' => open += 1,
            ')' => match open.checked_sub(1) {
                Some(left) => open = left,
                None => return false,
            },
            _ => {}
        }
    }
    open == 0
}

fn read_all(text: &str) -> Vec<Person> {
    let mut reader = Reader {
        text: text.chars().collect(),
        place: 0,
        comments: Vec::new(),
    };
    let mut all = Vec::new();
    while reader.next().is_some() {
        let mut people = reader.person();
        if people.is_empty() {
            people.push(Person::default());
        }
        all.append(&mut people);
    }
    all
}

struct Reader {
    text: Vec<char>,
    place: usize,
    comments: Vec<String>,
}

impl Reader {
    fn next(&self) -> Option<char> {
        self.text.get(self.place).copied()
    }

    /// Goes to the next letter that is no space and no comment. The answer has the spaces.
    fn skip(&mut self) -> String {
        let mut spaces = String::new();
        while let Some(letter) = self.next() {
            match letter {
                ' ' | '\t' => spaces.push(letter),
                '\r' | '\n' => {}
                '(' => {
                    let comment = self.comment();
                    self.comments.push(comment);
                    continue;
                }
                _ => break,
            }
            self.place += 1;
        }
        spaces
    }

    /// One address, or the addresses of a group.
    fn person(&mut self) -> Vec<Person> {
        self.comments.clear();
        self.skip();
        let start = self.place;
        let words = self.phrase();
        self.skip();
        let mut people = Vec::new();
        let first_word = |this: &Self| {
            let word = words.first()?;
            Some((this.comments.join(" "), word.clone()))
        };
        match self.next() {
            None => people.extend(first_word(self)),
            Some('.' | '@') => {
                self.place = start;
                // Python keeps the list with the comments here, and so they come two times.
                let address = self.address();
                people.push((self.comments.join(" "), address));
            }
            Some(':') => {
                self.place += 1;
                while self.next().is_some() {
                    self.skip();
                    if self.next() == Some(';') {
                        self.place += 1;
                        break;
                    }
                    people.append(&mut self.person());
                }
            }
            Some('<') => {
                let address = self.route();
                let mut name = words.join(" ");
                if !self.comments.is_empty() {
                    name = format!("{name} ({})", self.comments.join(" "));
                }
                people.push((name, address));
            }
            Some(letter) => {
                if let Some(person) = first_word(self) {
                    people.push(person);
                } else if SPECIAL.contains(letter) {
                    self.place += 1;
                }
            }
        }
        self.skip();
        if self.next() == Some(',') {
            self.place += 1;
        }
        people
    }

    /// An address in `<` and `>`.
    fn route(&mut self) -> String {
        let mut is_way = false;
        self.place += 1;
        self.skip();
        while let Some(letter) = self.next() {
            if is_way {
                self.domain();
                is_way = false;
            } else {
                match letter {
                    '>' => {
                        self.place += 1;
                        break;
                    }
                    '@' => {
                        self.place += 1;
                        is_way = true;
                    }
                    ':' => self.place += 1,
                    _ => {
                        let address = self.address();
                        self.place += 1;
                        return address;
                    }
                }
            }
            self.skip();
        }
        String::new()
    }

    fn address(&mut self) -> String {
        let mut parts: Vec<String> = Vec::new();
        self.skip();
        while let Some(letter) = self.next() {
            let is_space = |part: &mut String| strip(part).is_empty();
            let mut keeps_space = true;
            if letter == '.' {
                parts.pop_if(is_space);
                parts.push(".".to_owned());
                self.place += 1;
                keeps_space = false;
            } else if letter == '"' {
                parts.push(format!("\"{}\"", quote(&self.delimited("\"\r", false))));
            } else if ends_atom(letter) {
                parts.pop_if(is_space);
                break;
            } else {
                parts.push(self.atom(ends_atom));
            }
            let spaces = self.skip();
            if keeps_space && !spaces.is_empty() {
                parts.push(spaces);
            }
        }
        if self.next() != Some('@') {
            return parts.concat();
        }
        self.place += 1;
        self.skip();
        let domain = self.domain();
        if domain.is_empty() {
            return domain;
        }
        format!("{}@{domain}", parts.concat())
    }

    fn domain(&mut self) -> String {
        let mut domain = String::new();
        while let Some(letter) = self.next() {
            match letter {
                ' ' | '\t' => self.place += 1,
                '(' => {
                    let comment = self.comment();
                    self.comments.push(comment);
                }
                '[' => {
                    let inside = self.delimited("]\r", false);
                    domain.push('[');
                    domain.push_str(&inside);
                    domain.push(']');
                }
                '.' => {
                    self.place += 1;
                    domain.push('.');
                }
                // An address with two of them is wrong.
                '@' => return String::new(),
                letter if ends_atom(letter) => break,
                _ => domain.push_str(&self.atom(ends_atom)),
            }
        }
        domain
    }

    fn comment(&mut self) -> String {
        self.delimited(")\r", true)
    }

    /// The text up to one of the ends. The reader is at the sign that starts it.
    fn delimited(&mut self, ends: &str, has_comments: bool) -> String {
        let (mut text, mut is_escaped) = (String::new(), false);
        self.place += 1;
        while let Some(letter) = self.next() {
            if is_escaped {
                text.push(letter);
                is_escaped = false;
            } else if ends.contains(letter) {
                self.place += 1;
                break;
            } else if has_comments && letter == '(' {
                text.push_str(&self.comment());
                continue;
            } else if letter == '\\' {
                is_escaped = true;
            } else {
                text.push(letter);
            }
            self.place += 1;
        }
        text
    }

    fn atom(&mut self, is_end: fn(char) -> bool) -> String {
        let atom = self.text[self.place..].iter();
        let atom: String = atom.take_while(|letter| !is_end(**letter)).collect();
        self.place += atom.chars().count();
        atom
    }

    fn phrase(&mut self) -> Vec<String> {
        let mut words = Vec::new();
        while let Some(letter) = self.next() {
            match letter {
                ' ' | '\t' | '\r' | '\n' => self.place += 1,
                '"' => words.push(self.delimited("\"\r", false)),
                '(' => {
                    let comment = self.comment();
                    self.comments.push(comment);
                }
                letter if ends_phrase(letter) => break,
                _ => words.push(self.atom(ends_phrase)),
            }
        }
        words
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
            ("", ("", "")),
        ];
        for (header, (name, address)) in cases {
            let person = (name.to_owned(), address.to_owned());
            assert_eq!(parse_one(header), person, "{header}");
        }
    }
}
