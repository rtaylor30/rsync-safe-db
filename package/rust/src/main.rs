use rsync_safe_db::models::Entity;
use serde_json::{Map, Value};
use uuid::Uuid;
use std::collections::BTreeMap;

#[derive(Clone)]
struct Test {
    id: Uuid,
    test: String,
    value: String,

    a: AttrA,
}

#[derive(Clone)]
struct AttrA {
    id: Uuid,
    something: String,
}

enum All {
    Test(Test),
    AttrA(AttrA),
}

impl<'a> Entity<'a, Test, All> for Test {
    fn id(&self) -> Uuid {
        self.id
    }

    fn entity_type(&self) -> &'a str {
        "test"
    }

    fn attributes(&self) -> BTreeMap<&'a str, All> {
        let mut map = BTreeMap::new();
        map.insert("a", All::AttrA(self.a.clone()));
        map
    }

    fn unmarshal_properties(&self, payload: Map<String, Value>) -> Test {
        Test {
            id: self.id,
            test: payload
                .get("test")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            value: payload
                .get("value")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            a: self.a.clone(),
        }
    }

    fn marshal_properties(&self) -> Map<String, Value> {
        let mut map = Map::new();
        map.insert("test".to_string(), Value::String(self.test.clone()));
        map.insert("value".to_string(), Value::String(self.value.clone()));
        map
    }
}

impl<'a> Entity<'a, AttrA, All> for AttrA {
    fn id(&self) -> Uuid {
        self.id
    }

    fn entity_type(&self) -> &'a str {
        "attr_a"
    }

    fn attributes(&self) -> BTreeMap<&'a str, All> {
        BTreeMap::new()
    }

    fn unmarshal_properties(&self, payload: Map<String, Value>) -> AttrA {
        AttrA {
            id: self.id,
            something: payload
                .get("something")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        }
    }

    fn marshal_properties(&self) -> Map<String, Value> {
        let mut map = Map::new();
        map.insert("something".to_string(), Value::String(self.something.clone()));
        map
    }
}

impl<'a> Entity<'a, All, All> for All {
    fn id(&self) -> Uuid {
        match self {
            All::Test(t) => t.id(),
            All::AttrA(a) => a.id(),
        }
    }

    fn entity_type(&self) -> &'a str {
        match self {
            All::Test(t) => t.entity_type(),
            All::AttrA(a) => a.entity_type(),
        }
    }

    fn attributes(&self) -> BTreeMap<&'a str, All> {
        match self {
            All::Test(t) => t.attributes(),
            All::AttrA(a) => a.attributes(),
        }
    }

    fn unmarshal_properties(&self, payload: Map<String, Value>) -> All {
        match self {
            All::Test(t) => All::Test(t.unmarshal_properties(payload)),
            All::AttrA(a) => All::AttrA(a.unmarshal_properties(payload)),
        }
    }

    fn marshal_properties(&self) -> Map<String, Value> {
        match self {
            All::Test(t) => t.marshal_properties(),
            All::AttrA(a) => a.marshal_properties(),
        }
    }
}

/// Serialize an entity and all of its descendants to a list of JSON strings.
///
/// The traversal is post-order: every child entity is serialized before its parent, so all
/// dependencies appear in the list prior to the root node. Each entry is a JSON object
/// containing the entity's `type`, `id`, and its marshaled `properties`.
fn serialize<'a, T>(entity: &T) -> Vec<String>
where
    T: Entity<'a, T, All>,
{
    let mut out = Vec::new();

    // Recurse into child entities first so leaf nodes are emitted before their parents.
    for (_, child) in entity.attributes() {
        out.extend(serialize(&child));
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

    let mut attributes = Map::new();
    for (name, child) in entity.attributes() {
        attributes.insert(name.to_string(), Value::String(child.id().to_string()));
    }
    obj.insert("attributes".to_string(), Value::Object(attributes));

    out.push(serde_json::to_string(&obj).expect("entity must be JSON serializable"));
    out
}

fn main() {
    let attr_a = AttrA {
        id: Uuid::now_v7(),
        something: "hello".to_string(),
    };

    let test = Test {
        id: Uuid::now_v7(),
        test: "name".to_string(),
        value: "42".to_string(),
        a: attr_a,
    };

    for entry in serialize(&test) {
        println!("{entry}");
    }
}
