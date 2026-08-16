use serde_json::{Map, Value};
use std::collections::BTreeMap;
use uuid::Uuid;

pub trait Entity<'a, T, Possibles> {
    // Must have a UUID7 identifier assigned to it
    fn id(&self) -> Uuid;

    // Must have an entity type associated with it as a string
    fn entity_type(&self) -> &'a str;

    // Must have a attributes associated with it
    fn attributes(&self) -> BTreeMap<&'a str, Possibles>;

    fn unmarshal_properties(&self, payload: Map<String, Value>) -> T;

    fn marshal_properties(&self) -> Map<String, Value>;
}
