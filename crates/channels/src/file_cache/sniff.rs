//! Finds the format of a file from its first bytes, with the rules of Hermes.

/// If the data starts like an image that Hermes takes.
pub(super) fn is_image(data: &[u8]) -> bool {
    match data {
        [b'\x89', b'P', b'N', b'G', b'\r', b'\n', b'\x1a', b'\n', ..]
        | [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..]
        | [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => true,
        [b'\xff', b'\xd8', b'\xff', ..] | [b'B', b'M', ..] => data.len() >= 4,
        // A photo of a phone. The first number is the length of this part, and it must be possible.
        [a, b, c, d, b'f', b't', b'y', b'p', brand @ ..] => {
            let length = u32::from_be_bytes([*a, *b, *c, *d]);
            const BRANDS: [&[u8]; 10] = [
                b"avif", b"avis", b"heic", b"heix", b"hevc", b"hevx", b"mif1", b"msf1", b"heim",
                b"heis",
            ];
            length >= 16
                && data.len() as u64 >= length.into()
                && BRANDS.iter().any(|name| brand.starts_with(name))
        }
        _ => false,
    }
}

/// The extension for the format of a sound.
pub(super) fn audio_extension(data: &[u8]) -> Option<&'static str> {
    Some(match data {
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => ".m4a",
        [b'O', b'g', b'g', b'S', ..] => ".ogg",
        [b'f', b'L', b'a', b'C', ..] => ".flac",
        [b'I', b'D', b'3', ..] => ".mp3",
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'A',
            b'V',
            b'E',
            ..,
        ] => ".wav",
        // Both formats start with 11 bits that are set. The next bits tell them apart.
        [0xff, second, ..] if second & 0xf6 == 0xf0 => ".aac",
        [0xff, second, ..] if second & 0xe0 == 0xe0 => ".mp3",
        [0x1a, 0x45, 0xdf, 0xa3, ..] => ".webm",
        _ => return None,
    })
}
