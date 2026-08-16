//! Scratch/demo binary: round-trip serialize -> deserialize, exercising the `All` enum.

use rsync_safe_db::{deserialize, serialize, Entity};
use uuid::Uuid;

#[derive(Clone, Entity)]
#[entity(type = "test")]
struct Test {
    id: Uuid,
    #[property]
    test: String,
    #[property]
    value: String,

    /// Child entity.
    #[attribute]
    a: AttrA,
}

#[derive(Clone, Entity)]
#[entity(type = "attr_a")]
struct AttrA {
    id: Uuid,
    #[property]
    something: String,
}

/// The set of every entity type that can exist in the system. Deriving `Entity` generates the
/// `IsEntity` dispatch impl, the `Unmarshal` dispatch impl (driven by `entity_type`), and
/// `TryFrom<All>` for each inner type.
#[allow(dead_code)]
#[derive(Clone, Entity)]
enum All {
    Test(Test),
    AttrA(AttrA),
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
    let root = All::Test(test);

    // --- serialize ---
    let original = serialize(&root);
    println!("=== serialized ({}) ===", original.len());
    for entry in &original {
        println!("{entry}");
    }

    // --- deserialize (no factory: dispatch is derived on `All`) ---
    let reconstructed = deserialize::<All>(&original).expect("deserialize failed");
    let new_root = reconstructed.last().expect("no entities reconstructed");

    println!("\n=== deserialized (matched on `All`) ===");
    match new_root {
        All::Test(t) => {
            println!("root = All::Test");
            println!("  id          = {}", t.id);
            println!("  test        = {}", t.test);
            println!("  value       = {}", t.value);
            println!("  a.id        = {}", t.a.id);
            println!("  a.something = {}", t.a.something);
        }
        All::AttrA(a) => {
            println!("root = All::AttrA");
            println!("  id          = {}", a.id);
            println!("  something   = {}", a.something);
        }
    }

    // --- round-trip check ---
    let roundtrip = serialize(new_root);
    println!(
        "\n=== round-trip {} ===",
        if original == roundtrip {
            "OK"
        } else {
            "MISMATCH"
        }
    );
}
