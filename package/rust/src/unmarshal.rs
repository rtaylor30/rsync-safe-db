use std::collections::HashMap;
use uuid::Uuid;

use crate::Record;

/// Reconstruct a registry value (the entity enum) from a parsed [`Record`], used by
/// [`crate::deserialize`].
///
/// This is derived on the entity enum by `#[derive(Entity)]`; it dispatches on the record's
/// `entity_type` discriminator to construct the matching variant, resolving child attributes
/// from an index of already-built entities.
pub trait Unmarshal: Sized + Clone {
    fn unmarshal(record: &Record, index: &HashMap<Uuid, Self>) -> Self;
}
