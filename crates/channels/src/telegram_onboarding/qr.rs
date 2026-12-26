//! Match the QR terminal output selected by Hermes. The same payload can
//! have several valid encodings. Python switches modes at runs of 20 and
//! scores the masks with the format and version positions blank.

use qrcode::{
    Color, EcLevel, Version,
    bits::Bits,
    canvas::{Canvas, MaskPattern},
    ec::construct_codewords,
};

const LEVEL: EcLevel = EcLevel::L;
const MODES: [MaskPattern; 8] = [
    MaskPattern::Checkerboard,
    MaskPattern::HorizontalLines,
    MaskPattern::VerticalLines,
    MaskPattern::DiagonalLines,
    MaskPattern::LargeCheckerboard,
    MaskPattern::Fields,
    MaskPattern::Diamonds,
    MaskPattern::Meadow,
];

fn alphanumeric(b: u8) -> bool {
    b.is_ascii_uppercase() || b.is_ascii_digit() || b" $%*+-./:".contains(&b)
}

// Split numeric runs first. Only the remaining chunks can contain a
// separate alphanumeric run. Everything else is sent as UTF-8 bytes.
fn segments(bytes: &[u8], numeric: bool, minimum: usize, bits: &mut Bits) -> qrcode::QrResult<()> {
    let fits = |b: u8| {
        if numeric {
            b.is_ascii_digit()
        } else {
            alphanumeric(b)
        }
    };
    let mut start = 0;
    let mut pos = 0;
    let other = |rest: &[u8], bits: &mut Bits| {
        if rest.is_empty() {
            Ok(())
        } else if numeric {
            segments(rest, false, minimum, bits)
        } else {
            bits.push_byte_data(rest)
        }
    };
    while pos < bytes.len() {
        if !fits(bytes[pos]) {
            pos += 1;
            continue;
        }
        let from = pos;
        while pos < bytes.len() && fits(bytes[pos]) {
            pos += 1;
        }
        if pos - from >= minimum {
            other(&bytes[start..from], bits)?;
            if numeric {
                bits.push_numeric_data(&bytes[from..pos])?;
            } else {
                bits.push_alphanumeric_data(&bytes[from..pos])?;
            }
            start = pos;
        }
    }
    other(&bytes[start..], bits)
}

fn encode(payload: &[u8]) -> Option<Bits> {
    // The largest all-numeric QR code (version 40, level L).
    if payload.len() > 7089 {
        return None;
    }
    for version in 1..=40 {
        let mut bits = Bits::new(Version::Normal(version));
        if segments(payload, true, 20.min(payload.len()), &mut bits).is_ok()
            && bits.push_terminator(LEVEL).is_ok()
        {
            return Some(bits);
        }
    }
    None
}

// ISO/IEC 18004 mask penalties for runs and finder-like patterns.
fn line_penalty(line: &[bool]) -> usize {
    let runs: usize = line
        .chunk_by(|a, b| a == b)
        .filter(|run| run.len() >= 5)
        .map(|run| run.len() - 2)
        .sum();
    let mut window = 0u16;
    let mut finders = 0;
    for (index, &dark) in line.iter().enumerate() {
        window = (window << 1 | u16::from(dark)) & 0x7ff;
        if index >= 10 && matches!(window, 0b101_1101_0000 | 0b000_0101_1101) {
            finders += 1;
        }
    }
    runs + 40 * finders
}

fn penalty(colors: &[Color], width: usize) -> usize {
    let mut grid: Vec<_> = colors.iter().map(|&color| color == Color::Dark).collect();
    for i in 0..9 {
        if i != 6 {
            grid[8 * width + i] = false;
            grid[i * width + 8] = false;
        }
    }
    for i in width - 8..width {
        grid[8 * width + i] = false;
        grid[i * width + 8] = false;
    }
    // From version 7 on, both version blocks are filled after mask selection.
    if width >= 45 {
        for x in 0..6 {
            for y in width - 11..width - 8 {
                grid[y * width + x] = false;
                grid[x * width + y] = false;
            }
        }
    }
    let dark = grid.iter().filter(|&&b| b).count();
    let mut score = 10 * ((20 * dark).abs_diff(10 * grid.len()) / grid.len());
    let mut col = Vec::with_capacity(width);
    for (y, row) in grid.chunks_exact(width).enumerate() {
        col.clear();
        col.extend(grid[y..].iter().step_by(width).copied());
        score += line_penalty(row) + line_penalty(&col);
        if y != 0 {
            let previous = &grid[(y - 1) * width..y * width];
            for (top, bottom) in previous.windows(2).zip(row.windows(2)) {
                if top[0] == top[1] && top == bottom {
                    score += 3;
                }
            }
        }
    }
    score
}

pub(super) fn render(payload: &str) -> Option<String> {
    let bits = encode(payload.as_bytes())?;
    let version = bits.version();
    let width = usize::try_from(version.width()).ok()?;
    let (data, checks) = construct_codewords(&bits.into_bytes(), version, LEVEL).ok()?;
    let mut canvas = Canvas::new(version, LEVEL);
    canvas.draw_all_functional_patterns();
    canvas.draw_data(&data, &checks);
    let pixels = MODES
        .into_iter()
        .map(|mask| {
            let mut copy = canvas.clone();
            copy.apply_mask(mask);
            copy.into_colors()
        })
        .min_by_key(|colors| penalty(colors, width))?;
    let dark = |x: usize, y: usize| {
        if y == width + 2 {
            return true;
        }
        x > 0 && x <= width && y > 0 && y <= width && pixels[(y - 1) * width + x - 1] == Color::Dark
    };
    let mut text = String::new();
    for y in (0..width + 2).step_by(2) {
        for x in 0..width + 2 {
            text.push(match (dark(x, y), dark(x, y + 1)) {
                (false, false) => '█',
                (true, false) => '▄',
                (false, true) => '▀',
                (true, true) => '\u{a0}',
            });
        }
        text.push('\n');
    }
    Some(text)
}
