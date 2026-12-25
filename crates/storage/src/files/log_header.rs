//! The start of the write-ahead log.

use std::{fs::File, io, io::Read, path::Path};

use crate::hermes_format::os_error;

use super::{LOG, beside};

/// Why `SQLite` did not write the start of this log, or nothing if all is right. A missing or an empty log is right.
///
/// A connection that did not see the damage still trusts its own list of the log. It would copy the damaged parts into
/// the database. `SQLite` has no locks on this file, so it can be opened and closed.
pub(crate) fn damage(database: &Path) -> Option<String> {
    let path = beside(database, LOG);
    let mut start = Vec::new();
    let read = File::open(&path).and_then(|file| file.take(32).read_to_end(&mut start));
    match read {
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => {
            let error = os_error(&error, &[&path]);
            Some(format!("an unreadable WAL header ({error})"))
        }
        Ok(0) => None,
        Ok(length) => match start.first_chunk() {
            None => Some(format!("a truncated WAL header ({length} bytes)")),
            Some(header) => problem(header).map(str::to_owned),
        },
    }
}

fn problem(header: &[u8; 32]) -> Option<&'static str> {
    let (words, _) = header.as_chunks::<4>();
    let [magic, version, page_size, ..] = *words else {
        return None;
    };
    let magic = u32::from_be_bytes(magic);
    let page_size = u32::from_be_bytes(page_size);
    let is_known = matches!(magic, 0x377F_0682 | 0x377F_0683)
        && u32::from_be_bytes(version) == 3_007_000
        && page_size.is_power_of_two()
        && (512..=65_536).contains(&page_size);
    if !is_known {
        return Some("a WAL header SQLite did not write");
    }
    // The last bit of the first number says in which order the check sum takes the bytes.
    let number = if magic & 1 == 1 {
        u32::from_be_bytes
    } else {
        u32::from_le_bytes
    };
    let (parts, sums) = words.split_at(6);
    let (mut first, mut second) = (0_u32, 0_u32);
    for [one, two] in parts.as_chunks::<2>().0 {
        first = first.wrapping_add(number(*one)).wrapping_add(second);
        second = second.wrapping_add(number(*two)).wrapping_add(first);
    }
    let is_right = sums == [first.to_be_bytes(), second.to_be_bytes()];
    (!is_right).then_some("a WAL header with a bad checksum")
}

#[cfg(test)]
mod tests {
    use std::fs;

    use rusqlite::Connection;

    use super::*;

    #[test]
    fn only_a_log_of_sqlite_is_right() -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let log = beside(&path, LOG);
        assert_eq!(damage(&path), None);
        fs::write(&log, "")?;
        assert_eq!(damage(&path), None);
        fs::remove_file(&log)?;

        let conn = Connection::open(&path)?;
        conn.pragma_update(None, "journal_mode", "wal")?;
        conn.execute_batch("CREATE TABLE t (x)")?;
        assert_eq!(damage(&path), None);

        let right = fs::read(&log)?;
        for (place, value, expected) in [
            (0, 0, "a WAL header SQLite did not write"),
            (7, 0, "a WAL header SQLite did not write"),
            (10, 0, "a WAL header SQLite did not write"),
            (16, right[16] ^ 1, "a WAL header with a bad checksum"),
            (31, right[31] ^ 1, "a WAL header with a bad checksum"),
        ] {
            let mut wrong = right.clone();
            wrong[place] = value;
            fs::write(&log, wrong)?;
            assert_eq!(damage(&path).as_deref(), Some(expected), "{place}");
        }
        // The other order of the bytes. Hermes v1.0.8 says that this start is right.
        let mut other = [0; 32];
        base16ct::lower::decode(
            "377f0683002de218000010000000000101020304050607081706e9dcc2e5d89e",
            &mut other,
        )?;
        fs::write(&log, other)?;
        assert_eq!(damage(&path), None);
        fs::write(&log, &right[..31])?;
        assert_eq!(
            damage(&path).as_deref(),
            Some("a truncated WAL header (31 bytes)")
        );
        fs::remove_file(&log)?;
        fs::create_dir(&log)?;
        let unreadable = format!(
            "an unreadable WAL header ([Errno 21] Is a directory: '{}')",
            log.display()
        );
        assert_eq!(damage(&path), Some(unreadable));
        Ok(())
    }
}
