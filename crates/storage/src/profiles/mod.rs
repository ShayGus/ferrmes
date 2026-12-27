//! Finds what an older Hermes saved in the file of the wrong profile, and puts it in its place.
//!
//! Each profile has a `state.db`, and the key of each chat of a gateway names its profile. The rules and the texts are
//! those of `hermes_cli/sessions_repair_profiles.py` of Hermes (MIT, see `test-kit/HERMES-LICENSE`).

mod apply;
mod fixes;
mod json_files;
mod keys;
mod moves;
mod scan;
mod store;

use std::{
    io,
    path::{Path, PathBuf},
};

use crate::StoreOptions;

use moves::Batch;
use store::{ProfileStore, Route, Topic};

const LOG: &str = "hermes_cli.sessions_repair_profiles";
const DEFAULT: &str = "default";

/// The names of changes and how many there were.
type Counts = Vec<(&'static str, usize)>;

/// Replaces a file with this text in one step. If the last value is `true`, only the user can read the new file. Else it
/// has the rights of the old one.
pub type WriteFile<'a> = &'a dyn Fn(&Path, &str, bool) -> io::Result<()>;

/// One profile of the user.
#[derive(Clone, Debug)]
pub struct Profile {
    pub name: String,
    pub home: PathBuf,
    pub options: StoreOptions,
    /// The profile has a gateway of its own. Then the keys of the default profile in its file are its own ones.
    pub is_standalone: bool,
}

/// What to do with chats that have a key of the default profile in the file of another one. A gateway for only that
/// profile made such keys, but a chat of the default profile can also be in the wrong file. The chat does not say which.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyMain {
    Report,
    /// They belong to the profile of the file.
    Rekey,
    /// They belong to the default profile.
    Move,
}

/// Something in the wrong place.
#[derive(Debug)]
pub struct Finding {
    pub kind: &'static str,
    /// The profile whose file has it.
    pub profile: String,
    pub subject: String,
    pub detail: String,
    /// What the repair does, or why there is none.
    pub action: Result<String, String>,
    fix: Option<Fix>,
}

impl Finding {
    #[must_use]
    pub fn is_repairable(&self) -> bool {
        self.fix.is_some()
    }
}

/// The repair of a [`Finding`]. The numbers are places in the list of the profiles.
#[derive(Debug)]
enum Fix {
    Relabel(usize),
    SeverParent(usize),
    /// The number is a place in [`RepairPlan::batches`].
    Move(usize),
    RekeyReceipt(usize),
    Rekey(usize),
    RelabelTopic(usize, Topic),
    DeleteRoute(usize, Route),
    MoveRoute(usize, Route),
    RekeyVoiceMode {
        owner: String,
    },
    DropFromMirror,
}

/// All findings, and the repairs that a user can start.
#[derive(Debug)]
pub struct RepairPlan {
    /// The first one is the default profile. Its gateway has the routes of all profiles.
    profiles: Vec<Profile>,
    stores: Vec<ProfileStore>,
    legacy_main: LegacyMain,
    /// The gateway of the default profile serves all profiles.
    is_shared: bool,
    findings: Vec<Finding>,
    batches: Vec<Batch>,
}

/// What a repair did.
#[derive(Debug, Default)]
pub struct Applied {
    /// The name of the snapshot of each profile, or `None` if there is none.
    pub snapshots: Vec<(String, Option<String>)>,
    /// What the person must know about the snapshots.
    pub warnings: Vec<String>,
    pub totals: Vec<(&'static str, usize)>,
    pub failures: Vec<Failure>,
}

/// A repair that did not work. The others go on.
#[derive(Debug)]
pub struct Failure {
    pub kind: &'static str,
    pub subject: String,
    pub error: String,
}
