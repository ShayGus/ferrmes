//! `unicodedata`: the forms of a letter that has more than one.

use unicode_normalization::UnicodeNormalization;

use crate::prelude::*;

fn normalize(args: &Args) -> Result<String> {
    let text = args.text(1, "unistr")?.chars();
    match args.text(0, "form")? {
        "NFC" => Ok(text.nfc().collect()),
        "NFD" => Ok(text.nfd().collect()),
        "NFKC" => Ok(text.nfkc().collect()),
        "NFKD" => Ok(text.nfkd().collect()),
        _ => Err(value_error("invalid normalization form")),
    }
}

pub(crate) static NAMES: Names = &[("unicodedata:normalize", quick!(normalize))];
