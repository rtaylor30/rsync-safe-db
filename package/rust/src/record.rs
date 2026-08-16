use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use uuid::Uuid;

/// A single parsed serialization record: the intermediate form used during deserialization.
///
/// Each entry produced by [`crate::serialize`] parses into a `Record`. The `entity_type` field is
/// the type discriminator used to decide which concrete entity to reconstruct.
#[derive(Debug, Clone, Deserialize)]
pub struct Record {
    /// The entity type discriminator (e.g. `"test"`, `"attr_a"`).
    #[serde(rename = "type")]
    pub entity_type: String,
    pub id: Uuid,
    pub properties: Map<String, Value>,
    /// Attribute name -> child entity id. Children are resolved from the `index` passed to
    /// [`crate::Unmarshal::unmarshal`]; they always appear earlier in the input because
    /// serialization is post-order. For a reference-list attribute, the value is the collection
    /// node's id (see [`crate::collection_id`]); its members are resolved via `PartOf`
    /// relationships from the `partof` index.
    pub attributes: BTreeMap<String, Uuid>,
    /// The entity's relationships. `PartOf` entries on reference-list members are resolved by
    /// [`crate::deserialize`] to reconstruct list attributes; `Parent`/`Supercedes` are stored and
    /// surfaced via [`crate::IsEntity::relationships`]. Defaults to empty for legacy records.
    #[serde(default)]
    pub relationships: Vec<crate::Relationship>,
}
