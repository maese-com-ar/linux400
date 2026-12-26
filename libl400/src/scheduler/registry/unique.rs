//! Reject duplicate JSON object members before typed decoding can discard data.
use serde::{
    Deserialize, Deserializer,
    de::{self, MapAccess, SeqAccess, Visitor},
};
use std::{collections::BTreeSet, fmt, io};
struct Unique;
impl<'de> Deserialize<'de> for Unique {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Walk;
        impl<'de> Visitor<'de> for Walk {
            type Value = Unique;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("JSON without duplicate members")
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Unique, E> {
                Ok(Unique)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Unique, E> {
                Ok(Unique)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Unique, E> {
                Ok(Unique)
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Unique, E> {
                Ok(Unique)
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Unique, E> {
                Ok(Unique)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Unique, E> {
                Ok(Unique)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Unique, A::Error> {
                while seq.next_element::<Unique>()?.is_some() {}
                Ok(Unique)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Unique, A::Error> {
                let mut keys = BTreeSet::new();
                while let Some(key) = map.next_key::<String>()? {
                    if !keys.insert(key) {
                        return Err(de::Error::custom("Duplicate registry JSON member"));
                    }
                    map.next_value::<Unique>()?;
                }
                Ok(Unique)
            }
        }
        d.deserialize_any(Walk)
    }
}
pub(super) fn document(bytes: &[u8]) -> io::Result<()> {
    let mut d = serde_json::Deserializer::from_slice(bytes);
    Unique::deserialize(&mut d).map_err(super::invalid)?;
    d.end().map_err(super::invalid)?;
    Ok(())
}
pub(super) fn check(bytes: &[u8]) -> io::Result<()> {
    document(bytes)?;
    // "1" and "01" are distinct JSON strings but the same typed u64 key.
    // Reject that spelling ambiguity before BTreeMap<u64,_> can discard history.
    #[derive(Deserialize)]
    struct NumericKeys {
        jobs: std::collections::BTreeMap<String, de::IgnoredAny>,
        #[serde(default)]
        cursors: std::collections::BTreeMap<String, de::IgnoredAny>,
    }
    let keys: NumericKeys = serde_json::from_slice(bytes).map_err(super::invalid)?;
    for key in keys.jobs.keys().chain(keys.cursors.keys()) {
        if key.parse::<u64>().ok().map(|v| v.to_string()).as_deref() != Some(key) {
            return Err(super::invalid("Noncanonical numeric registry key"));
        }
    }
    Ok(())
}
