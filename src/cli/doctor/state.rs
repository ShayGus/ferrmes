//! The checks of `state.db`.

use std::path::Path;

use ferrmes_storage::{Health, Statistics, StoreAdmin, StoreError, disk_space::shown_home};

use super::report::{Report, Screen};
use crate::cli::terminal::with_commas;
use crate::gateway::{CommandHome, describe_gateway};

const MB: u64 = 1 << 20;
/// A larger file gets an advice.
const LARGE: i64 = 1 << 30;

/// The checks of one file.
struct Check<'a> {
    screen: &'a Screen,
    must_fix: bool,
    report: &'a mut Report,
    admin: StoreAdmin,
    /// The path in a text for the person.
    shown: String,
    home: &'a Path,
}

/// A damage that a repair can remove, with the texts about it.
struct Damage {
    /// `{count}` is the number of the chats.
    repaired: &'static str,
    not_repaired: &'static str,
    failed: &'static str,
    advice: &'static str,
}

const INDEX: Damage = Damage {
    repaired: "Repaired state.db FTS write health",
    not_repaired: "state.db FTS write-health repair did not recover automatically",
    failed: "state.db FTS write corruption and auto-repair failed — restore from the backup copy beside state.db",
    advice: "state.db FTS write corruption — run 'hermes doctor --fix' (or 'hermes sessions repair') to rebuild the \
             FTS index",
};
const SCHEMA: Damage = Damage {
    repaired: "Repaired state.db schema ({count} sessions recovered)",
    not_repaired: "state.db schema repair did not recover automatically",
    failed: "state.db schema malformed and auto-repair failed — restore from the backup copy beside state.db",
    advice: "state.db schema malformed — run 'hermes doctor --fix' (or 'hermes sessions repair') to recover hidden \
             sessions",
};

/// The error is about the settings: another program has the chats.
pub(super) fn check(
    home: &CommandHome,
    screen: &Screen,
    must_fix: bool,
    report: &mut Report,
) -> Result<(), StoreError> {
    let mut check = Check {
        screen,
        must_fix,
        report,
        admin: home.admin()?,
        shown: format!("{}/state.db", shown_home(&home.given)),
        home: &home.given,
    };
    // To look at the new log is to open the file one more time, so nothing else may run then.
    if check.finds_deleted_log() {
        return Ok(());
    }
    if check.admin.path().exists() {
        check.look_at_health();
        check.show_statistics();
    } else {
        let text = format!(
            "{} not created yet (will be created on first session)",
            check.shown
        );
        screen.tell(&text);
    }
    check.look_at_log();
    Ok(())
}

impl Check<'_> {
    fn gateway_note(&self) -> String {
        describe_gateway(self.home).map_or_else(String::new, |gateway| format!(" ({gateway})"))
    }

    fn finds_deleted_log(&mut self) -> bool {
        let holders = self.admin.deleted_log_holders();
        if holders.is_empty() {
            return false;
        }
        let names = holders.join(", ");
        self.screen.warn(
            &format!(
                "{}: {} process(es) still hold a retired WAL generation ({names})",
                self.shown,
                holders.len()
            ),
            "(every new session refuses to open until they exit; health/stats probes skipped)",
        );
        self.report.issues.push(format!(
            "state.db retired WAL generation held by {names}{} — stop the host gateway, dashboard and cron writers \
             among them ('hermes {}gateway stop' stops the ONE host process serving every profile, quit the Desktop \
             app), do not delete the WAL yourself, then rerun 'hermes doctor'",
            self.gateway_note(),
            self.admin.profile_option()
        ));
        true
    }

    fn look_at_health(&mut self) {
        let count = match self.admin.session_count() {
            Ok(count) => count,
            Err(error) => return self.sort_out(&error.to_string()),
        };
        self.screen
            .good(&format!("{} exists ({count} sessions)", self.shown), "");
        // The number is there also when each write fails because of a damaged search index.
        let health = match self.admin.health_beside_others(self.must_fix) {
            Ok(health) => health,
            Err(error) => return self.sort_out(&error.to_string()),
        };
        match health {
            Health::Works => {}
            Health::Skipped => self.screen.tell(
                "state.db write-health probe skipped: store is held by a live writer and larger than 1 GB (run 'hermes \
                 doctor --fix' to probe it)",
            ),
            Health::Unknown(reason) => self.screen.warn(
                &format!("{} write-health probe could not run", self.shown),
                &format!("({reason})"),
            ),
            Health::Damaged(reason) => {
                if !self.finds_structural_damage(&reason) {
                    self.screen.warn(
                        &format!(
                            "{} fails a write-health probe (FTS index may be corrupt)",
                            self.shown
                        ),
                        &format!("({reason})"),
                    );
                    self.repair(&INDEX);
                }
            }
        }
    }

    /// The file does not even say how many chats it has.
    fn sort_out(&mut self, error: &str) {
        if self.finds_structural_damage(error) {
            return;
        }
        let text = error.to_lowercase();
        let is_schema = [
            "malformed database schema",
            "database disk image is malformed",
        ];
        if !is_schema.iter().any(|marker| text.contains(marker)) {
            let text = format!("{} exists but has issues: {error}", self.shown);
            self.screen.warn(&text, "");
            return;
        }
        self.screen.warn(
            &format!(
                "{} schema is malformed (sessions hidden until repaired)",
                self.shown
            ),
            &format!("({error})"),
        );
        self.repair(&SCHEMA);
    }

    /// A new search index cannot repair the tables of the chats, so this damage comes first.
    fn finds_structural_damage(&mut self, reason: &str) -> bool {
        if !self.admin.has_structural_damage() {
            return false;
        }
        self.screen.warn(
            &format!(
                "{} has structural corruption (canonical tables/indexes damaged, not the FTS index)",
                self.shown
            ),
            &format!("({reason})"),
        );
        let recover = format!(
            "'hermes {}sessions recover --source {}",
            self.admin.profile_option(),
            self.admin.path().display()
        );
        self.report.manual_issues.push(format!(
            "state.db structural corruption (canonical tables/indexes damaged, not the FTS index) — an FTS rebuild \
             cannot repair it. Stop the gateway, then run {recover} --inspect-only' and, if it reports recoverable, \
             {recover} --output recovered-state.db'. Do NOT restore a .malformed-backup copy beside state.db: it is \
             a snapshot of the same corrupt file."
        ));
        true
    }

    fn repair(&mut self, damage: &Damage) {
        if !self.must_fix {
            self.report.issues.push(damage.advice.to_owned());
            return;
        }
        let repair = self.admin.repair(true);
        let backup = repair.backup.as_deref();
        match repair.outcome {
            Ok(strategy) => {
                let count = self.admin.session_count();
                let count = count.map_or_else(|_| "?".to_owned(), |count| count.to_string());
                let backup = backup.and_then(Path::file_name).map_or_else(
                    || "n/a".to_owned(),
                    |name| name.to_string_lossy().into_owned(),
                );
                self.screen.good(
                    &damage.repaired.replace("{count}", &count),
                    &format!("(strategy: {strategy}; backup: {backup})"),
                );
                self.report.fixed += 1;
            }
            Err(error) => {
                let backup =
                    backup.map_or_else(|| "None".to_owned(), |path| path.display().to_string());
                let detail = format!("({error}; backup: {backup})");
                self.screen.warn(damage.not_repaired, &detail);
                self.report.issues.push(damage.failed.to_owned());
            }
        }
    }

    fn show_statistics(&mut self) {
        let statistics = self.admin.statistics();
        let holders = self
            .admin
            .holder_count()
            .map(|count| (count, self.gateway_note()));
        for row in facts(&statistics, holders.as_ref()) {
            self.screen.tell(&row);
        }
        if let Some((text, detail)) = waiting_rebuild(&statistics) {
            self.screen.warn(&text, detail);
        }
        if let Some(size) = statistics.logical_size.filter(|size| *size > LARGE) {
            let mut detail =
                "(consider enabling sessions.auto_prune in config.yaml to bound growth".to_owned();
            let mut issue =
                "state.db is large — enable sessions.auto_prune in config.yaml".to_owned();
            if statistics.can_renew_index {
                detail += "; run 'hermes sessions optimize-storage' offline (with the host gateway stopped) to \
                           compact FTS storage";
                issue += " and run 'hermes sessions optimize-storage' offline (gateway stopped)";
            }
            detail.push(')');
            let size = readable_size(size.unsigned_abs());
            self.screen
                .warn(&format!("state.db is large ({size})"), &detail);
            self.report.issues.push(issue);
        }
    }

    fn log_size(&self) -> u64 {
        let mut name = self.admin.path().as_os_str().to_owned();
        name.push("-wal");
        Path::new(&name).metadata().map_or(0, |file| file.len())
    }

    /// A large log says that nobody copied it into the file for a long time.
    fn look_at_log(&mut self) {
        const NOT_QUIET: &str = "Large WAL file — cannot prove state.db is quiet (stop the profile's gateway first, \
                                 then run 'hermes doctor --fix' to checkpoint)";
        let size = self.log_size();
        if size <= 50 * MB {
            if size > 10 * MB {
                let size = size / MB;
                self.screen.tell(&format!(
                    "WAL file is {size} MB (normal for active sessions)"
                ));
            }
            return;
        }
        let title = format!("WAL file is large ({} MB)", size / MB);
        if self.admin.is_in_use() {
            self.screen.warn(
                &title,
                "(normal while Desktop or the gateway is running, or state.db cannot be inspected — checkpoint only \
                 with them stopped)",
            );
            self.report.issues.push(NOT_QUIET.to_owned());
            return;
        }
        self.screen
            .warn(&title, "(may indicate missed checkpoints)");
        if !self.must_fix {
            self.report.issues.push(
                "Large WAL file — stop the profile's gateway, then run 'hermes doctor --fix' to checkpoint"
                    .to_owned(),
            );
            return;
        }
        match self.admin.copy_log() {
            Ok(Ok(())) => {
                self.screen.good(
                    &format!(
                        "WAL checkpoint performed ({}K → {}K)",
                        size / 1024,
                        self.log_size() / 1024
                    ),
                    "",
                );
                self.report.fixed += 1;
            }
            // Hermes says nothing here, and its log neither.
            Ok(Err(_)) => {}
            Err(error) => {
                self.screen.warn(
                    "WAL checkpoint skipped: could not take exclusive ownership of state.db",
                    &format!(
                        "({error}; stop the profile's gateway and re-run 'hermes doctor --fix')"
                    ),
                );
                self.report.issues.push(NOT_QUIET.to_owned());
            }
        }
    }
}

/// The rows with numbers. A number that nobody could read is not there.
fn facts(statistics: &Statistics, holders: Option<&(usize, String)>) -> Vec<String> {
    let number = |number: i64| {
        let text = with_commas(number.unsigned_abs());
        if number < 0 { format!("-{text}") } else { text }
    };
    let size = |size: i64| readable_size(size.unsigned_abs());
    let mut rows = Vec::new();
    let sizes = [
        statistics
            .logical_size
            .map(|bytes| format!("logical size {}", size(bytes))),
        statistics
            .pages
            .map(|pages| format!("{} pages", number(pages))),
        statistics
            .free_pages
            .map(|pages| format!("{} free", number(pages))),
        statistics
            .log_size
            .map(|bytes| format!("WAL {}", readable_size(bytes))),
    ];
    let sizes: Vec<_> = sizes.into_iter().flatten().collect();
    if !sizes.is_empty() {
        rows.push(format!("state.db {}", sizes.join(", ")));
    }
    let journal = statistics.journal.as_ref().filter(|mode| !mode.is_empty());
    let counts = [
        statistics
            .messages
            .map(|count| format!("{} messages", number(count))),
        statistics
            .sessions
            .map(|count| format!("{} sessions", number(count))),
        journal.map(|mode| format!("journal_mode={mode}")),
        holders.map(|(count, note)| format!("{count} process(es) holding the DB open{note}")),
    ];
    let counts: Vec<_> = counts.into_iter().flatten().collect();
    if !counts.is_empty() {
        rows.push(counts.join(", "));
    }
    if let Some(indexes) = &statistics.indexes {
        let names = if indexes.is_empty() {
            "none".to_owned()
        } else {
            indexes.join(", ")
        };
        rows.push(format!("FTS tables: {names}"));
    }
    rows
}

fn waiting_rebuild(statistics: &Statistics) -> Option<(String, &'static str)> {
    let waiting = statistics.waiting_rebuild.as_ref()?;
    let text = |key, other: &str| waiting.text(key).unwrap_or_else(|| other.to_owned());
    let pids = text("holder_pids", "unknown");
    Some(if waiting.text("futile").is_some() {
        (
            format!(
                "state.db FTS repair is blocked by the same holder(s) PID(s) {pids} for {} consecutive deferral(s); \
                 waiting is futile",
                text("holders_attempts", "?")
            ),
            "(stop ONLY the listed process(es) — the host gateway keeps running and its own retry rebuilds within a \
             minute of the holder leaving)",
        )
    } else {
        (
            format!(
                "state.db FTS repair is blocked after {} deferral(s) by PID(s) {pids}",
                text("attempts", "?")
            ),
            "(stop the listed processes; the host gateway's own retry then rebuilds, or run 'hermes sessions \
             optimize-storage' with every holder stopped)",
        )
    })
}

/// `1234567` is `1.2 MB`.
#[expect(
    clippy::cast_precision_loss,
    reason = "the text shows one digit after the point"
)]
fn readable_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut size = bytes as f64 / 1024.0;
    for unit in ["KB", "MB", "GB"] {
        if size < 1024.0 {
            return format!("{size:.1} {unit}");
        }
        size /= 1024.0;
    }
    format!("{size:.1} TB")
}
