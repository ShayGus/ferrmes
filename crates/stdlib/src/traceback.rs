//! `traceback`. Rust has no frames of Python, so an error is its text and its causes, and a stack is
//! empty.

use crate::prelude::*;

/// The class as a traceback names it: `ValueError`, `json.decoder.JSONDecodeError`.
fn class_of(class: &str) -> String {
    let class = class.replace(':', ".");
    class
        .strip_prefix("builtins.")
        .map_or_else(|| class.clone(), str::to_owned)
}

/// One line with the class and the text of an error.
fn only(error: &Val) -> String {
    let Val::Object(object) = error else {
        return format!("{}\n", error.to_text());
    };
    let (class, text) = (class_of(object.class()), error.to_text());
    if text.is_empty() {
        format!("{class}\n")
    } else {
        format!("{class}: {text}\n")
    }
}

/// `traceback.format_exception(error)`, or with the old form `(class, error, traceback)`.
async fn format_exception(args: Args, world: &World) -> Result<Vec<String>> {
    let first = args.need(0, "exc")?;
    let mut error = args.given(1, "value").unwrap_or(first).clone();
    let mut lines = vec![only(&error)];
    while let Ok(cause) = world.get(&error, "__cause__").await
        && !cause.is_none()
    {
        lines.push(
            "\nThe above exception was the direct cause of the following exception:\n\n".to_owned(),
        );
        lines.push(only(&cause));
        error = cause;
    }
    lines.reverse();
    Ok(lines)
}

/// `traceback.print_exception(error, file=None)`, or with the old form `(class, error, traceback, limit, file)`.
async fn print_exception(args: Args, world: &World) -> Result<()> {
    let file = args.given(4, "file").filter(|file| !file.is_none());
    let file = file.cloned().unwrap_or_else(crate::sys::errors);
    let lines = format_exception(args, world).await?;
    let text = Args::new([lines.concat().into()]);
    world.call(&file, "write", text).await.map(drop)
}

fn list(lines: Vec<String>) -> Val {
    lines.into_iter().map(Val::from).collect()
}

macro_rules! nothing {
    () => {
        quick!(|_: &Args| Ok::<_, Error>(list(Vec::new())))
    };
}

pub(crate) static NAMES: Names = &[
    (
        "traceback:format_exception",
        calls!(async |args: Args, world: &World| format_exception(args, world).await.map(list)),
    ),
    (
        "traceback:format_exception_only",
        quick!(|args: &Args| {
            let error = args
                .given(1, "value")
                .map_or_else(|| args.need(0, "exc"), Ok)?;
            Ok::<_, Error>(list(vec![only(error)]))
        }),
    ),
    (
        "traceback:print_exception",
        calls!(async |args: Args, world: &World| print_exception(args, world).await),
    ),
    ("traceback:format_stack", nothing!()),
    ("traceback:extract_tb", nothing!()),
    ("traceback:extract_stack", nothing!()),
    ("traceback:format_tb", nothing!()),
    ("traceback:walk_stack", nothing!()),
    ("traceback:walk_tb", nothing!()),
    (
        "traceback:print_stack",
        quick!(|_: &Args| Ok::<_, Error>(())),
    ),
    (
        "sys:_current_frames",
        quick!(|_: &Args| Ok::<_, Error>(Val::from_iter::<[(Val, Val); 0]>([]))),
    ),
];
