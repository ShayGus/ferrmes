//! Read timing information from the upload buffer before asking ffprobe.
//! Only the containers that can be sent to Telegram's audio players need
//! native probes. Missing or unusable timing information falls through.

fn bytes<const N: usize>(data: &[u8], offset: usize) -> Option<[u8; N]> {
    data.get(offset..)?.get(..N)?.try_into().ok()
}

fn little(data: &[u8], offset: usize) -> Option<u64> {
    Some(u64::from(u32::from_le_bytes(bytes(data, offset)?)))
}

fn big(data: &[u8], offset: usize) -> Option<u64> {
    Some(u64::from(u32::from_be_bytes(bytes(data, offset)?)))
}

// Python rounds half-seconds to the nearest even integer.
fn duration(ticks: u64, rate: u64) -> Option<u64> {
    let whole = ticks.checked_div(rate)?;
    let rest = ticks % rate;
    let up = rest > rate - rest || (rest == rate - rest && whole % 2 == 1);
    let seconds = whole + u64::from(up);
    (seconds > 0).then_some(seconds)
}

fn wav(data: &[u8]) -> Option<u64> {
    let (frames, rate) = wav_frames(data)?;
    duration(frames, rate)
}

/// How many sound frames a WAV file says that it has, and how many of them play in a second.
#[must_use]
pub fn wav_frames(data: &[u8]) -> Option<(u64, u64)> {
    let mut chunks = data
        .strip_prefix(b"RIFF")?
        .get(4..)?
        .strip_prefix(b"WAVE")?;
    let mut format = None;
    while !chunks.is_empty() {
        let size = little(chunks, 4)?;
        if chunks.starts_with(b"data") {
            let (width, rate) = format?;
            return Some((size.checked_div(width)?, rate));
        }
        let length = usize::try_from(size).ok()?;
        let body = chunks.get(8..)?;
        if chunks.starts_with(b"fmt ") {
            let fmt = body.get(..length)?;
            let codec = u16::from_le_bytes(bytes(fmt, 0)?);
            if codec != 1 && !(codec == 0xfffe && little(fmt, 24)? == 1) {
                return None;
            }
            let channels = u64::from(u16::from_le_bytes(bytes(fmt, 2)?));
            let bits = u64::from(u16::from_le_bytes(bytes(fmt, 14)?));
            format = Some((channels * bits.div_ceil(8), little(fmt, 4)?));
        }
        chunks = body.get(length.checked_add(length % 2)?..)?;
    }
    None
}

fn ogg(data: &[u8]) -> Option<u64> {
    let serial = data.get(14..18)?;
    let packet = data.get(27 + usize::from(*data.get(26)?)..)?;
    let (rate, skip) = if packet.starts_with(b"OpusHead") {
        (48_000, u64::from(u16::from_le_bytes(bytes(packet, 10)?)))
    } else if packet.starts_with(b"\x01vorbis") {
        (little(packet, 12)?, 0)
    } else {
        return None;
    };
    // An Ogg page has at most 255 lacing values of at most 255 bytes each.
    let tail = &data[data.len().saturating_sub(27 + 255 * 256)..];
    let end = tail.windows(5).rposition(|w| w == b"OggS\0")?;
    let page = &tail[end..];
    if page.get(14..18)? != serial || page.get(5)? & 4 == 0 {
        return None;
    }
    let segments = page.get(27..27 + usize::from(*page.get(26)?))?;
    let size: usize = segments.iter().copied().map(usize::from).sum();
    if 27 + segments.len() + size > page.len() {
        return None;
    }
    let granule = u64::from_le_bytes(bytes(page, 6)?);
    if granule == u64::MAX {
        return None;
    }
    duration(granule.checked_sub(skip)?, rate)
}

fn mp3(mut data: &[u8]) -> Option<u64> {
    if data.starts_with(b"ID3") {
        let mut size = 0usize;
        for byte in data.get(6..10)? {
            if byte & 128 != 0 {
                return None;
            }
            size = size * 128 + usize::from(*byte);
        }
        data = data.get(10 + size..)?;
    }
    let [sync, version, rates, mode] = bytes(data, 0)?;
    if sync != 0xff || version & 0xe6 != 0xe2 {
        return None;
    }
    let divisor = match version >> 3 & 3 {
        3 => 1,
        2 => 2,
        0 => 4,
        _ => return None,
    };
    let rate = [44_100u64, 48_000, 32_000].get(usize::from((rates >> 2) & 3))? / divisor;
    let mono = mode >> 6 == 3;
    let (side, samples) = match (divisor, mono) {
        (1, true) => (17, 1152),
        (1, false) => (32, 1152),
        (_, true) => (9, 576),
        (_, false) => (17, 576),
    };
    let info = data.get(4 + side..)?;
    if info.starts_with(b"Xing") || info.starts_with(b"Info") {
        if big(info, 4)? & 1 == 0 {
            return None;
        }
        return duration(big(info, 8)? * samples, rate);
    }
    let index = usize::from(rates >> 4).checked_sub(1)?;
    let table = if divisor == 1 {
        [
            32u64, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
        ]
    } else {
        [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160]
    };
    let bitrate = table.get(index)? * 1000;
    let frame = samples * bitrate / (8 * rate) + u64::from(rates >> 1 & 1);
    let next = data.get(usize::try_from(frame).ok()?..)?;
    if !next.starts_with(&[sync, version]) || next.get(2)? & 0xfc != rates & 0xfc {
        return None;
    }
    duration(u64::try_from(data.len()).ok()?.checked_mul(8)?, bitrate)
}

fn atom(mut data: &[u8], kind: [u8; 4]) -> Option<&[u8]> {
    while !data.is_empty() {
        let (start, end) = match big(data, 0)? {
            0 => (8, data.len()),
            1 => (
                16,
                usize::try_from(u64::from_be_bytes(bytes(data, 8)?)).ok()?,
            ),
            size => (8, usize::try_from(size).ok()?),
        };
        let body = data.get(start..end)?;
        if data.get(4..8)? == kind {
            return Some(body);
        }
        data = data.get(end..)?;
    }
    None
}

fn m4a(data: &[u8]) -> Option<u64> {
    let media = atom(atom(atom(data, *b"moov")?, *b"trak")?, *b"mdia")?;
    if atom(media, *b"hdlr")?.get(8..12)? != b"soun" {
        return None;
    }
    let time = atom(media, *b"mdhd")?;
    match time.first()? {
        0 => duration(big(time, 16)?, big(time, 12)?),
        1 => duration(u64::from_be_bytes(bytes(time, 24)?), big(time, 20)?),
        _ => None,
    }
}

pub(super) fn seconds(data: &[u8]) -> Option<u64> {
    if data.starts_with(b"RIFF") {
        wav(data)
    } else if data.starts_with(b"OggS\0") {
        ogg(data)
    } else if data.get(4..8) == Some(b"ftyp") {
        m4a(data)
    } else {
        mp3(data)
    }
}
