use serde_json::{Map, Value};
use std::collections::BTreeMap;
use uuid::Uuid;

/// A serializable entity in the rsync-safe database.
///
/// The trait is object-safe and intentionally free of generic parameters: every entity type
/// exposes the same shape (an id, a type string, a set of properties, and a set of child
/// attribute entities). Because `attributes` returns borrowed trait objects (`&dyn IsEntity`),
/// the serialization system can walk an entire entity tree without knowing any of the concrete
/// types involved and without a separate "all possible entities" enum.
///
/// Most users should not implement this by hand. Derive it with `#[derive(Entity)]` and annotate
/// fields with `#[id]`/`#[property]`/`#[attribute]` (see the macro documentation).
pub trait IsEntity {
    /// The entity's UUID7 identifier.
    fn id(&self) -> Uuid;

    /// A stable string identifying the entity's type.
    fn entity_type(&self) -> &'static str;

    /// The entity's own (non-entity) data, serialized to a JSON map.
    fn marshal_properties(&self) -> Map<String, Value>;

    /// The entity's child entities, keyed by attribute name. The returned references borrow from
    /// `self`, so the tree is walked by reference with no cloning.
    fn attributes(&self) -> BTreeMap<&'static str, &dyn IsEntity>;
}
