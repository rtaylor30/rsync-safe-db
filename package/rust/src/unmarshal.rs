use std::collections::HashMap;
use uuid::Uuid;

use crate::Record;

/// Reconstruct a registry value (the entity enum) from a parsed [`Record`], used by
/// [`crate::deserialize`].
///
/// This is derived on the entity enum by `#[derive(Entity)]`; it dispatches on the record's
/// `entity_type` discriminator to construct the matching variant, resolving child attributes
/// from an index of already-built entities and reference-list members from a `PartOf` index.
pub trait Unmarshal: Sized + Clone {
    /// Reconstruct `Self` from `record`.
    ///
    /// - `index`: entities already built, keyed by id. Single `#[attribute]` children are resolved
    ///   from here (they appear earlier in the input because serialization is post-order).
    /// - `partof`: reverse index of `PartOf` relationships, mapping a reference-list collection
    ///   node id to its member ids (sorted). `#[attribute] field: Vec<T>` members are resolved from
    ///   here.
    fn unmarshal(
        record: &Record,
        index: &HashMap<Uuid, Self>,
        partof: &HashMap<Uuid, Vec<Uuid>>,
    ) -> Self;
}
