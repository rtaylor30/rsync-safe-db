use std::collections::HashMap;
use uuid::Uuid;

use crate::{Record, Relationship, Unmarshal, ATTRIBUTE_LIST_TYPE};

/// Deserialize a list of serialized entity entries into reconstructed entities.
///
/// `entries` must be in dependency order (children before parents), which is exactly what
/// [`crate::serialize`] produces. The library parses each entry into a [`Record`], builds a
/// reverse index of `PartOf` relationships (collection-node id -> member ids, sorted), resolves
/// child references by id, and dispatches on `record.entity_type` to reconstruct the correct
/// entity — no user-supplied factory required.
///
/// Synthetic `__attribute_list` collection-node records are skipped during dispatch: they have no
/// concrete variant in the registry enum, but their id is used as the `PartOf` target to resolve
/// reference-list members.
///
/// The registry type `R` is the enum of all entity types (deriving `Entity`), which provides the
/// dispatch via its [`Unmarshal`] impl. Returns all reconstructed entities in input order (with
/// collection nodes excluded); the root (if there is a single one) is the last element.
pub fn deserialize<R: Unmarshal>(entries: &[String]) -> Result<Vec<R>, serde_json::Error> {
    let mut records: Vec<Record> = Vec::with_capacity(entries.len());
    for entry in entries {
        records.push(serde_json::from_str(entry)?);
    }

    // Reverse index of PartOf relationships: collection-node id -> member ids (sorted by id).
    // Built upfront from every record so a parent can resolve its reference-list members regardless
    // of where the members appear (they always precede the parent due to post-order serialization).
    let mut partof: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for record in &records {
        for rel in &record.relationships {
            if let Relationship::PartOf(target) = rel {
                partof.entry(*target).or_default().push(record.id);
            }
        }
    }
    for member_ids in partof.values_mut() {
        member_ids.sort();
    }

    let mut index: HashMap<Uuid, R> = HashMap::new();
    let mut all: Vec<R> = Vec::with_capacity(records.len());
    for record in &records {
        // Collection nodes are structural bookkeeping, not concrete entities.
        if record.entity_type == ATTRIBUTE_LIST_TYPE {
            continue;
        }
        let entity = R::unmarshal(record, &index, &partof);
        index.insert(record.id, entity.clone());
        all.push(entity);
    }
    Ok(all)
}
