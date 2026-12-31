//! Which paths a tool must not read or write (`agent/file_safety.py`, `agent/runtime_self_protection.py`).
//!
//! These rules are no wall: the terminal has the rights of the same user. They give a model a clear answer.

use std::borrow::Cow;

use unicase::UniCase;

use crate::{
    places::Places,
    posix::{is_absolute, is_inside, join, name, normal, real, split_entry},
    python::repr,
};

/// Secrets in the home of a person.
const HOME_FILES: &[&str] = &[
    ".ssh/authorized_keys",
    ".ssh/id_rsa",
    ".ssh/id_ed25519",
    ".netrc",
    "_netrc",
    ".pgpass",
    ".npmrc",
    ".pypirc",
    ".git-credentials",
];
pub(crate) const HOME_FOLDERS: &[&str] = &[
    ".ssh",
    ".aws",
    ".gnupg",
    ".kube",
    ".docker",
    ".azure",
    ".codex",
    ".config/gh",
    ".config/gcloud",
];
/// Secrets in a home of Hermes. No tool may read or write them.
const HERMES_SECRETS: &[&str] = &[
    ".env",
    ".op.env",
    ".anthropic_oauth.json",
    "auth/google_oauth.json",
    "google_token.json",
    "google_client_secret.json",
    "google_oauth_pending.json",
    "bws_cache.json",
    "bws_cache.enc.json",
    "op_cache.json",
    "photon-sidecar.json",
    "cache/bws_cache.json",
    "cache/bws_cache.enc.json",
    "cache/op_cache.json",
    "runtime/photon-sidecar.json",
    "proxy_token",
];
/// Hermes lets a person ask for a change of these, so only a read is denied.
const HERMES_CONTROL_FILES: &[&str] = &[
    "auth.json",
    "auth.json.corrupt",
    "auth.lock",
    "webhook_subscriptions.json",
];
/// The chats and the secrets of a home of Hermes.
const HERMES_STORES: &[&str] = &[
    "state.db",
    "sessions",
    "browser-profile",
    "webapp",
    "mcp-tokens",
    "vault",
    "pairing",
    "platforms/pairing",
    "whatsapp/session",
    "platforms/whatsapp/session",
    "matrix/store",
    "platforms/matrix/store",
    "backend_migration",
];
const BYPASS: &str =
    " (Defense-in-depth — not a security boundary; the terminal tool can still bypass.)";
const STORE: (&str, &str) = (
    "is a ferrmes credential store directory and cannot be read directly.",
    "is inside a ferrmes credential store and cannot be read directly.",
);
/// Folders that no tool may read, with the words for the folder and for a file in it.
const UNREADABLE: &[(&str, (&str, &str))] = &[
    (
        "mcp-tokens",
        (
            "is the ferrmes MCP token directory and cannot be read directly.",
            "is a ferrmes MCP token file and cannot be read directly.",
        ),
    ),
    (
        "browser-profile",
        (
            "is the ferrmes real-profile browser snapshot directory (copied cookies/logins) and cannot be read directly.",
            "is inside the ferrmes real-profile browser snapshot (copied cookies/logins) and cannot be read directly.",
        ),
    ),
    (
        "vault",
        (
            "is the ferrmes credential vault directory and cannot be read directly (secrets are filled server-side by \
         browser_vault).",
            "is inside the ferrmes credential vault (encrypted secrets + local key) and cannot be read directly \
         (browser_vault resolves them server-side).",
        ),
    ),
    (
        "webapp",
        (
            "is the ferrmes Webapp sign-in directory and cannot be read directly.",
            "is a ferrmes Webapp sign-in file (the browser credential or its sign-in records) and cannot be read directly.",
        ),
    ),
    ("pairing", STORE),
    ("platforms/pairing", STORE),
    ("whatsapp/session", STORE),
    ("platforms/whatsapp/session", STORE),
    ("matrix/store", STORE),
    ("platforms/matrix/store", STORE),
    ("backend_migration", STORE),
];
pub(crate) const PROJECT_SECRETS: &[&str] = &[
    ".env",
    ".env.local",
    ".env.development",
    ".env.production",
    ".env.test",
    ".env.staging",
    ".envrc",
];
/// A read of one of these never ends, waits for a person, or makes no sense.
const DEVICES: &[&str] = &[
    "/dev/zero",
    "/dev/random",
    "/dev/urandom",
    "/dev/full",
    "/dev/stdin",
    "/dev/tty",
    "/dev/console",
    "/dev/stdout",
    "/dev/stderr",
    "/dev/fd/0",
    "/dev/fd/1",
    "/dev/fd/2",
];
/// Files of a process that show its secrets or its memory.
const PROCESS_FILES: &[&str] = &[
    "/fd/0",
    "/fd/1",
    "/fd/2",
    "/environ",
    "/cmdline",
    "/maps",
    "/smaps",
    "/smaps_rollup",
    "/numa_maps",
    "/mem",
    "/auxv",
    "/pagemap",
];

/// `text.casefold()`
pub(crate) fn fold_case(text: &str) -> String {
    UniCase::new(text).to_folded_case()
}

/// `deny_key`: macOS opens `~/.ssh` for `~/.SSH`. Only a rule that forbids compares like this.
pub(crate) fn deny_key(path: &str) -> Cow<'_, str> {
    if cfg!(target_os = "macos") {
        Cow::Owned(fold_case(path))
    } else {
        Cow::Borrowed(path)
    }
}

pub(crate) fn is_denied_below(path: &str, base: &str) -> bool {
    is_inside(&deny_key(path), &deny_key(base))
}

fn is_denied_file(path: &str, file: &str) -> bool {
    deny_key(path) == deny_key(file)
}

/// `get_nt_namespace_error`: Windows sends the password of the user to another computer when it only looks for such a
/// path. The path can go to a Windows computer later, so each system refuses it, before it looks for it.
pub(crate) fn windows_namespace_error(path: &str, verb: &str) -> Option<String> {
    let text = path.replace('/', "\\");
    let is_remote = |rest: &str| {
        let rest = rest.to_uppercase();
        rest.starts_with("UNC\\") || rest.starts_with("GLOBALROOT\\")
    };
    (text.starts_with("\\??\\")
        || text.starts_with("\\\\.\\")
        || text.strip_prefix("\\\\?\\").is_some_and(is_remote))
    .then(|| {
        format!(
            "{verb} denied: '{path}' uses a Windows NT/device namespace prefix (\\??\\, \\\\.\\, \\\\?\\UNC\\, or \
             GLOBALROOT). These paths bypass normal path normalization and can trigger outbound SMB authentication \
             (NTLM credential leak) merely by being resolved. Use a normal absolute path instead."
        )
    })
}

/// `is_pseudo_filesystem_write_path`: `/dev`, `/proc` and `/sys`, but not the memory for files in `/dev/shm`.
pub(crate) fn is_device_place(path: &str) -> bool {
    if !is_absolute(path) {
        return false;
    }
    let path = format!("/{}", normal(path).trim_start_matches('/'));
    !is_inside(&path, "/dev/shm")
        && ["/dev", "/proc", "/sys"]
            .iter()
            .any(|root| is_denied_below(&path, root))
}

/// `is_blocked_device_path`
pub(crate) fn is_blocked_device(path: &str) -> bool {
    let path = normal(path);
    DEVICES.contains(&path.as_str())
        || path.starts_with("/proc/") && PROCESS_FILES.iter().any(|end| path.ends_with(end))
}

/// The key of the approval that a write needs. An answer for one of them never counts for the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ApprovalKey {
    SshConfig,
    ShellStart,
}

enum WriteDenial {
    WindowsNamespace,
    Device,
    Secret,
    OutsideSafeRoots,
}

impl Places {
    /// `write_approval_key`: a file that holds no secret, but whose lines run commands.
    pub(crate) fn approval_key(&self, path: &str) -> Option<ApprovalKey> {
        let resolved = real(&self.expand_user(path));
        self.guarded_homes_for(path).iter().find_map(|home| {
            let is = |name: &str| is_denied_file(&real(&join(home, name)), &resolved);
            if is(".ssh/config") {
                Some(ApprovalKey::SshConfig)
            } else {
                [
                    ".bashrc",
                    ".zshrc",
                    ".profile",
                    ".bash_profile",
                    ".zprofile",
                ]
                .iter()
                .any(|name| is(name))
                .then_some(ApprovalKey::ShellStart)
            }
        })
    }

    /// `get_write_denied_error`. `entry` is for a change of the folder entry itself, such as a delete: the link counts
    /// then, and its target too.
    pub(crate) fn write_denied(&self, path: &str, verb: &str, entry: bool) -> Option<String> {
        Some(match self.write_denial(path, entry)? {
            WriteDenial::OutsideSafeRoots => format!(
                "{verb} denied: '{path}' is outside HERMES_WRITE_SAFE_ROOT ({}). Unset the variable or add this path's \
                 directory prefix.",
                self.safe_roots.join(":")
            ),
            WriteDenial::WindowsNamespace => return windows_namespace_error(path, verb),
            WriteDenial::Device => {
                format!("{verb} denied: '{path}' is a device or kernel pseudo-filesystem path.")
            }
            WriteDenial::Secret => {
                format!("{verb} denied: '{path}' is a protected system/credential file.")
            }
        })
    }

    fn write_denial(&self, path: &str, entry: bool) -> Option<WriteDenial> {
        // Before anything looks for the path, see `windows_namespace_error`.
        if windows_namespace_error(path, "Write").is_some() {
            return Some(WriteDenial::WindowsNamespace);
        }
        let expanded = self.expand_user(path);
        if is_device_place(&expanded) {
            return Some(WriteDenial::Device);
        }
        let resolved = real(&expanded);
        let of_entry = entry.then(|| {
            let (parent, name) = split_entry(&expanded);
            join(&real(parent), name)
        });
        let is_runtime = |path: &String| {
            self.runtime
                .iter()
                .any(|own| is_inside(path, own) || is_inside(own, path))
        };
        // An approval must not open the runtime, so it comes first.
        if [Some(&resolved), of_entry.as_ref()]
            .into_iter()
            .flatten()
            .any(is_runtime)
        {
            return Some(WriteDenial::Secret);
        }
        let guarded_homes = self.guarded_homes_for(path);
        self.denial_of_resolved(&resolved, &guarded_homes)
            .or_else(|| self.denial_of_resolved(&of_entry?, &guarded_homes))
    }

    fn denial_of_resolved(&self, resolved: &str, guarded_homes: &[String]) -> Option<WriteDenial> {
        if is_device_place(resolved) {
            return Some(WriteDenial::Device);
        }
        let is_file = |file: &str| is_denied_file(resolved, &real(file));
        // The write of an entry in the folder is denied, and not of the folder itself.
        let is_in_folder = |folder: &str| {
            let folder = real(folder);
            is_denied_below(resolved, &folder) && !is_denied_file(resolved, &folder)
        };
        let is_ssh_config = guarded_homes
            .iter()
            .any(|home| is_file(&join(home, ".ssh/config")));
        let is_secret_of_home = || {
            guarded_homes.iter().any(|home| {
                HOME_FILES.iter().any(|file| is_file(&join(home, file)))
                    || HOME_FOLDERS
                        .iter()
                        .any(|folder| is_in_folder(&join(home, folder)))
            }) || self
                .hermes_homes
                .iter()
                .any(|home| HERMES_SECRETS.iter().any(|file| is_file(&join(home, file))))
                || ["/etc/sudoers", "/etc/passwd", "/etc/shadow"]
                    .iter()
                    .any(|file| is_file(file))
                || ["/etc/sudoers.d", "/etc/systemd"]
                    .iter()
                    .any(|folder| is_in_folder(folder))
        };
        let is_in_store = || {
            self.hermes_homes.iter().any(|home| {
                HERMES_STORES
                    .iter()
                    .any(|store| is_denied_below(resolved, &real(&join(home, store))))
            })
        };
        if !is_ssh_config && is_secret_of_home() || is_in_store() {
            return Some(WriteDenial::Secret);
        }
        let is_safe = self.safe_roots.is_empty()
            || self.safe_roots.iter().any(|root| is_inside(resolved, root));
        (!is_safe).then_some(WriteDenial::OutsideSafeRoots)
    }

    /// `get_read_block_error`. The path is absolute.
    pub(crate) fn read_denied(&self, path: &str) -> Option<String> {
        if let Some(error) = windows_namespace_error(path, "Read") {
            return Some(error);
        }
        let expanded = self.expand_user(path);
        let resolved = real(&expanded);
        let in_homes = |name: &'static str| {
            self.hermes_homes
                .iter()
                .map(move |home| real(&join(home, name)))
        };
        let reason = if is_blocked_device(&expanded) || is_blocked_device(&resolved) {
            format!(
                "is a device or process file: reading it can hang or leak process state (environment, command line, \
                 memory layout).{BYPASS}"
            )
        } else if self
            .hermes_homes
            .iter()
            .any(|home| is_denied_below(&resolved, &join(home, "skills/.hub")))
        {
            "is an internal ferrmes cache file and cannot be read directly to prevent prompt injection. Use the \
             skills_list or skill_view tools instead."
                .to_owned()
        } else if HERMES_SECRETS
            .iter()
            .chain(HERMES_CONTROL_FILES)
            .any(|name| in_homes(name).any(|file| is_denied_file(&resolved, &file)))
        {
            format!(
                "is a ferrmes credential store and cannot be read directly. Provider tools consume these credentials \
                 through internal channels.{BYPASS}"
            )
        } else if let Some(words) = UNREADABLE.iter().find_map(|(folder, (itself, inside))| {
            in_homes(folder)
                .find(|folder| is_denied_below(&resolved, folder))
                .map(|folder| {
                    if is_denied_file(&resolved, &folder) {
                        itself
                    } else {
                        inside
                    }
                })
        }) {
            format!("{words}{BYPASS}")
        } else if PROJECT_SECRETS.contains(&fold_case(name(&resolved)).as_str()) {
            format!(
                "is a secret-bearing environment file and cannot be read to prevent credential leakage. If you need \
                 to check the file structure, read .env.example instead.{BYPASS}"
            )
        } else {
            return None;
        };
        Some(format!("Access denied: {path} {reason}"))
    }
}

/// `get_sandbox_mirror_warning`: `…/sandboxes/<backend>/<task>/home/.hermes/…` is the copy of a container. Hermes never
/// reads it, so a write there is lost.
pub(crate) fn mirror_warning(resolved: &str) -> Option<String> {
    let parts: Vec<&str> = resolved
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let inner = parts.iter().enumerate().find_map(|(at, part)| {
        (*part == "sandboxes"
            && at + 5 < parts.len()
            && parts[at + 3] == "home"
            && parts[at + 4] == ".hermes")
            .then_some(at + 5)
    })?;
    let root = format!("/{}", parts[..inner].join("/"));
    let meant = parts[inner..].join("/");
    Some(format!(
        "Sandbox-mirror write blocked by soft guard: {resolved} sits under {}, which is a per-task mirror created by a \
         non-local terminal backend (docker/daytona/etc.). Writes here land on a copy that the host ferrmes process \
         never reads — the authoritative file is likely {} under the real HERMES_HOME. Use the host-side tool for \
         authoritative state (e.g. ``memory`` for memories), or address the host path directly. To bypass this guard \
         after explicit user direction, retry the call with ``cross_profile=True``. (Defense-in-depth — not a security \
         boundary; the terminal tool can still bypass.)",
        repr(&root),
        repr(&meant)
    ))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::Value;

    use super::*;

    mod brand_oracle {
        include!("../../../tests/common/mod.rs");
    }

    #[test]
    fn hermes_v1_0_8_file_safety_oracle_parity() {
        let raw = include_str!("../tests/hermes/file_safety.json");
        let fixture: Value = serde_json::from_str(raw).expect("valid file_safety oracle JSON");
        let cases = fixture["file_safety"]
            .as_array()
            .expect("file_safety array");
        assert_eq!(cases.len(), 41);

        let home = fixture["meta"]["home"]
            .as_str()
            .expect("meta.home")
            .to_owned();
        let hermes_home = fixture["meta"]["hermes_home"]
            .as_str()
            .expect("meta.hermes_home");
        let places = Places::new(Path::new(hermes_home), &|var| match var {
            "HOME" => Some(home.clone()),
            _ => None,
        });

        let mut diffs = Vec::new();
        for case in cases {
            let path = case["path"].as_str().expect("path");
            let expected_write_denied = case["write_denied"].as_bool().expect("write_denied");
            let expected_write_err = case["write_denied_error"]
                .as_str()
                .map(brand_oracle::apply_str);
            let write_err = places.write_denied(path, "Write", false);
            let write_denied = write_err.is_some();
            if write_denied != expected_write_denied || write_err != expected_write_err {
                diffs.push(format!(
                    "write_denied path={path:?}: rust=({write_denied}, {write_err:?}) vs hermes=({expected_write_denied}, {expected_write_err:?})"
                ));
            }

            let expected_approval_required = case["write_approval_required"]
                .as_bool()
                .expect("write_approval_required");
            let expected_approval_key = case["write_approval_key"].as_str().map(str::to_owned);
            let approval_key = places.approval_key(path).map(|key| match key {
                ApprovalKey::SshConfig => "ssh_config_write".to_owned(),
                ApprovalKey::ShellStart => "shell_rc_write".to_owned(),
            });
            let approval_required = approval_key.is_some();
            if approval_required != expected_approval_required
                || approval_key != expected_approval_key
            {
                diffs.push(format!(
                    "approval path={path:?}: rust=({approval_required}, {approval_key:?}) vs hermes=({expected_approval_required}, {expected_approval_key:?})"
                ));
            }

            let expected_read_err = case["read_block_error"]
                .as_str()
                .map(brand_oracle::apply_str);
            let read_err = places.read_denied(path);
            if read_err != expected_read_err {
                diffs.push(format!(
                    "read_denied path={path:?}: rust={read_err:?} vs hermes={expected_read_err:?}"
                ));
            }

            let expected_env = case["is_project_env_basename"]
                .as_bool()
                .expect("is_project_env_basename");
            let is_env = PROJECT_SECRETS.contains(&fold_case(name(path)).as_str());
            if is_env != expected_env {
                diffs.push(format!(
                    "is_project_env_basename path={path:?}: rust={is_env} vs hermes={expected_env}"
                ));
            }

            let expected_dev = case["is_blocked_device"]
                .as_bool()
                .expect("is_blocked_device");
            let is_dev = is_blocked_device(path);
            if is_dev != expected_dev {
                diffs.push(format!(
                    "is_blocked_device path={path:?}: rust={is_dev} vs hermes={expected_dev}"
                ));
            }

            let expected_pseudo = case["is_pseudo_fs"].as_bool().expect("is_pseudo_fs");
            let is_pseudo = is_device_place(path);
            if is_pseudo != expected_pseudo {
                diffs.push(format!(
                    "is_pseudo_fs path={path:?}: rust={is_pseudo} vs hermes={expected_pseudo}"
                ));
            }
        }
        assert!(
            diffs.is_empty(),
            "file_safety oracle parity mismatches ({}):\n{}",
            diffs.len(),
            diffs.join("\n")
        );
    }

    #[test]
    fn all_unreadable_refusals_have_zero_brand_leaks() {
        let places = Places::new(Path::new("/home/testuser/.hermes"), &|var| match var {
            "HOME" => Some("/home/testuser".to_owned()),
            _ => None,
        });
        for rel in [
            "mcp-tokens",
            "mcp-tokens/tok.json",
            "browser-profile",
            "browser-profile/Cookies",
            "vault",
            "vault/key",
            "webapp",
            "webapp/auth.json",
            "pairing",
            "pairing/state.json",
        ] {
            let path = format!("/home/testuser/.hermes/{rel}");
            let err = places.read_denied(&path).expect("expected read refusal");
            assert!(
                !err.contains("Hermes") && !err.to_ascii_lowercase().contains("nous"),
                "file refusal for {rel} leaked brand: {err}"
            );
        }
    }
}
