//! Says what is wrong with a text that is not JSON, in the words of `json.loads` of Python. The log of Hermes has them.

/// The words, and the place in the text.
type Mistake = (&'static str, usize);

/// The first mistake. There is none if Python can read the text.
pub(super) fn find(text: &str) -> Option<String> {
    let mut reader = Reader {
        text: text.chars().collect(),
        place: 0,
    };
    let (words, place) = reader.read().err()?;
    let before = &reader.text[..place];
    let line = before.iter().filter(|ch| **ch == '\n').count() + 1;
    let column = place
        - before
            .iter()
            .rposition(|ch| *ch == '\n')
            .map_or(0, |end| end + 1)
        + 1;
    Some(format!(
        "{words}: line {line} column {column} (char {place})"
    ))
}

struct Reader {
    text: Vec<char>,
    place: usize,
}

impl Reader {
    fn read(&mut self) -> Result<(), Mistake> {
        if self.peek() == Some('\u{feff}') {
            return Err(("Unexpected UTF-8 BOM (decode using utf-8-sig)", 0));
        }
        self.skip_space();
        // The ends of the arrays and objects around this place.
        let mut ends = Vec::new();
        loop {
            match self.peek() {
                Some('{') => {
                    self.place += 1;
                    self.skip_space();
                    if !self.take('}') {
                        self.name()?;
                        ends.push('}');
                        continue;
                    }
                }
                Some('[') => {
                    self.place += 1;
                    self.skip_space();
                    if !self.take(']') {
                        ends.push(']');
                        continue;
                    }
                }
                Some('"') => self.string()?,
                _ => self.word_or_number()?,
            }
            loop {
                self.skip_space();
                let Some(&end) = ends.last() else {
                    return match self.peek() {
                        Some(_) => Err(("Extra data", self.place)),
                        None => Ok(()),
                    };
                };
                if self.take(end) {
                    ends.pop();
                    continue;
                }
                let comma = self.place;
                if !self.take(',') {
                    return Err(("Expecting ',' delimiter", comma));
                }
                self.skip_space();
                if self.peek() == Some(end) {
                    let words = if end == '}' {
                        "Illegal trailing comma before end of object"
                    } else {
                        "Illegal trailing comma before end of array"
                    };
                    return Err((words, comma));
                }
                if end == '}' {
                    self.name()?;
                }
                break;
            }
        }
    }

    fn peek(&self) -> Option<char> {
        self.text.get(self.place).copied()
    }

    fn take(&mut self, wanted: char) -> bool {
        let is_there = self.peek() == Some(wanted);
        self.place += usize::from(is_there);
        is_there
    }

    fn skip(&mut self, fits: impl Fn(char) -> bool) -> usize {
        let rest = &self.text[self.place..];
        let count = rest.iter().take_while(|ch| fits(**ch)).count();
        self.place += count;
        count
    }

    fn skip_space(&mut self) {
        self.skip(|ch| matches!(ch, ' ' | '\t' | '\n' | '\r'));
    }

    /// Reads the name of a field, and goes to its value.
    fn name(&mut self) -> Result<(), Mistake> {
        if self.peek() != Some('"') {
            let words = "Expecting property name enclosed in double quotes";
            return Err((words, self.place));
        }
        self.string()?;
        self.skip_space();
        if !self.take(':') {
            return Err(("Expecting ':' delimiter", self.place));
        }
        self.skip_space();
        Ok(())
    }

    fn string(&mut self) -> Result<(), Mistake> {
        let start = self.place;
        let no_end = ("Unterminated string starting at", start);
        self.place += 1;
        loop {
            let place = self.place;
            self.place += 1;
            match self.text.get(place) {
                None => return Err(no_end),
                Some('"') => return Ok(()),
                Some('\0'..='\u{1f}') => return Err(("Invalid control character at", place)),
                Some('\\') => {}
                Some(_) => continue,
            }
            match self.peek() {
                None => return Err(no_end),
                Some('u') => {
                    self.place += 1;
                    let digits = self.text.get(self.place..self.place + 4);
                    if !digits.is_some_and(|digits| digits.iter().all(char::is_ascii_hexdigit)) {
                        return Err((r"Invalid \uXXXX escape", place + 1));
                    }
                    self.place += 4;
                }
                Some('"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't') => self.place += 1,
                Some(_) => return Err((r"Invalid \escape", place)),
            }
        }
    }

    fn word_or_number(&mut self) -> Result<(), Mistake> {
        const WORDS: [&str; 6] = ["null", "true", "false", "NaN", "Infinity", "-Infinity"];
        let start = self.place;
        let rest = &self.text[start..];
        let word = WORDS
            .into_iter()
            .find(|word| word.chars().eq(rest.iter().copied().take(word.len())));
        if let Some(word) = word {
            self.place += word.len();
            return Ok(());
        }
        self.take('-');
        let is_digit = |ch: char| ch.is_ascii_digit();
        if !self.take('0') && self.skip(is_digit) == 0 {
            return Err(("Expecting value", start));
        }
        // Without digits, the point or the letter does not belong to the number.
        let end = self.place;
        if self.take('.') && self.skip(is_digit) == 0 {
            self.place = end;
        }
        let end = self.place;
        if self.take('e') || self.take('E') {
            let _sign = self.take('+') || self.take('-');
            if self.skip(is_digit) == 0 {
                self.place = end;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::testing::cases;

    #[test]
    fn a_mistake_has_the_words_of_python() {
        for ([text], mistake) in cases::<[String; 1], Option<String>>("json_mistake") {
            assert_eq!(find(&text), mistake, "{text:?}");
        }
    }
}
