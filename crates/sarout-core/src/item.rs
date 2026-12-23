use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::{Zeroize, ZeroizeOnDrop};

/// Item plaintext, stored encrypted as JSON (docs/PLAN.md section 6).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop, Debug)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ItemData {
    Login(Login),
    Note(Note),
    Generated(Generated),
}

/// A password the generator made for a site, kept in case the signup it was made for fails.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Generated {
    /// The site it was made for.
    pub title: String,
    pub password: String,
    #[serde(default)]
    pub created_at: i64,
    /// Fields written by a newer Sarout version, kept so saving from this version doesn't drop them.
    #[serde(flatten)]
    #[zeroize(skip)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl fmt::Debug for Generated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Generated").finish_non_exhaustive()
    }
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Login {
    pub title: String,
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub totp: Option<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub password_history: Vec<PasswordChange>,
    #[serde(default)]
    pub created_at: i64,
    /// Fields written by a newer Sarout version, kept so saving from this version doesn't drop them.
    #[serde(flatten)]
    #[zeroize(skip)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Note {
    pub title: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub created_at: i64,
    /// Fields written by a newer Sarout version, kept so saving from this version doesn't drop them.
    #[serde(flatten)]
    #[zeroize(skip)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct PasswordChange {
    pub password: String,
    pub changed_at: i64,
}

// Item contents never appear in Debug output (security rule 2), not even titles or usernames.
impl fmt::Debug for Login {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Login").finish_non_exhaustive()
    }
}

impl fmt::Debug for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Note").finish_non_exhaustive()
    }
}

impl fmt::Debug for PasswordChange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PasswordChange").finish_non_exhaustive()
    }
}

impl ItemData {
    pub fn title(&self) -> &str {
        match self {
            ItemData::Login(login) => &login.title,
            ItemData::Note(note) => &note.title,
            ItemData::Generated(generated) => &generated.title,
        }
    }
}

/// A decrypted item with its plaintext row metadata.
#[derive(Clone, Debug)]
pub struct Item {
    pub id: Uuid,
    pub vault_id: Uuid,
    pub revision: u64,
    pub updated_at: i64,
    pub data: ItemData,
}

/// A live row that doesn't decrypt or parse: damaged, or written by a newer Sarout version.
#[derive(Clone, Debug)]
pub struct UnreadableItem {
    /// As stored, because the id itself may be the damaged part.
    pub id: String,
    pub updated_at: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub items: Vec<Item>,
    pub unreadable: Vec<UnreadableItem>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_matches_the_documented_shape() {
        let mut login = Login::default();
        login.title = "Example".into();
        login.urls = vec!["https://example.com".into()];
        login.username = "example-user".into();
        login.password = "pw".into();
        let data = ItemData::Login(login);
        let json: serde_json::Value = serde_json::to_value(&data).unwrap();
        assert_eq!(json["type"], "login");
        assert_eq!(json["username"], "example-user");
        assert_eq!(json["password_history"], serde_json::json!([]));
        assert_eq!(json["totp"], serde_json::Value::Null);

        let note: ItemData =
            serde_json::from_str(r#"{"type":"note","title":"t","future_field":1}"#).unwrap();
        assert_eq!(note.title(), "t");
        let again: serde_json::Value = serde_json::to_value(&note).unwrap();
        assert_eq!(again["future_field"], 1, "unknown field dropped on save");
        assert_eq!(again["type"], "note");
    }
}
