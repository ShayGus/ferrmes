//! Finds the format of a file from its first bytes, with the rules of Hermes.

/// If the data starts like an image that Hermes takes.
pub(super) fn is_image(data: &[u8]) -> bool {
    let has = |place, mark| has_mark(data, place, mark);
    has(0, b"\x89PNG\r\n\x1a\n")
        || has(0, b"GIF87a")
        || has(0, b"GIF89a")
        || (has(0, b"RIFF") && has(8, b"WEBP"))
        || (data.len() >= 4 && (has(0, b"\xff\xd8\xff") || has(0, b"BM")))
        || is_phone_photo(data)
}

fn has_mark(data: &[u8], place: usize, mark: &[u8]) -> bool {
    data.get(place..).is_some_and(|data| data.starts_with(mark))
}

/// The first number is the length of the first part, and it must be possible.
fn is_phone_photo(data: &[u8]) -> bool {
    const BRANDS: [&[u8]; 10] = [
        b"avif", b"avis", b"heic", b"heix", b"hevc", b"hevx", b"mif1", b"msf1", b"heim", b"heis",
    ];
    let length = data.first_chunk().copied().map_or(0, u32::from_be_bytes);
    has_mark(data, 4, b"ftyp")
        && length >= 16
        && data.len() as u64 >= length.into()
        && BRANDS.iter().any(|brand| has_mark(data, 8, brand))
}

/// The extension for the format of a sound.
pub(super) fn audio_extension(data: &[u8]) -> Option<&'static str> {
    let has = |place, mark| has_mark(data, place, mark);
    Some(match data {
        _ if has(4, b"ftyp") => ".m4a",
        _ if has(0, b"OggS") => ".ogg",
        _ if has(0, b"fLaC") => ".flac",
        _ if has(0, b"ID3") => ".mp3",
        _ if has(0, b"RIFF") && has(8, b"WAVE") => ".wav",
        // Both formats start with 11 bits that are set. The next bits tell them apart.
        [0xff, second, ..] if second & 0xf6 == 0xf0 => ".aac",
        [0xff, second, ..] if second & 0xe0 == 0xe0 => ".mp3",
        _ if has(0, b"\x1a\x45\xdf\xa3") => ".webm",
        _ => return None,
    })
}
