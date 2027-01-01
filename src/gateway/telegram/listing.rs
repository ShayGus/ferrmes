//! `/model` without a name: the servers of the settings with their models, as a card or as a text.
//!
//! The rules and the texts are from `hermes_cli/model_switch_providers.py` and `gateway/slash_commands_model.py` of
//! Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::cmp::Reverse;

use serde_json::{Value, json};
use tokio::task::spawn_blocking;

use super::{
    cards::{Does, Shows},
    commands::{Order, Reply},
    model::{Pick, USAGE, label, or_custom, or_unknown},
    saving::save_models,
};
use crate::gateway::{
    catalog::Source,
    config::{Config, Current, Offer},
};

/// A server with the models that the person can take.
struct Row {
    offer: Offer,
    /// An Ollama without a model says so, and the chosen one is not there either.
    is_empty_ollama: bool,
}

impl Row {
    fn json(&self) -> Value {
        let Offer {
            slug,
            name,
            is_current,
            models,
            ..
        } = &self.offer;
        json!({
            "slug": slug, "name": name, "is_current": is_current, "total_models": models.len(), "models": models,
        })
    }

    /// The first models, for a chat without the card (`_model_provider_listing_lines`).
    fn text(&self) -> String {
        const MOST: usize = 5;
        let Offer {
            slug,
            name,
            base_url,
            is_current,
            models,
            ..
        } = &self.offer;
        let mark = if *is_current { " (current)" } else { "" };
        let head = format!("**{name}** `--provider {slug}`{mark}:\n");
        let shown = models.iter().take(MOST);
        let shown: Vec<_> = shown.map(|model| format!("`{model}`")).collect();
        let hidden = match models.len() - shown.len() {
            0 => String::new(),
            hidden => format!(" (+{hidden} more)"),
        };
        if !shown.is_empty() {
            format!("{head}  {}{hidden}\n\n", shown.join(", "))
        } else if !base_url.is_empty() {
            format!("{head}  `{base_url}`\n\n")
        } else {
            format!("{head}\n")
        }
    }
}

impl Order<'_> {
    /// The card with the servers and their models. The text is for a chat that does not get it.
    pub(super) async fn models(&self, pick: Pick, config: Option<&Config>) -> Reply {
        let model = pick.current.model.clone();
        let provider = or_custom(&pick.current.provider).to_owned();
        let rows = match config {
            Some(config) => {
                let current = Current {
                    provider: &provider,
                    base_url: pick.current.base_url.as_deref().unwrap_or_default(),
                    model: &model,
                };
                self.rows(config, &current).await
            }
            None => Vec::new(),
        };
        let list: String = rows.iter().map(Row::text).collect();
        let text = format!(
            "Current: `{}` on {}\n\n{list}{USAGE}",
            or_unknown(&model),
            label(&provider)
        );
        let has_something =
            |row: &Row| !row.offer.models.is_empty() || !row.offer.base_url.is_empty();
        let rows = rows.into_iter().filter(has_something).map(|mut row| {
            row.offer.drop_refused_names();
            row
        });
        let providers: Vec<_> = rows.map(|row| row.json()).collect();
        if providers.is_empty() {
            return text.into();
        }
        let shows = Shows::Models {
            providers,
            model,
            provider: label(&provider),
        };
        Reply::Card(Box::new(self.card(
            shows,
            Does::Switch(Box::new(pick)),
            text,
        )))
    }

    /// `config.yaml` keeps what a server of the older list named.
    async fn keep_models(&self, offer: &mut Offer) {
        let Some(server) = offer.entry.take().filter(|_| !offer.models.is_empty()) else {
            return;
        };
        let home = self.gateway.home.path().to_owned();
        let models = offer.models.clone();
        let saved = spawn_blocking(move || save_models(&home, &server, &models));
        // Only a panic ends it early, and that has its own line in the log.
        saved.await.ok();
    }

    async fn rows(&self, config: &Config, current: &Current<'_>) -> Vec<Row> {
        let catalog = &self.gateway.catalog;
        let mut rows = Vec::new();
        for mut offer in config.offers(current) {
            let listed = catalog.for_card(&offer.endpoint, offer.from, offer.is_pinned);
            let mut is_empty_ollama = false;
            if let Some(listed) = listed.await {
                is_empty_ollama = listed.is_native && listed.models.is_empty();
                offer.models = listed.models;
                if offer.from == Source::Server {
                    self.keep_models(&mut offer).await;
                }
            }
            offer.models.retain(|model| !catalog.draws(model));
            rows.push(Row {
                offer,
                is_empty_ollama,
            });
        }
        let now = rows
            .iter_mut()
            .find(|row| row.offer.is_current && !row.is_empty_ollama);
        if let Some(Row { offer, .. }) = now {
            let model = current.model.to_owned();
            if !model.is_empty() && !offer.models.contains(&model) {
                offer.models.insert(0, model);
            }
        }
        rows.sort_by_key(|Row { offer, .. }| (!offer.is_current, Reverse(offer.models.len())));
        rows
    }
}
