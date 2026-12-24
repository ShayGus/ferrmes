//! The coloured card in a message.

use crate::model::Cell;
use serde_json::{Map, Value, json};

/// The value of a named colour, such as `discord.Color.greyple()`.
pub fn color(name: &str) -> Option<u64> {
    Some(match name {
        "blue" => 0x34_98db,
        "dark_grey" => 0x60_7d8b,
        "gold" => 0xf1_c40f,
        "green" => 0x2e_cc71,
        "greyple" => 0x99_aab5,
        "orange" => 0xe6_7e22,
        "purple" => 0x9b_59b6,
        "red" => 0xe7_4c3c,
        _ => return None,
    })
}

/// A card. Hermes changes the one that it got with a message and sends it again.
#[derive(Debug, Default)]
pub struct Embed(Cell<Map<String, Value>>);

impl Embed {
    /// A new card of the kind `rich`.
    pub fn new(title: Option<String>, description: Option<String>, color: Option<u64>) -> Self {
        let embed = Self::from_json(&json!({"type": "rich", "flags": 0}));
        embed.set("title", title.into());
        embed.set("description", description.into());
        embed.set("color", color.into());
        embed
    }

    pub fn from_json(data: &Value) -> Self {
        Self(Cell::new(data.as_object().cloned().unwrap_or_default()))
    }

    pub fn get(&self, name: &str) -> Value {
        self.0
            .read(|card| card.get(name).cloned().unwrap_or_default())
    }

    /// `null` takes the part away.
    pub fn set(&self, name: &str, value: Value) {
        self.0.write(|card| match value {
            Value::Null => drop(card.shift_remove(name)),
            value => drop(card.insert(name.to_owned(), value)),
        });
    }

    pub fn set_footer(&self, text: Option<String>, icon: Option<String>) {
        let mut footer = json!({});
        if let Some(text) = text {
            footer["text"] = text.into();
        }
        if let Some(icon) = icon {
            footer["icon_url"] = icon.into();
        }
        self.set("footer", footer);
    }

    pub fn set_author(&self, name: &str, url: Option<String>, icon: Option<String>) {
        let mut author = json!({"name": name});
        if let Some(url) = url {
            author["url"] = url.into();
        }
        if let Some(icon) = icon {
            author["icon_url"] = icon.into();
        }
        self.set("author", author);
    }

    pub fn add_field(&self, name: &str, value: &str, inline: bool) {
        let field = json!({"inline": inline, "name": name, "value": value});
        self.0.write(|card| {
            let fields = card.entry("fields").or_insert_with(|| json!([]));
            if let Some(fields) = fields.as_array_mut() {
                fields.push(field);
            }
        });
    }

    pub fn clear_fields(&self) {
        self.set("fields", json!([]));
    }

    /// The card as Discord wants it, in the order of `discord.py`.
    pub fn to_json(&self) -> Value {
        const PARTS: [&str; 8] = [
            "footer",
            "image",
            "thumbnail",
            "video",
            "provider",
            "author",
            "fields",
            "flags",
        ];
        self.0.read(|card| {
            let mut done = Map::new();
            let mut take = |name: &str| {
                let value = card.get(name).cloned();
                // The flags are always there.
                if let Some(value) = value.or_else(|| (name == "flags").then(|| 0.into())) {
                    done.insert(name.to_owned(), value);
                }
            };
            PARTS.into_iter().for_each(&mut take);
            take("color");
            take("timestamp");
            for name in ["type", "description", "url", "title"] {
                if card
                    .get(name)
                    .and_then(Value::as_str)
                    .is_some_and(|text| !text.is_empty())
                {
                    take(name);
                }
            }
            done.into()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_has_the_order_of_discord_py() {
        let card = Embed::new(Some("T".to_owned()), Some("D".to_owned()), color("greyple"));
        card.add_field("a", "b", false);
        card.set_footer(Some("end".to_owned()), None);
        let text = r#"{"footer":{"text":"end"},"fields":[{"inline":false,"name":"a","value":"b"}],"flags":0,"color":10070709,"type":"rich","description":"D","title":"T"}"#;
        assert_eq!(card.to_json().to_string(), text);
    }

    #[test]
    fn a_received_card_goes_back_with_its_changes() {
        let got = json!({"type": "rich", "title": "Ask", "color": 1, "content_scan_version": 0});
        let card = Embed::from_json(&got);
        card.set("color", 2.into());
        assert_eq!(
            card.to_json(),
            json!({"flags": 0, "color": 2, "type": "rich", "title": "Ask"})
        );
    }
}
