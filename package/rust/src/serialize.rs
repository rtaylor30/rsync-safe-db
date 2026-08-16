use serde_json::{Map, Value};

use crate::IsEntity;

/// Serialize an entity and all of its descendants to a list of JSON strings.
///
/// The traversal is post-order: every child entity is serialized before its parent, so all
/// dependencies appear in the list prior to the root node. Each entry is a JSON object containing
/// the entity's `type`, `id`, its marshaled `properties`, and an `attributes` map of
/// `{attribute_name: child_id}`.
pub fn serialize(entity: &dyn IsEntity) -> Vec<String> {
    let mut out = Vec::new();

    // Borrow all child references once and reuse them for both the recursive descent and the
    // attribute id map.
    let attributes = entity.attributes();

    for (_, child) in &attributes {
        out.extend(serialize(*child));
    }

    let mut obj = Map::new();
    obj.insert(
        "type".to_string(),
        Value::String(entity.entity_type().to_string()),
    );
    obj.insert("id".to_string(), Value::String(entity.id().to_string()));
    obj.insert(
        "properties".to_string(),
        Value::Object(entity.marshal_properties()),
    );

    let mut attr_map = Map::new();
    for (name, child) in &attributes {
        attr_map.insert(name.to_string(), Value::String(child.id().to_string()));
    }
    obj.insert("attributes".to_string(), Value::Object(attr_map));

    out.push(serde_json::to_string(&obj).expect("entity must be JSON serializable"));
    out
}
