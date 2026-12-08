//! The custom metadata kept on each target, and which targets a channel offers.
//!
//! TUF gives each target its length and hashes; Papote adds, in the target's `custom` object:
//! - `channel`: `stable` or `beta`;
//! - `yanked`: `true` once withdrawn (the file stays, so going back stays possible);
//! - `papote`: for a plugin package, the Papote versions it fits (a semver range);
//! - `api`: for a server image, the client API versions it accepts, `{ "min": N, "max": N }`;
//! - `notes` and `published`: for a release, its notes and when it was added (RFC 3339), which
//!   `feed` copies into Tauri's `latest.json`; `published` also for a server image and a plugin
//!   package;
//! - for a plugin package, its card, read from the package's own `plugin.json` when it is
//!   published, so a listing needs no second fetch (wiki: Updates and distribution › The index
//!   of a source): `name`, `description`, `category`, `publisher` (the name), `keywords`, `logo`
//!   (the target name of the logo published beside it), and `security` (a patch or security
//!   fix, which the "patch and security only" update policy takes).
//!
//! The installer and its `.sig` carry the same record, so promoting or yanking a version moves
//! both at once.

use crate::Error;
use serde_json::Value;
use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

/// A release channel. A `beta` follower is offered every `stable` release as well (the
/// newest of both wins where one is picked); a `stable` follower sees `stable` only.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    /// Tested releases.
    Stable,
    /// Early releases.
    Beta,
}

impl Channel {
    /// Every channel, in the order feeds are written.
    pub const ALL: [Channel; 2] = [Channel::Stable, Channel::Beta];

    /// The channel's name in records and paths.
    pub fn as_str(self) -> &'static str {
        match self {
            Channel::Stable => "stable",
            Channel::Beta => "beta",
        }
    }

    /// Whether a follower of `self` is offered a target published on `target`.
    pub fn offers(self, target: Channel) -> bool {
        match self {
            Channel::Stable => target == Channel::Stable,
            Channel::Beta => true,
        }
    }
}

impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Channel {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        match s {
            "stable" => Ok(Channel::Stable),
            "beta" => Ok(Channel::Beta),
            other => Err(Error::Invalid(format!(
                "The channel must be stable or beta, not {other:?}."
            ))),
        }
    }
}

/// The client API versions a server accepts, both ends included: the `api` of the `hello`
/// handshake (`papote_core::API_VERSION`). A server today refuses any `api` but its own, so
/// `min == max`; a server that keeps accepting older clients widens `min`. Two integers, not a
/// semver range like `papote`, because the API number is one integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApiRange {
    /// The oldest API accepted.
    pub min: u32,
    /// The newest API accepted.
    pub max: u32,
}

impl ApiRange {
    /// The range of one API version.
    pub fn exactly(api: u32) -> Self {
        ApiRange { min: api, max: api }
    }

    /// Whether a client speaking `api` is accepted.
    pub fn accepts(self, api: u32) -> bool {
        (self.min..=self.max).contains(&api)
    }

    /// Reads the `api` field. Fails closed: anything but `{ "min": N, "max": N }` with
    /// `min <= max` is an error, never a range wider than was signed.
    fn read(value: Option<&Value>) -> Result<Option<ApiRange>, Error> {
        let bad =
            || Error::Invalid("A target's api range is not { min, max } with min <= max.".into());
        let Some(value) = value else {
            return Ok(None);
        };
        let obj = value.as_object().ok_or_else(bad)?;
        if obj.len() != 2 {
            return Err(bad());
        }
        let end = |k: &str| {
            obj.get(k)
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(bad)
        };
        let (min, max) = (end("min")?, end("max")?);
        if min > max {
            return Err(bad());
        }
        Ok(Some(ApiRange { min, max }))
    }

    fn to_value(self) -> Value {
        serde_json::json!({ "min": self.min, "max": self.max })
    }
}

impl fmt::Display for ApiRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.min == self.max {
            write!(f, "{}", self.min)
        } else {
            write!(f, "{} to {}", self.min, self.max)
        }
    }
}

/// Papote's fields of a target's `custom` metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// The channel it is published on.
    pub channel: Channel,
    /// Withdrawn: offered to no one, kept on disk.
    pub yanked: bool,
    /// For a plugin, the Papote versions it fits.
    pub papote: Option<String>,
    /// For a server image, the client API versions it accepts.
    pub api: Option<ApiRange>,
    /// For a release, its notes.
    pub notes: Option<String>,
    /// For a release, a server image or a plugin package, when it was added (RFC 3339).
    pub published: Option<String>,
    /// For a plugin package, the card shown before any download. Empty for other targets.
    pub card: Card,
    /// For a plugin package, a patch or security fix: offered by the "patch and security only"
    /// policy. `false` unless set, and read as `false` when it is not a boolean, so a malformed
    /// flag never widens what is applied automatically.
    pub security: bool,
}

/// A plugin package's card fields, copied from its `plugin.json`. A preview only: the install
/// view shows the package's own manifest, and an `id` or `version` that disagrees with it refuses
/// the install. Each field is left out when the manifest has none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Card {
    /// The plugin's name.
    pub name: Option<String>,
    /// Its one-line description.
    pub description: Option<String>,
    /// Its catalogue category.
    pub category: Option<String>,
    /// Its publisher's display name (never the origin badge, which is the key's).
    pub publisher: Option<String>,
    /// Its search keywords.
    pub keywords: Vec<String>,
    /// The target name of its logo, `plugins/<id>/<version>/logo.<ext>`.
    pub logo: Option<String>,
    /// Its manifest's `icon` (a Lucide name or an `.svg` path), absent in older records.
    pub icon: Option<String>,
    /// Its manifest's `mark` (`{ colouring, pieces }`) as JSON **text**, absent in older records.
    /// Text, not a nested object: the points are floats, which TUF's canonical JSON refuses in
    /// signed metadata. Kept unchecked here: the index reader checks it with `papote_core`'s
    /// `mark::read`.
    pub mark: Option<String>,
    /// Its manifest says experimental. Absent in older records, and read as `false` unless it is
    /// the boolean true.
    pub experimental: bool,
}

impl Card {
    /// Reads the card fields. Lenient, as the client is: a field that is not text is absent, a
    /// keyword that is not text is dropped.
    fn read(custom: &HashMap<String, Value>) -> Card {
        let text = |key: &str| custom.get(key).and_then(Value::as_str).map(str::to_string);
        let keywords = custom
            .get("keywords")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        Card {
            name: text("name"),
            description: text("description"),
            category: text("category"),
            publisher: text("publisher"),
            keywords,
            logo: text("logo"),
            icon: text("icon"),
            mark: text("mark"),
            experimental: custom.get("experimental") == Some(&Value::Bool(true)),
        }
    }

    /// The fields to write, `None` for those to remove.
    fn fields(&self) -> [(&'static str, Option<Value>); 9] {
        let text = |value: &Option<String>| value.as_deref().map(Value::from);
        let keywords = (!self.keywords.is_empty()).then(|| Value::from(self.keywords.clone()));
        [
            ("name", text(&self.name)),
            ("description", text(&self.description)),
            ("category", text(&self.category)),
            ("publisher", text(&self.publisher)),
            ("keywords", keywords),
            ("logo", text(&self.logo)),
            ("icon", text(&self.icon)),
            ("mark", text(&self.mark)),
            (
                "experimental",
                self.experimental.then_some(Value::Bool(true)),
            ),
        ]
    }
}

impl Record {
    /// A new, unyanked record on `channel`.
    pub fn new(channel: Channel) -> Self {
        Record {
            channel,
            yanked: false,
            papote: None,
            api: None,
            notes: None,
            published: None,
            card: Card::default(),
            security: false,
        }
    }

    /// Reads the record from a target's `custom`. A target without a channel is not Papote's
    /// and gets `None`; a channel that is not known is an error (the repository is newer than
    /// this tool).
    pub fn read(custom: &HashMap<String, Value>) -> Result<Option<Record>, Error> {
        let Some(channel) = custom.get("channel") else {
            return Ok(None);
        };
        let channel = channel
            .as_str()
            .ok_or_else(|| Error::Invalid("A target's channel is not a string.".into()))?
            .parse()?;
        let text = |key: &str| custom.get(key).and_then(Value::as_str).map(str::to_string);
        // Fails closed: a `yanked` that is not a boolean (`"true"`, `1`) must never put a
        // withdrawn version back on offer.
        let yanked = match custom.get("yanked") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => {
                return Err(Error::Invalid(
                    "A target's yanked flag is not true or false.".into(),
                ));
            }
        };
        Ok(Some(Record {
            channel,
            yanked,
            papote: text("papote"),
            api: ApiRange::read(custom.get("api"))?,
            notes: text("notes"),
            published: text("published"),
            card: Card::read(custom),
            security: custom.get("security") == Some(&Value::Bool(true)),
        }))
    }

    /// Writes the record into `custom`, keeping any other field there.
    pub fn write(&self, custom: &mut HashMap<String, Value>) {
        custom.insert("channel".into(), Value::from(self.channel.as_str()));
        custom.insert("yanked".into(), Value::from(self.yanked));
        let mut put = |key: &str, value: Option<Value>| match value {
            Some(v) => {
                custom.insert(key.into(), v);
            }
            None => {
                custom.remove(key);
            }
        };
        let text = |value: &Option<String>| value.as_deref().map(Value::from);
        put("papote", text(&self.papote));
        put("api", self.api.map(ApiRange::to_value));
        put("notes", text(&self.notes));
        put("published", text(&self.published));
        for (key, value) in self.card.fields() {
            put(key, value);
        }
        put("security", self.security.then_some(Value::Bool(true)));
    }

    /// Whether a follower of `channel` is offered this target.
    pub fn offered_on(&self, channel: Channel) -> bool {
        !self.yanked && channel.offers(self.channel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_round_trip_and_keep_other_fields() {
        let mut custom = HashMap::new();
        custom.insert("other".to_string(), Value::from(1));
        let mut r = Record::new(Channel::Beta);
        r.papote = Some(">=0.3, <0.5".into());
        r.write(&mut custom);
        assert_eq!(Record::read(&custom).unwrap(), Some(r.clone()));
        assert_eq!(custom.get("other"), Some(&Value::from(1)));

        r.papote = None;
        r.yanked = true;
        r.write(&mut custom);
        assert!(!custom.contains_key("papote"));
        assert_eq!(Record::read(&custom).unwrap(), Some(r));
    }

    #[test]
    fn a_plugin_card_round_trips_and_is_read_leniently() {
        let mut custom = HashMap::new();
        let mut r = Record::new(Channel::Stable);
        r.card = Card {
            name: Some("Wiki".into()),
            description: Some("Pages".into()),
            category: None,
            publisher: Some("Papote".into()),
            keywords: vec!["docs".into(), "notes".into()],
            logo: Some("plugins/wiki/1.0.0/logo.svg".into()),
            icon: Some("book-open".into()),
            mark: Some(r#"{"colouring":"fig","pieces":[]}"#.into()),
            experimental: true,
        };
        r.security = true;
        r.write(&mut custom);
        assert_eq!(custom["icon"], "book-open");
        assert!(
            custom["mark"].is_string(),
            "text: signed JSON has no floats"
        );
        assert_eq!(custom["keywords"], serde_json::json!(["docs", "notes"]));
        assert_eq!(custom["security"], Value::Bool(true));
        assert_eq!(custom["experimental"], Value::Bool(true));
        assert!(!custom.contains_key("category"));
        assert_eq!(Record::read(&custom).unwrap(), Some(r.clone()));

        r.card = Card::default();
        r.security = false;
        r.write(&mut custom);
        for key in [
            "name",
            "description",
            "publisher",
            "keywords",
            "logo",
            "icon",
            "mark",
            "security",
            "experimental",
        ] {
            assert!(!custom.contains_key(key), "{key} stayed");
        }

        custom.insert("name".into(), Value::from(3));
        custom.insert("keywords".into(), serde_json::json!(["ok", 2, null]));
        custom.insert("security".into(), Value::from("true"));
        let read = Record::read(&custom).unwrap().unwrap();
        assert_eq!(read.card.name, None);
        assert_eq!(read.card.keywords, vec!["ok".to_string()]);
        assert!(!read.security, "a security flag that is not true is false");
        custom.insert("experimental".into(), Value::from("true"));
        assert!(!Record::read(&custom).unwrap().unwrap().card.experimental);
    }

    #[test]
    fn a_record_without_icon_still_reads() {
        let mut custom = HashMap::new();
        custom.insert("channel".into(), Value::from("stable"));
        custom.insert("name".into(), Value::from("Wiki"));
        let read = Record::read(&custom).unwrap().unwrap();
        assert_eq!(read.card.icon, None);
        assert_eq!(read.card.mark, None);
        assert_eq!(read.card.name.as_deref(), Some("Wiki"));
    }

    #[test]
    fn a_target_without_channel_is_not_papotes() {
        assert_eq!(Record::read(&HashMap::new()).unwrap(), None);
        let mut custom = HashMap::new();
        custom.insert("channel".into(), Value::from("nightly"));
        assert!(Record::read(&custom).is_err());
    }

    #[test]
    fn beta_sees_stable_and_nobody_sees_yanked() {
        let stable = Record::new(Channel::Stable);
        let beta = Record::new(Channel::Beta);
        assert!(stable.offered_on(Channel::Stable));
        assert!(stable.offered_on(Channel::Beta));
        assert!(!beta.offered_on(Channel::Stable));
        assert!(beta.offered_on(Channel::Beta));
        let mut yanked = stable;
        yanked.yanked = true;
        assert!(!yanked.offered_on(Channel::Stable));
        assert!(!yanked.offered_on(Channel::Beta));
    }

    #[test]
    fn a_malformed_yanked_flag_fails_closed() {
        for bad in [
            Value::from("true"),
            Value::from(1),
            Value::from("false"),
            serde_json::json!({}),
        ] {
            let mut custom = HashMap::new();
            custom.insert("channel".into(), Value::from("stable"));
            custom.insert("yanked".into(), bad.clone());
            assert!(Record::read(&custom).is_err(), "yanked = {bad} was read");
        }
    }

    #[test]
    fn api_ranges_round_trip_and_fail_closed() {
        let mut custom = HashMap::new();
        let mut r = Record::new(Channel::Stable);
        r.api = Some(ApiRange::exactly(3));
        r.write(&mut custom);
        assert_eq!(custom["api"], serde_json::json!({ "min": 3, "max": 3 }));
        assert_eq!(Record::read(&custom).unwrap(), Some(r));
        assert!(ApiRange::exactly(3).accepts(3));
        assert!(!ApiRange::exactly(3).accepts(2));
        for bad in [
            serde_json::json!(1),
            serde_json::json!("1"),
            serde_json::json!({ "min": 2, "max": 1 }),
            serde_json::json!({ "min": 1 }),
            serde_json::json!({ "min": 1, "max": "2" }),
            serde_json::json!({ "min": -1, "max": 1 }),
            serde_json::json!({ "min": 1, "max": 5_000_000_000u64 }),
            serde_json::json!({ "min": 1, "max": 1, "also": 2 }),
        ] {
            custom.insert("api".into(), bad.clone());
            assert!(Record::read(&custom).is_err(), "api = {bad}");
        }
    }

    #[test]
    fn channel_names_are_exact() {
        for bad in ["Stable", "STABLE", " stable", "beta\n", "", "nightly"] {
            assert!(bad.parse::<Channel>().is_err(), "{bad:?}");
            let mut custom = HashMap::new();
            custom.insert("channel".into(), Value::from(bad));
            assert!(Record::read(&custom).is_err(), "{bad:?}");
        }
        let mut custom = HashMap::new();
        custom.insert("channel".into(), Value::from(true));
        assert!(Record::read(&custom).is_err());
    }

    #[test]
    fn a_stable_follower_is_never_offered_beta() {
        let beta = Record::new(Channel::Beta);
        assert!(!beta.offered_on(Channel::Stable));
        assert!(!Channel::Stable.offers(Channel::Beta));
    }
}
