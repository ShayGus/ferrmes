//! Looks into the files of all profiles.

use std::collections::{BTreeSet, HashMap, HashSet};

use ferrmes_types::str_repr;

use super::{
    Batch, DEFAULT, Finding, Fix, LegacyMain, Profile, RepairPlan, json_files,
    keys::{LEGACY, key_profile},
    store::{Crossed, Foreign, ProfileStore},
};
use crate::{StoreError, hermes_format::repr::json_repr};

/// What a finding is about, and what to do.
struct Found {
    kind: &'static str,
    subject: String,
    detail: String,
    action: Result<(String, Fix), String>,
}

impl RepairPlan {
    /// The first profile is the default one. `is_shared` says that its gateway serves all profiles. If `only_looks`, this
    /// makes and changes no file. Else it brings each file up to date first.
    ///
    /// # Errors
    ///
    /// If nobody can read one of the files.
    pub fn scan(
        profiles: Vec<Profile>,
        legacy_main: LegacyMain,
        is_shared: bool,
        only_looks: bool,
    ) -> Result<Self, StoreError> {
        let store = |profile: &Profile| {
            ProfileStore::new(&profile.home, profile.options.clone(), only_looks)
        };
        let mut plan = Self {
            stores: profiles.iter().map(store).collect(),
            profiles,
            legacy_main,
            is_shared,
            findings: Vec::new(),
            batches: Vec::new(),
        };
        for place in 0..plan.stores.len() {
            plan.scan_chats(place)?;
            plan.scan_topics(place)?;
        }
        for place in 0..plan.stores.len() {
            plan.scan_routes(place)?;
        }
        if !plan.stores.is_empty() {
            plan.scan_voice_modes()?;
            plan.scan_mirror()?;
        }
        Ok(plan)
    }

    #[must_use]
    pub fn findings(&self) -> &[Finding] {
        &self.findings
    }

    #[must_use]
    pub fn repairable(&self) -> usize {
        let repairable = self.findings.iter().filter(|found| found.is_repairable());
        repairable.count()
    }

    fn add(&mut self, place: usize, found: Found) {
        let (action, fix) = match found.action {
            Ok((action, fix)) => (Ok(action), Some(fix)),
            Err(reason) => (Err(reason), None),
        };
        self.findings.push(Finding {
            kind: found.kind,
            profile: self.profiles[place].name.clone(),
            subject: found.subject,
            detail: found.detail,
            action,
            fix,
        });
    }

    fn place_of(&self, name: &str) -> Option<usize> {
        self.profiles
            .iter()
            .position(|profile| profile.name == name)
    }

    fn scan_chats(&mut self, place: usize) -> Result<(), StoreError> {
        let name = self.profiles[place].name.clone();
        let Crossed {
            mislabelled,
            foreign,
            children,
        } = self.stores[place].crossed_chats(&name)?;
        let leaving = foreign
            .iter()
            .filter(|chat| self.target(place, chat).is_some());
        let held = held_chats(&leaving.collect::<Vec<_>>());
        // These are in the wrong file, so nothing else about them changes here.
        let mut moving = HashSet::new();
        for chat in foreign {
            let is_moving = if let Some(reason) = held.get(&chat.id) {
                let detail = detail_of(&chat, &name);
                self.add(
                    place,
                    Found {
                        kind: "wrong_store",
                        subject: chat.id.clone(),
                        detail,
                        action: Err(reason.clone()),
                    },
                );
                true
            } else {
                self.plan_foreign(place, &chat)
            };
            if is_moving {
                moving.insert(chat.id);
            }
        }
        self.scan_receipts(place)?;
        for chat in mislabelled {
            // Only the person knows who owns a chat with a key of the default profile in the file of another one.
            let is_unclear = name != DEFAULT && chat.session_key.starts_with(LEGACY);
            if moving.contains(&chat.id) || is_unclear {
                continue;
            }
            let owner = quoted(&chat.key_profile);
            self.add(
                place,
                Found {
                    kind: "mislabelled",
                    subject: chat.id,
                    detail: format!(
                        "profile_name={} but key {} belongs to {owner}",
                        quoted(&chat.label),
                        quoted(&chat.session_key),
                    ),
                    action: Ok((format!("relabel to {owner}"), Fix::Relabel(place))),
                },
            );
        }
        for chat in children {
            if moving.contains(&chat.id) {
                continue;
            }
            self.add(
                place,
                Found {
                    kind: "crossed_parent",
                    subject: chat.id,
                    detail: format!(
                        "{} row inherits from parent {} keyed under {}",
                        quoted(&chat.key_profile),
                        chat.parent,
                        quoted(&chat.parent_profile),
                    ),
                    action: Ok((
                        "sever parent_session_id".to_owned(),
                        Fix::SeverParent(place),
                    )),
                },
            );
        }
        Ok(())
    }

    /// The profile whose file gets the chat, if it moves.
    fn target(&self, place: usize, chat: &Foreign) -> Option<usize> {
        let profile = &self.profiles[place];
        if chat.key_profile == DEFAULT && profile.name != DEFAULT {
            let moves = !profile.is_standalone && self.legacy_main == LegacyMain::Move;
            return moves.then_some(0);
        }
        self.place_of(&chat.key_profile)
    }

    /// Returns whether the chat goes to another file.
    fn plan_foreign(&mut self, place: usize, chat: &Foreign) -> bool {
        let profile = &self.profiles[place];
        let name = &profile.name;
        let is_legacy = chat.key_profile == DEFAULT && name != DEFAULT;
        if is_legacy && profile.is_standalone {
            return false;
        }
        let (kind, detail) = if is_legacy {
            let detail = format!(
                "legacy default-namespace key {} ({} messages) in the {name} store",
                quoted(&chat.session_key),
                chat.messages,
            );
            ("legacy_main", detail)
        } else {
            ("wrong_store", detail_of(chat, name))
        };
        let target = self.target(place, chat);
        let (kind, action) = if let Some(target) = target {
            let action = format!("move to the {} store", self.profiles[target].name);
            (
                kind,
                Ok((action, Fix::Move(self.batch(place, target, &chat.id)))),
            )
        } else if !is_legacy {
            let owner = &chat.key_profile;
            let reason = format!(
                "no live profile named {}; create it, then rerun, or `hermes profile migrate-identity {owner} <target>`",
                quoted(owner),
            );
            ("unclaimed_namespace", Err(reason))
        } else if self.legacy_main == LegacyMain::Rekey {
            let action = format!("rekey to agent:{name}:");
            (kind, Ok((action, Fix::Rekey(place))))
        } else {
            let reason = "either a standalone gateway's own history (--legacy-main rekey) or a default chat that leaked \
                in (--legacy-main move); the row cannot say which";
            (kind, Err(reason.to_owned()))
        };
        self.add(
            place,
            Found {
                kind,
                subject: chat.id.clone(),
                detail,
                action,
            },
        );
        target.is_some()
    }

    fn batch(&mut self, from: usize, to: usize, chat: &str) -> usize {
        let known = self
            .batches
            .iter()
            .position(|batch| (batch.from, batch.to) == (from, to));
        let number = known.unwrap_or_else(|| {
            self.batches.push(Batch::new(from, to));
            self.batches.len() - 1
        });
        self.batches[number].chats.push(chat.to_owned());
        number
    }

    /// An older repair changed the key of a chat, but not the one in its receipt.
    fn scan_receipts(&mut self, place: usize) -> Result<(), StoreError> {
        let Profile {
            name,
            is_standalone,
            ..
        } = &self.profiles[place];
        if name == DEFAULT || *is_standalone {
            return Ok(());
        }
        let name = name.clone();
        for chat in self.stores[place].stale_receipts(&name)? {
            self.add(
                place,
                Found {
                    kind: "stale_receipt",
                    subject: chat,
                    detail: format!(
                        "session row is on agent:{name}: but its receipt still routes agent:main:"
                    ),
                    action: Ok((
                        format!("rekey the receipt to agent:{name}:"),
                        Fix::RekeyReceipt(place),
                    )),
                },
            );
        }
        Ok(())
    }

    fn scan_topics(&mut self, place: usize) -> Result<(), StoreError> {
        for topic in self.stores[place].topics()? {
            self.add(
                place,
                Found {
                    kind: "topic_profile_less",
                    subject: format!("chat {} thread {}", topic.chat, topic.thread),
                    detail: format!(
                        "telegram topic binding labelled 'default' but keyed {}",
                        quoted(&topic.session_key)
                    ),
                    action: Ok((
                        format!("relabel to {}", quoted(&topic.key_profile)),
                        Fix::RelabelTopic(place, topic),
                    )),
                },
            );
        }
        Ok(())
    }

    fn scan_routes(&mut self, place: usize) -> Result<(), StoreError> {
        let profile = &self.profiles[place];
        if profile.is_standalone {
            return Ok(());
        }
        let name = profile.name.clone();
        for route in self.stores[place].routes()? {
            let Some(owner) = key_profile(&route.session_key) else {
                continue;
            };
            let subject = format!("{} (scope {})", route.session_key, quoted(&route.scope));
            let is_default = owner == DEFAULT;
            let found = if place == 0 {
                if self.place_of(owner).is_some() {
                    continue;
                }
                Found {
                    kind: "routing_unclaimed",
                    subject,
                    detail: format!(
                        "routing row for a namespace no live profile claims ({}); every inbound event on it logs a \
                         missing-profile error",
                        quoted(owner)
                    ),
                    action: Ok(("delete".to_owned(), Fix::DeleteRoute(place, route))),
                }
            } else {
                // A route without a scope is of a local chat, and such a route stays beside its chat.
                let stays =
                    route.scope.is_empty() && !(is_default && self.legacy_main == LegacyMain::Move);
                if stays || (owner == name && !self.is_shared) {
                    continue;
                }
                Found {
                    kind: "routing_stray",
                    subject,
                    detail: format!(
                        "routing row in the {name} store; the index lives in the default store"
                    ),
                    action: Ok((
                        "move to the default store (existing row there wins)".to_owned(),
                        Fix::MoveRoute(place, route),
                    )),
                }
            };
            self.add(place, found);
        }
        Ok(())
    }

    fn scan_voice_modes(&mut self) -> Result<(), StoreError> {
        let modes = json_files::members(&json_files::voice_modes(&self.profiles[0].home))?;
        for name in json_files::sorted_names(&modes)? {
            let Some((platform, chat)) =
                name.split_once(':').filter(|(_, chat)| !chat.contains(':'))
            else {
                continue;
            };
            let mut owners = BTreeSet::new();
            for store in &self.stores {
                owners.extend(store.profiles_of_place(platform, chat)?);
            }
            // The bot of the default profile uses the name without a profile.
            if owners.contains(DEFAULT) {
                continue;
            }
            let shown: Vec<_> = owners.iter().map(|owner| quoted(owner)).collect();
            let (detail, action) = match (owners.pop_first(), shown.as_slice()) {
                (Some(owner), [shown]) => {
                    let mode = modes.get(&name).map_or_default(json_repr);
                    let detail = format!(
                        "voice mode {mode} without a profile; chat is held only by {shown}"
                    );
                    let action = format!("rekey to {owner}:{name}");
                    (detail, Ok((action, Fix::RekeyVoiceMode { owner })))
                }
                (Some(_), shown) => (
                    format!(
                        "voice mode entry without a profile; chat is held by [{}]",
                        shown.join(", ")
                    ),
                    Err("more than one non-default bot speaks in this chat".to_owned()),
                ),
                (None, _) => continue,
            };
            self.add(
                0,
                Found {
                    kind: "voice_profile_less",
                    subject: name,
                    detail,
                    action,
                },
            );
        }
        Ok(())
    }

    fn scan_mirror(&mut self) -> Result<(), StoreError> {
        let members = json_files::members(&json_files::mirror(&self.profiles[0].home))?;
        for name in json_files::sorted_names(&members)? {
            let Some(owner) = key_profile(&name).filter(|owner| self.place_of(owner).is_none())
            else {
                continue;
            };
            let detail = format!(
                "sessions.json mirror entry for a namespace no live profile claims ({}); the legacy import re-injects it \
                 into routing on every boot",
                quoted(owner)
            );
            self.add(
                0,
                Found {
                    kind: "sessions_json_unclaimed",
                    subject: name,
                    detail,
                    action: Ok(("delete entry".to_owned(), Fix::DropFromMirror)),
                },
            );
        }
        Ok(())
    }
}

/// `repr` of Python.
fn quoted(text: &str) -> String {
    str_repr(text)
}

fn detail_of(chat: &Foreign, profile: &str) -> String {
    format!(
        "key {} ({} messages) sits in the {profile} store",
        quoted(&chat.session_key),
        chat.messages,
    )
}

/// The chats that must stay, each with the reason. A chat with a record of work cannot leave its file, and its relatives
/// stay with it, because a move of only one of them would cut the link.
fn held_chats(chats: &[&Foreign]) -> HashMap<String, String> {
    let places: HashMap<&str, usize> = (0..).zip(chats).map(|(at, chat)| (&*chat.id, at)).collect();
    // Each family has the number of one of its chats.
    let mut families: Vec<usize> = (0..chats.len()).collect();
    for (at, chat) in chats.iter().enumerate() {
        if let Some(parent) = chat.parent.as_deref().and_then(|id| places.get(id)) {
            let (old, new) = (families[at], families[*parent]);
            for family in &mut families {
                if *family == old {
                    *family = new;
                }
            }
        }
    }
    let mut anchors = HashMap::<usize, &str>::new();
    for (chat, family) in chats.iter().zip(&families) {
        if chat.is_ledgered {
            let anchor = anchors.entry(*family).or_insert(&chat.id);
            *anchor = (*anchor).min(&chat.id);
        }
    }
    let reason = |(chat, family): (&&Foreign, &usize)| {
        let anchor = anchors.get(family)?;
        let reason = if chat.is_ledgered {
            "has gateway admission/worker history, which a move cannot carry".to_owned()
        } else {
            format!("its lineage holds {anchor}, which has gateway admission/worker history")
        };
        Some((chat.id.clone(), reason))
    };
    chats.iter().zip(&families).filter_map(reason).collect()
}
