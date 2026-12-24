//! The pictures of an answer for a client of the HTTP interface. It cannot read a file of this computer, so the picture
//! goes into the text itself.

use std::{fs, io, path::Path};

use base64::{Engine, prelude::BASE64_STANDARD};

use super::{
    Result,
    tags::{TAG, end_sign, may_send, path_in},
};
use crate::gateway::{
    access::ask::except,
    delivery::pattern::place,
    rules::{Rule, live::Live},
};

/// The most bytes of a picture.
const LARGEST: u64 = 5 * 1024 * 1024;
const KINDS: [(&str, &str); 6] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("bmp", "image/bmp"),
];

pub(super) const RULES: &[Rule] = &[flow!(
    "gateway.platforms.api_server:_resolve_media_to_data_urls",
    &[],
    |call, text: Option<String>| async {
        let Some(text) = text else {
            return Ok(None);
        };
        if !text.contains("MEDIA:") {
            return Ok(Some(text));
        }
        let any = Live::argument(call, "text");
        let shown = except(with_pictures(&any, &text).await)?;
        Ok(Some(shown.ok().flatten().unwrap_or(text)))
    }
)];

/// The text with its pictures. `None` is a text without a picture that may go out.
async fn with_pictures(any: &Live<'_>, text: &str) -> Result<Option<String>> {
    // The sign of the model service at the end is not a part of the last path.
    let text = end_sign(text).map_or(text, |sign| &text[..sign.start]);
    let (mut shown, mut end) = (String::new(), 0);
    for found in TAG.all(text) {
        let Some(path) = may_send(any, path_in(&found)).await? else {
            continue;
        };
        let tag = place(&found);
        if let Some(picture) = picture(Path::new(&path)) {
            shown.push_str(&text[end..tag.start]);
            shown.push_str(&picture);
            end = tag.end;
        }
    }
    shown.push_str(&text[end..]);
    Ok((end > 0).then_some(shown))
}

/// `None` is a file of another kind, one that is too large, or one that nobody can read.
fn picture(path: &Path) -> Option<String> {
    let ending = path.extension()?.to_str()?.to_lowercase();
    let (_, kind) = KINDS.iter().find(|(name, _)| *name == ending)?;
    let read = || -> io::Result<Option<Vec<u8>>> {
        let is_large = fs::metadata(path)?.len() > LARGEST;
        (!is_large).then(|| fs::read(path)).transpose()
    };
    let content = BASE64_STANDARD.encode(read().ok()??);
    Some(format!("![image](data:{kind};base64,{content})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_small_picture_goes_into_the_text() {
        let folder = tempfile::tempdir().unwrap();
        let file = |name: &str, content: &[u8]| {
            let path = folder.path().join(name);
            fs::write(&path, content).unwrap();
            picture(&path)
        };
        let shown = "![image](data:image/jpeg;base64,YWJj)";
        assert_eq!(file("a.JPG", b"abc").as_deref(), Some(shown));
        assert_eq!(file("notes.txt", b"abc"), None);
        let too_large = vec![0; 5 * 1024 * 1024 + 1];
        assert_eq!(file("large.png", &too_large), None);
        assert_eq!(picture(&folder.path().join("missing.png")), None);
    }
}
