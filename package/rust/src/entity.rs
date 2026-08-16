use serde_json::{Map, Value};
use std::collections::BTreeMap;
use uuid::Uuid;

/// A directed relationship from one entity to another, identified by the target's id.
///
/// Relationships are stored as a vector on each entity (see [`IsEntity::relationships`]) and are
/// serialized alongside the entity record. They are intentionally an enum, not a map: each variant
/// names a distinct, well-defined kind of link.
///
/// - [`Relationship::Parent`]: the entity's parent is the target.
/// - [`Relationship::PartOf`]: the entity is a member of the target attribute-list node. This is
///   the structural link that binds reference-list members (e.g. a `Comment`) to their collection
///   node (e.g. a document's `comments` attribute). It is injected automatically by
///   [`crate::serialize`] for `#[attribute] field: Vec<T>` members and resolved by
///   [`crate::deserialize`]; it is not declared manually.
/// - [`Relationship::Supercedes`]: the entity is meant to replace the target entity. The
///   relationship is stored and round-tripped; resolution of the replacement is left to the caller.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", content = "target", rename_all = "snake_case")]
pub enum Relationship {
    Parent(Uuid),
    PartOf(Uuid),
    Supercedes(Uuid),
}

impl Relationship {
    /// The id of the entity this relationship points at.
    pub fn target(&self) -> Uuid {
        match self {
            Relationship::Parent(t) | Relationship::PartOf(t) | Relationship::Supercedes(t) => *t,
        }
    }
}

/// A reference-list attribute exposed by [`IsEntity::list_attributes`].
///
/// A list attribute is declared as `#[attribute] field: Vec<T>` where `T: IsEntity`. Unlike a
/// single `#[attribute]` (which embeds the child), a list attribute is serialized *by reference*:
/// each member becomes its own dangling entity in the log, linked back to a per-attribute
/// collection node via a [`Relationship::PartOf`] relationship. The collection node's id is a
/// UUID v7 allocated at serialize time (see [`crate::collection_id`]); it is not derived from the
/// parent, so re-serialize mints a fresh node id.
///
/// `members` borrows from the owning entity; the serialize traversal walks them by reference.
pub struct ListAttribute<'a> {
    /// The attribute name (matches the field name and the key in the parent's `attributes` map).
    pub name: &'static str,
    /// The member entities, in the order stored on the struct. [`crate::serialize`] emits them
    /// sorted by id; [`crate::deserialize`] reconstructs them sorted by id.
    pub members: Vec<&'a dyn IsEntity>,
}

/// A serializable entity in the rsync-safe database.
///
/// The trait is object-safe and intentionally free of generic parameters: every entity type
/// exposes the same shape (an id, a type string, a set of properties, a set of child attribute
/// entities, a set of reference-list attributes, and a set of relationships). Because
/// `attributes` returns borrowed trait objects (`&dyn IsEntity`), the serialization system can
/// walk an entire entity tree without knowing any of the concrete types involved and without a
/// separate "all possible entities" enum.
///
/// Most users should not implement this by hand. Derive it with `#[derive(Entity)]` and annotate
/// fields with `#[id]`/`#[property]`/`#[attribute]`/`#[relationship(...)]` (see the macro
/// documentation).
pub trait IsEntity {
    /// The entity's UUID7 identifier.
    fn id(&self) -> Uuid;

    /// A stable string identifying the entity's type.
    fn entity_type(&self) -> &'static str;

    /// The entity's own (non-entity) data, serialized to a JSON map.
    fn marshal_properties(&self) -> Map<String, Value>;

    /// The entity's single child entities, keyed by attribute name. The returned references borrow
    /// from `self`, so the tree is walked by reference with no cloning. Reference-list attributes
    /// (`#[attribute] field: Vec<T>`) are exposed separately via [`IsEntity::list_attributes`].
    fn attributes(&self) -> BTreeMap<&'static str, &dyn IsEntity>;

    /// The entity's reference-list attributes (`#[attribute] field: Vec<T>`). Each entry pairs the
    /// attribute name with its member entities. Empty by default.
    fn list_attributes(&self) -> Vec<ListAttribute<'_>> {
        Vec::new()
    }

    /// The entity's declared relationships (e.g. `#[relationship(parent)]`,
    /// `#[relationship(supercedes)]`). The structural [`Relationship::PartOf`] used by
    /// reference-list attributes is injected by serialization and is not included here. Empty by
    /// default.
    fn relationships(&self) -> Vec<Relationship> {
        Vec::new()
    }
}
