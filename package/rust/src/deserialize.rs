use std::collections::HashMap;
use uuid::Uuid;

use crate::{Record, Unmarshal};

/// Deserialize a list of serialized entity entries into reconstructed entities.
///
/// `entries` must be in dependency order (children before parents), which is exactly what
/// [`crate::serialize`] produces. The library parses each entry into a [`Record`], resolves child
/// references by id, and dispatches on `record.entity_type` to reconstruct the correct entity —
/// no user-supplied factory required.
///
/// The registry type `R` is the enum of all entity types (deriving `Entity`), which provides the
/// dispatch via its [`Unmarshal`] impl. Returns all reconstructed entities in input order; the
/// root (if there is a single one) is the last element.
pub fn deserialize<R: Unmarshal>(entries: &[String]) -> Result<Vec<R>, serde_json::Error> {
    let mut records: Vec<Record> = Vec::with_capacity(entries.len());
    for entry in entries {
        records.push(serde_json::from_str(entry)?);
    }

    let mut index: HashMap<Uuid, R> = HashMap::new();
    let mut all: Vec<R> = Vec::with_capacity(records.len());
    for record in &records {
        let entity = R::unmarshal(record, &index);
        index.insert(record.id, entity.clone());
        all.push(entity);
    }
    Ok(all)
}
