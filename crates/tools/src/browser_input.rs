//! Hides the text that code for a browser types into a page, in what a person sees of a tool call.
//!
//! A password in `fill_input('#pass', 'hunter2')` looks like no key, so no pattern finds it. This finds the typed text by
//! its place in the code. Code that does not parse loses each text inside a call that types. The tool itself always gets
//! the code as it is.
//!
//! Ported from Hermes Agent v1.0.8 `agent/redact_browser_input.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::LazyLock,
};

use regex::Regex;
use ruff_python_ast::{
    Arguments, Comprehension, Expr, ExprCall, Stmt, WithItem,
    visitor::{Visitor, walk_comprehension, walk_expr, walk_stmt, walk_with_item},
};
use ruff_text_size::Ranged as _;

use crate::json_fmt::compile_regex;

const MASK: &str = "'***'";
const QUOTES: [&[u8]; 8] = [
    b"'''", b"\"\"\"", b"\\'", b"\\\"", b"\\`", b"'", b"\"", b"`",
];
/// The walk over the tree calls itself for each level, and code can open a level with one letter.
const STACK_OF_LETTER: usize = 1024;
/// Longer code is not parsed. The walk would need too much memory.
const MAX_PARSED: usize = 1024 * 1024;

static TYPING_CALL: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"\b(?:fill_input|type_text)[\s\x1c-\x1f]*\(|insertText"));
/// `el.value = "text"` in JavaScript. The code after it decides if it is no comparison.
static VALUE_ASSIGN: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"\.value[\s\x1c-\x1f]*=(=?)[\s\x1c-\x1f]*"));

struct Mask {
    place: Range<usize>,
    text: String,
}

/// The code with `***` in place of each text that it types into a page.
#[must_use]
pub fn mask_typed_browser_text(code: &str) -> String {
    let mut masks = if code.len() > MAX_PARSED {
        texts_in(code, 0, code.len())
    } else {
        stacker::grow(MAX_PARSED + code.len() * STACK_OF_LETTER, || {
            typed_texts(code)
        })
    };
    masks.sort_by(|a, b| {
        let starts = a.place.start.cmp(&b.place.start);
        starts.then(b.place.end.cmp(&a.place.end))
    });
    let mut out = String::with_capacity(code.len());
    let mut end = 0;
    for mask in masks {
        if mask.place.start >= end {
            out.push_str(&code[end..mask.place.start]);
            out.push_str(&mask.text);
            end = mask.place.end;
        }
    }
    out.push_str(&code[end..]);
    out
}

fn typed_texts(code: &str) -> Vec<Mask> {
    // Python refuses code with one of these, and this parser does not.
    let is_refused = code.contains('\0') || code.starts_with('\u{feff}');
    let parsed = (!is_refused).then(|| ruff_python_parser::parse_module(code));
    let mut masks = match parsed {
        Some(Ok(parsed)) => {
            let body = &parsed.syntax().body;
            let mut bindings = Bindings::default();
            bindings.visit_body(body);
            let mut typed = TypedTexts {
                values: bindings.into_values(),
                masks: Vec::new(),
                followed: HashSet::new(),
                followed_fields: HashSet::new(),
            };
            typed.visit_body(body);
            typed.masks
        }
        _ => TYPING_CALL
            .find_iter(code)
            .flat_map(|call| texts_in(code, call.end(), end_of_call(code, call.end())))
            .collect(),
    };
    for assign in VALUE_ASSIGN.captures_iter(code) {
        let (Some(whole), Some(second_sign)) = (assign.get(0), assign.get(1)) else {
            continue;
        };
        if second_sign.is_empty()
            && let Some(text) = text_at(code, whole.end())
        {
            masks.push(text.into_mask(whole.end()));
        }
    }
    masks
}

/// Each value that the code gives to a name.
#[derive(Default)]
struct Bindings<'a> {
    values: HashMap<&'a str, Vec<&'a Expr>>,
    /// The parameters of each function in the code.
    functions: HashMap<&'a str, Vec<&'a str>>,
    calls: Vec<(&'a str, &'a Arguments)>,
}

impl<'a> Bindings<'a> {
    /// A target with many names takes the whole value for each of them.
    fn bind(&mut self, target: &'a Expr, value: &'a Expr) {
        each_expr(target, &mut |part| {
            if let Expr::Name(name) = part {
                self.values.entry(&name.id).or_default().push(value);
            }
        });
    }

    /// With each parameter of a function bound to all arguments of its calls.
    fn into_values(mut self) -> HashMap<&'a str, Vec<&'a Expr>> {
        for (function, arguments) in self.calls {
            let Some(parameters) = self.functions.get(function) else {
                continue;
            };
            let given = arguments.args.iter();
            for value in given.chain(arguments.keywords.iter().map(|keyword| &keyword.value)) {
                for parameter in parameters {
                    self.values.entry(parameter).or_default().push(value);
                }
            }
        }
        self.values
    }
}

impl<'a> Visitor<'a> for Bindings<'a> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Assign(assign) => {
                for target in &assign.targets {
                    self.bind(target, &assign.value);
                }
            }
            Stmt::AnnAssign(assign) => {
                if let Some(value) = &assign.value {
                    self.bind(&assign.target, value);
                }
            }
            Stmt::AugAssign(assign) => self.bind(&assign.target, &assign.value),
            Stmt::For(each) => self.bind(&each.target, &each.iter),
            Stmt::FunctionDef(function) => {
                let parameters = &function.parameters;
                let names = (parameters.iter()).map(|parameter| parameter.name().as_str());
                let known = self.functions.entry(function.name.as_str()).or_default();
                known.extend(names);
            }
            _ => {}
        }
        walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Named(named) => self.bind(&named.target, &named.value),
            Expr::Call(call) => {
                if let Expr::Name(function) = &*call.func {
                    self.calls.push((&function.id, &call.arguments));
                }
            }
            _ => {}
        }
        walk_expr(self, expr);
    }

    fn visit_comprehension(&mut self, comprehension: &'a Comprehension) {
        self.bind(&comprehension.target, &comprehension.iter);
        walk_comprehension(self, comprehension);
    }

    fn visit_with_item(&mut self, item: &'a WithItem) {
        if let Some(name) = &item.optional_vars {
            self.bind(name, &item.context_expr);
        }
        walk_with_item(self, item);
    }
}

struct TypedTexts<'a> {
    values: HashMap<&'a str, Vec<&'a Expr>>,
    masks: Vec<Mask>,
    /// A name can have itself in its value.
    followed: HashSet<&'a str>,
    followed_fields: HashSet<&'a str>,
}

impl<'a> TypedTexts<'a> {
    /// Hides each text in an expression, and in the values of the names there.
    fn hide(&mut self, expr: &'a Expr) {
        let mut open = vec![expr];
        while let Some(expr) = open.pop() {
            each_expr(expr, &mut |part| match part {
                Expr::StringLiteral(_) | Expr::FString(_) => {
                    self.masks.push(Mask {
                        place: part.range().into(),
                        text: MASK.to_owned(),
                    });
                }
                // Hermes knows no `t'…'`, but it finds the texts between the fields.
                Expr::TString(template) => {
                    let texts = template
                        .value
                        .elements()
                        .filter_map(|part| part.as_literal());
                    self.masks.extend(texts.map(|text| Mask {
                        place: text.range().into(),
                        text: MASK.to_owned(),
                    }));
                }
                Expr::Name(name) if self.followed.insert(&name.id) => {
                    open.extend(self.values.get(&*name.id).into_iter().flatten());
                }
                _ => {}
            });
        }
    }

    /// Hides the field `text` of a `dict`, also if a name or `**` stands for the `dict`.
    fn hide_field(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Dict(dict) => {
                for item in &dict.items {
                    match &item.key {
                        None => self.hide_field(&item.value),
                        Some(key) if text_of(key) == Some("text") => self.hide(&item.value),
                        Some(_) => {}
                    }
                }
            }
            Expr::Name(name) if self.followed_fields.insert(&name.id) => {
                let values = self.values.get(&*name.id).cloned().unwrap_or_default();
                for value in values {
                    self.hide_field(value);
                }
            }
            _ => {}
        }
    }

    fn see_call(&mut self, call: &'a ExprCall) {
        let name = match &*call.func {
            Expr::Name(name) => name.id.as_str(),
            Expr::Attribute(attribute) => attribute.attr.as_str(),
            _ => "",
        };
        let place = match name {
            "fill_input" => Some(1),
            "type_text" => Some(0),
            _ => None,
        };
        let Arguments { args, keywords, .. } = &call.arguments;
        if let Some(place) = place {
            for (at, arg) in args.iter().enumerate() {
                // The text can be in `*args` too.
                if at == place || arg.is_starred_expr() {
                    self.hide(arg);
                }
            }
            for keyword in keywords {
                match keyword.arg.as_deref() {
                    Some("text") => self.hide(&keyword.value),
                    None => self.hide_field(&keyword.value),
                    Some(_) => {}
                }
            }
        } else if (args
            .iter()
            .chain(keywords.iter().map(|keyword| &keyword.value)))
        .any(|value| text_of(value).is_some_and(|text| text.ends_with("insertText")))
        {
            for keyword in keywords {
                if keyword.arg.as_deref() == Some("text") {
                    self.hide(&keyword.value);
                } else {
                    self.hide_field(&keyword.value);
                }
            }
            for arg in args {
                self.hide_field(arg);
            }
        }
    }
}

impl<'a> Visitor<'a> for TypedTexts<'a> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Call(call) = expr {
            self.see_call(call);
        }
        walk_expr(self, expr);
    }
}

fn text_of(expr: &Expr) -> Option<&str> {
    let text = expr.as_string_literal_expr()?;
    Some(text.value.to_str())
}

/// Calls `see` for the expression and each one inside.
fn each_expr<'a>(expr: &'a Expr, see: &mut dyn FnMut(&'a Expr)) {
    struct Each<'a, 's>(&'s mut dyn FnMut(&'a Expr));

    impl<'a> Visitor<'a> for Each<'a, '_> {
        fn visit_expr(&mut self, expr: &'a Expr) {
            (self.0)(expr);
            walk_expr(self, expr);
        }
    }
    Each(see).visit_expr(expr);
}

/// A text of Python or JavaScript in the code, found without the parser.
struct Text<'c> {
    /// Such as the `f` of `f'…'`.
    prefix: &'c str,
    /// Empty if the text has no end.
    quote: &'c str,
    end: usize,
}

impl Text<'_> {
    fn into_mask(self, start: usize) -> Mask {
        let Self { prefix, quote, end } = self;
        Mask {
            place: start..end,
            text: format!("{prefix}{quote}***{quote}"),
        }
    }
}

/// The text that starts at this place. One without its last quote goes to the end of the line.
fn text_at(code: &str, start: usize) -> Option<Text<'_>> {
    let bytes = code.as_bytes();
    let letters = bytes[start..].iter();
    let letters = letters
        .take_while(|byte| b"fFrRbBuU".contains(byte))
        .count();
    let quote_start = start + letters.min(2);
    let after = &bytes[quote_start..];
    let quote = QUOTES.iter().find(|quote| after.starts_with(quote));
    let quote_length = quote?.len();
    let quote = &code[quote_start..quote_start + quote_length];
    let prefix = &code[start..quote_start];
    let mut at = quote_start + quote_length;
    while at < bytes.len() {
        if bytes[at..].starts_with(quote.as_bytes()) {
            let end = at + quote_length;
            return Some(Text { prefix, quote, end });
        }
        if matches!(bytes[at], b'\r' | b'\n') && quote_length < 3 {
            break;
        }
        at += if bytes[at] == b'\\' { 2 } else { 1 };
    }
    Some(Text {
        prefix,
        quote: "",
        end: letter_end(code, at),
    })
}

/// The end of the letter at or before this place: after a `\\`, the scan can stop inside of a letter.
fn letter_end(code: &str, at: usize) -> usize {
    (at.min(code.len())..=code.len())
        .find(|&at| code.is_char_boundary(at))
        .unwrap_or(code.len())
}

fn starts_text(byte: u8) -> bool {
    b"'\"`\\".contains(&byte)
}

fn end_of_comment(bytes: &[u8], start: usize) -> usize {
    let length = (bytes[start..].iter()).position(|byte| matches!(byte, b'\r' | b'\n'));
    length.map_or(bytes.len(), |length| start + length)
}

/// The place of the `)` that ends the call around `at`.
fn end_of_call(code: &str, mut at: usize) -> usize {
    let bytes = code.as_bytes();
    let mut depth = 1;
    while at < bytes.len() {
        if starts_text(bytes[at])
            && let Some(text) = text_at(code, at)
        {
            at = text.end.max(at + 1);
            continue;
        }
        match bytes[at] {
            b'#' => {
                at = end_of_comment(bytes, at);
                continue;
            }
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return at;
        }
        at += 1;
    }
    bytes.len()
}

/// Each text between two places, also in a comment. After a text without an end, the scan does not know any more what is
/// inside a text, so it hides the rest.
fn texts_in(code: &str, start: usize, end: usize) -> Vec<Mask> {
    let bytes = code.as_bytes();
    let mut masks = Vec::new();
    let mut at = start;
    let mut comment_end = start;
    while at < end {
        if bytes[at] == b'#' && at >= comment_end {
            comment_end = end_of_comment(bytes, at);
        }
        let text = starts_text(bytes[at]).then(|| text_at(code, at)).flatten();
        let Some(text) = text else {
            at += 1;
            continue;
        };
        if text.quote.is_empty() && at >= comment_end {
            masks.push(Mask {
                place: at..end.max(text.end),
                text: format!("{}***", text.prefix),
            });
            break;
        }
        let next = text.end.max(at + 1);
        masks.push(text.into_mask(at));
        at = next;
    }
    masks
}
