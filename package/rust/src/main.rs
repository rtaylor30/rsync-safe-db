//! Scratch/demo binary: round-trip serialize -> deserialize, exercising embedded single
//! attributes (`Test`/`AttrA`) and reference-list attributes (`Document`/`Comment`).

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

    /// Embedded single child entity.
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

#[derive(Clone, Entity)]
#[entity(type = "document")]
struct Document {
    id: Uuid,
    #[property]
    title: String,
    /// Reference-list attribute: members are serialized as dangling `Comment` entities that
    /// back-reference this attribute's collection node via a `PartOf` relationship.
    #[attribute]
    comments: Vec<Comment>,
}

#[derive(Clone, Debug, PartialEq, Entity)]
#[entity(type = "comment")]
struct Comment {
    id: Uuid,
    #[property]
    body: String,
    /// A declared relationship: this comment replaces an older one. Stored + round-tripped.
    #[relationship(supercedes)]
    supersedes: Uuid,
}

/// The set of every entity type that can exist in the system. Deriving `Entity` generates the
/// `IsEntity` dispatch impl, the `Unmarshal` dispatch impl (driven by `entity_type`), and
/// `TryFrom<All>` for each inner type.
#[allow(dead_code)]
#[derive(Clone, Entity)]
enum All {
    Test(Test),
    AttrA(AttrA),
    Document(Document),
    Comment(Comment),
}

fn main() {
    demo_embedded();
    println!();
    demo_reference_list();
}

/// Existing single-attribute round-trip.
fn demo_embedded() {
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

    let original = serialize(&root);
    println!("=== embedded: serialized ({}) ===", original.len());
    for entry in &original {
        println!("{entry}");
    }

    let reconstructed = deserialize::<All>(&original).expect("deserialize failed");
    let new_root = reconstructed.last().expect("no entities reconstructed");

    println!("\n=== embedded: deserialized ===");
    match new_root {
        All::Test(t) => {
            println!("root = All::Test");
            println!("  id          = {}", t.id);
            println!("  test        = {}", t.test);
            println!("  value       = {}", t.value);
            println!("  a.id        = {}", t.a.id);
            println!("  a.something = {}", t.a.something);
        }
        _ => panic!("expected All::Test"),
    }

    let roundtrip = serialize(new_root);
    println!(
        "\n=== embedded: round-trip {} ===",
        if original == roundtrip {
            "OK"
        } else {
            "MISMATCH"
        }
    );
}

/// Reference-list round-trip: a Document with two Comments that back-reference its `comments`
/// collection node. Demonstrates that (a) comments are emitted as dangling entities with a
/// `PartOf` relationship, (b) a synthetic `__attribute_list` node is emitted, and (c) the
/// reconstructed Document returns the comments sorted by id.
fn demo_reference_list() {
    let old_comment = Uuid::now_v7();

    // Generated in this order, so by UUIDv7 monotonicity comment_b.id < comment_a.id. We insert
    // them reversed ([a, b]) to prove the list is sorted by id on the way back.
    let comment_b = Comment {
        id: Uuid::now_v7(),
        body: "second".to_string(),
        supersedes: Uuid::nil(),
    };
    let comment_a = Comment {
        id: Uuid::now_v7(),
        body: "first".to_string(),
        supersedes: old_comment,
    };
    let (id_a, id_b) = (comment_a.id, comment_b.id);
    assert!(id_b < id_a, "setup: comment_b must precede comment_a by id");

    let document = Document {
        id: Uuid::now_v7(),
        title: "Hello world".to_string(),
        comments: vec![comment_a, comment_b],
    };
    let root = All::Document(document);

    let original = serialize(&root);
    println!("=== reference-list: serialized ({}) ===", original.len());
    for entry in &original {
        println!("{entry}");
    }

    let reconstructed = deserialize::<All>(&original).expect("deserialize failed");
    let new_root = reconstructed.last().expect("no entities reconstructed");

    println!("\n=== reference-list: deserialized ===");
    match new_root {
        All::Document(d) => {
            println!("root = All::Document");
            println!("  title    = {}", d.title);
            println!("  comments ({}):", d.comments.len());
            for c in &d.comments {
                println!(
                    "    id={} body={:?} supersedes={}",
                    c.id, c.body, c.supersedes
                );
            }
            // Reconstructed in ascending id order even though inserted as [a, b] with id_b < id_a.
            assert_eq!(d.comments.len(), 2);
            assert_eq!(d.comments[0].id, id_b, "first comment must be the smaller id");
            assert_eq!(d.comments[1].id, id_a, "second comment must be the larger id");
            let mut sorted = d.comments.clone();
            sorted.sort_by_key(|c| c.id);
            assert_eq!(d.comments, sorted, "comments must be reconstructed in id order");
            // The superseding comment retains its declared relationship.
            assert!(
                d.comments
                    .iter()
                    .any(|c| c.supersedes == old_comment),
                "supercedes relationship must round-trip"
            );

            // Collection-node ids are UUID v7 (allocated per serialize), so byte-equality across
            // re-serialize does not hold. Verify semantic equivalence instead: re-deserializing the
            // re-serialized log yields the same comments (by id, body, supersedes).
            let roundtrip = serialize(new_root);
            let again = deserialize::<All>(&roundtrip).expect("re-deserialize failed");
            match again.last().expect("no entities re-reconstructed") {
                All::Document(d2) => {
                    assert_eq!(d.comments, d2.comments, "comments must be semantically stable");
                    println!(
                        "\n=== reference-list: round-trip semantic OK \
                         ({} records, {} comments unchanged)",
                        roundtrip.len(),
                        d2.comments.len()
                    );
                }
                _ => panic!("expected All::Document after re-deserialize"),
            }
        }
        _ => panic!("expected All::Document"),
    }
}
