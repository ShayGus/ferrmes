//! `gettext`, as it is without files of other languages. Hermes has none for the texts of Python.

use crate::prelude::*;

pub(crate) static NAMES: Names = &[
    (
        "gettext:gettext",
        quick!(|args: &Args| args.need(0, "message").cloned()),
    ),
    (
        "gettext:ngettext",
        quick!(|args: &Args| {
            let is_one = args.need_whole(2, "n")? == 1;
            let (place, name) = if is_one { (0, "msgid1") } else { (1, "msgid2") };
            args.need(place, name).cloned()
        }),
    ),
];
