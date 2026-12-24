//! `stat`: what the mode of a file says.

use crate::{forms::value, prelude::*};

pub(crate) const FILE: u32 = 0o100_000;
pub(crate) const FOLDER: u32 = 0o040_000;
pub(crate) const LINK: u32 = 0o120_000;
pub(crate) const SOCKET: u32 = 0o140_000;
pub(crate) const PIPE: u32 = 0o010_000;
pub(crate) const BLOCKS: u32 = 0o060_000;
pub(crate) const LETTERS: u32 = 0o020_000;

/// `stat.S_IFMT(mode)`.
pub(crate) const fn kind(mode: u32) -> u32 {
    mode & 0o170_000
}

fn mode(args: &Args) -> Result<u32> {
    let mode = u32::try_from(args.need_whole(0, "mode")?);
    mode.map_err(|_| Error::new("builtins:OverflowError", "mode out of range"))
}

/// `stat.filemode(mode)`, such as `-rw-r--r--`.
fn filemode(args: &Args) -> Result<String> {
    let mode = mode(args)?;
    let first = match kind(mode) {
        LINK => 'l',
        SOCKET => 's',
        FILE => '-',
        BLOCKS => 'b',
        FOLDER => 'd',
        LETTERS => 'c',
        PIPE => 'p',
        _ => '?',
    };
    let mut text = String::from(first);
    for (place, letters) in [(6, ['s', 'S']), (3, ['s', 'S']), (0, ['t', 'T'])] {
        let has = |bit: u32| mode >> (place + bit) & 1 == 1;
        let special = mode >> (9 + place / 3) & 1 == 1;
        text.push(if has(2) { 'r' } else { '-' });
        text.push(if has(1) { 'w' } else { '-' });
        text.push(match (special, has(0)) {
            (true, true) => letters[0],
            (true, false) => letters[1],
            (false, true) => 'x',
            (false, false) => '-',
        });
    }
    Ok(text)
}

pub(crate) static NAMES: Names = &[
    ("stat:S_IEXEC", value!(0o100)),
    ("stat:S_IWRITE", value!(0o200)),
    (
        "stat:S_ISREG",
        quick!(|args: &Args| Ok(kind(mode(args)?) == FILE)),
    ),
    (
        "stat:S_ISDIR",
        quick!(|args: &Args| Ok(kind(mode(args)?) == FOLDER)),
    ),
    (
        "stat:S_ISLNK",
        quick!(|args: &Args| Ok(kind(mode(args)?) == LINK)),
    ),
    (
        "stat:S_ISSOCK",
        quick!(|args: &Args| Ok(kind(mode(args)?) == SOCKET)),
    ),
    (
        "stat:S_ISFIFO",
        quick!(|args: &Args| Ok(kind(mode(args)?) == PIPE)),
    ),
    (
        "stat:S_ISBLK",
        quick!(|args: &Args| Ok(kind(mode(args)?) == BLOCKS)),
    ),
    (
        "stat:S_ISCHR",
        quick!(|args: &Args| Ok(kind(mode(args)?) == LETTERS)),
    ),
    ("stat:S_IFMT", quick!(|args: &Args| Ok(kind(mode(args)?)))),
    (
        "stat:S_IMODE",
        quick!(|args: &Args| Ok(mode(args)? & 0o7777)),
    ),
    ("stat:filemode", quick!(filemode)),
    ("stat:S_IFREG", value!(FILE)),
    ("stat:S_IFDIR", value!(FOLDER)),
    ("stat:S_IFLNK", value!(LINK)),
    ("stat:S_IFSOCK", value!(SOCKET)),
    ("stat:S_IRWXU", value!(0o700)),
    ("stat:S_IRUSR", value!(0o400)),
    ("stat:S_IWUSR", value!(0o200)),
    ("stat:S_IXUSR", value!(0o100)),
    ("stat:S_IRWXG", value!(0o070)),
    ("stat:S_IRGRP", value!(0o040)),
    ("stat:S_IWGRP", value!(0o020)),
    ("stat:S_IXGRP", value!(0o010)),
    ("stat:S_IRWXO", value!(0o007)),
    ("stat:S_IROTH", value!(0o004)),
    ("stat:S_IWOTH", value!(0o002)),
    ("stat:S_IXOTH", value!(0o001)),
    ("stat:S_ISUID", value!(0o4000)),
    ("stat:S_ISGID", value!(0o2000)),
    ("stat:S_ISVTX", value!(0o1000)),
];
