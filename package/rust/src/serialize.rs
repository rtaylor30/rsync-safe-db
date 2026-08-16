use serde_json::{Map, Value};
use uuid::Uuid;

use crate::{IsEntity, ListAttribute, Relationship, ATTRIBUTE_LIST_TYPE};

/// Allocate a fresh collection-node id for a reference-list attribute.
///
/// Each `#[attribute] field: Vec<T>` gets one collection node per `serialize` call; its members
/// back-reference it via a [`Relationship::PartOf`] link. The id is a UUID **v7** (time-ordered),
/// allocated when the node is emitted. Because v7 ids are not derived from the parent or attribute
/// name, re-serializing the same in-memory entity mints a *new* collection-node id (and new
/// `PartOf` targets / attribute refs) — so re-serialize is not byte-stable for reference lists.
/// In the intended append-only usage the node is written once and never regenerated.
pub fn collection_id() -> Uuid {
    Uuid::now_v7()
}

/// Serialize an entity and all of its descendants to a list of JSON strings.
///
/// The traversal is post-order: every child entity is serialized before its parent, so all
/// dependencies appear in the list prior to the root node. Each entry is a JSON object containing
/// the entity's `type`, `id`, its marshaled `properties`, an `attributes` map of
/// `{attribute_name: child_id}`, and a `relationships` array.
///
/// Reference-list attributes (`#[attribute] field: Vec<T>`) are serialized *by reference*: each
/// member is emitted as its own record carrying a `PartOf` relationship to a per-attribute
/// collection node (whose id is allocated via [`collection_id`]), and a synthetic
/// `__attribute_list` record is emitted for the node itself. Members are emitted sorted by id.
pub fn serialize(entity: &dyn IsEntity) -> Vec<String> {
    let mut out = Vec::new();
    serialize_into(entity, &[], &mut out);
    out
}
fn serialize_into(
    entity: &dyn IsEntity,
    injected: &[Relationship],
    out: &mut Vec<String>,
) {
    // Single child entities: recurse first (post-order).
    let attributes = entity.attributes();
    for (_, child) in &attributes {
        serialize_into(*child, &[], out);
    }

    let mut attr_map = Map::new();
    for (name, child) in &attributes {
        attr_map.insert(name.to_string(), Value::String(child.id().to_string()));
    }

    // Reference-list attributes: emit members (sorted by id) with an injected PartOf, then the
    // collection node, then record the node id in the parent's attribute map.
    let lists = entity.list_attributes();
    for la in &lists {
        let node_id = collection_id();
        emit_list_members(la, node_id, out);
        emit_collection_node(node_id, out);
        attr_map.insert(la.name.to_string(), Value::String(node_id.to_string()));
    }

    let mut relationships = entity.relationships();
    relationships.extend(injected.iter().cloned());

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
    obj.insert("attributes".to_string(), Value::Object(attr_map));
    obj.insert(
        "relationships".to_string(),
        serde_json::to_value(&relationships).expect("relationships must be JSON serializable"),
    );

    out.push(serde_json::to_string(&obj).expect("entity must be JSON serializable"));
}

/// Emit each member of a list attribute as its own record, sorted by id, each carrying an injected
/// `PartOf(node_id)` relationship in addition to its own declared relationships.
fn emit_list_members(la: &ListAttribute<'_>, node_id: Uuid, out: &mut Vec<String>) {
    let mut members: Vec<&dyn IsEntity> = la.members.iter().copied().collect();
    members.sort_by_key(|m| m.id());
    let injected = [Relationship::PartOf(node_id)];
    for member in members {
        serialize_into(member, &injected, out);
    }
}

/// Emit the synthetic collection-node record for a reference-list attribute. It carries only an id
/// (no properties, no attributes, no relationships); [`crate::deserialize`] skips it during enum
/// dispatch and uses its id as the `PartOf` target.
fn emit_collection_node(node_id: Uuid, out: &mut Vec<String>) {
    let mut node = Map::new();
    node.insert(
        "type".to_string(),
        Value::String(ATTRIBUTE_LIST_TYPE.to_string()),
    );
    node.insert("id".to_string(), Value::String(node_id.to_string()));
    node.insert("properties".to_string(), Value::Object(Map::new()));
    node.insert("attributes".to_string(), Value::Object(Map::new()));
    node.insert("relationships".to_string(), Value::Array(Vec::new()));
    out.push(serde_json::to_string(&node).expect("node must be JSON serializable"));
}
