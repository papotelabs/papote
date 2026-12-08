//! A patch field that tells "clear" from "keep": with `#[serde(default, with = "present")]` a
//! field given as `null` reads `Some(None)` and an absent one stays `None`, and only a field
//! that is `Some` is written back (with `skip_serializing_if = "Option::is_none"`).

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Writes the inner value: `Some(None)` as `null`.
pub(crate) fn serialize<S: Serializer, T: Serialize>(
    value: &Option<Option<T>>,
    s: S,
) -> Result<S::Ok, S::Error> {
    value.as_ref().and_then(Option::as_ref).serialize(s)
}

/// Reads a present field, `null` included, as `Some`.
pub(crate) fn deserialize<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}
