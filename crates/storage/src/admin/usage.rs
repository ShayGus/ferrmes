//! Who uses the file, and what to say when the work must wait for them.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use crate::{
    RECOVERY_GUIDE,
    hermes_format::{path_text, show_path},
    holders::{self, deleted_path, describe, foreign_holders},
    options::profile_option,
    repair,
};

use super::StoreAdmin;

impl StoreAdmin {
    /// Whether another program has the file open, or whether nobody can say it.
    #[must_use]
    pub fn is_in_use(&self) -> bool {
        repair::is_in_use(&self.path, &self.options)
    }

    /// The number of programs that have the file open, with this one.
    #[must_use]
    pub fn holder_count(&self) -> Option<usize> {
        holders::count(&self.path)
    }

    /// The programs that have a deleted write-ahead log of the file open. While they run, no store opens.
    #[must_use]
    pub fn deleted_log_holders(&self) -> Vec<String> {
        let pids = holders::deleted_log_holders(&self.path);
        pids.into_iter().map(describe).collect()
    }

    /// The option that selects the profile of this file in a command, with a space after it.
    #[must_use]
    pub fn profile_option(&self) -> String {
        let profile = self.options.profile.as_deref().unwrap_or("default");
        profile_option(profile, self.options.home.as_deref())
    }

    /// Why `hermes sessions COMMAND` must not write the file again now. `None` if no other program uses it. `shown` is the
    /// path in the text.
    #[must_use]
    pub fn refusal(&self, command: &str, shown: &Path) -> Option<String> {
        let holders = foreign_holders(&self.path, self.options.home.as_deref());
        if holders.is_empty() {
            return None;
        }
        let mut files: BTreeMap<u32, BTreeSet<String>> = BTreeMap::new();
        let mut unknown = None;
        for holder in holders {
            let text = path_text(&holder.file).to_string_lossy().into_owned();
            match holder.pid {
                Some(pid) if !text.starts_with("uninspectable") => {
                    let path = Path::new(&holder.file);
                    let path = deleted_path(path).unwrap_or(path);
                    let name = path_text(path.file_name().unwrap_or_default());
                    let name = name.to_string_lossy().into_owned();
                    files.entry(pid).or_default().insert(name);
                }
                _ => {
                    unknown.get_or_insert(text);
                }
            }
        }
        let mut lines = vec![format!(
            "Refusing `hermes sessions {command}`: another process is using {}.",
            show_path(shown)
        )];
        lines.extend(files.into_iter().map(|(pid, files)| {
            let files = files.into_iter().collect::<Vec<_>>().join(", ");
            format!("  {}: {files}", describe(pid))
        }));
        if let Some(unknown) = unknown {
            let start: String = unknown.chars().take(120).collect();
            lines.push(format!(
                "  cannot prove the database is quiet (holder scan incomplete: {start})"
            ));
        }
        lines.push(
            "Rewriting the database under a live writer is how every agent ends up refusing turns with the retired \
             state.db-wal error. Nothing is lost."
                .to_owned(),
        );
        lines.push(format!(
            "Stop them first (`hermes {}gateway stop`, quit the Desktop app, pause cron), then re-run.",
            self.profile_option()
        ));
        lines.push("Override with --force if you accept the risk.".to_owned());
        lines.push(format!("Recovery guide: {RECOVERY_GUIDE}"));
        Some(lines.join("\n"))
    }
}
