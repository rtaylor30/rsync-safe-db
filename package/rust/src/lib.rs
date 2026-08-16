//! A rsync-safe, append-friendly entity database.
//!
//! Define entities with `#[derive(Entity)]`, mark their fields, and serialize the whole tree to
//! a flat, dependency-ordered list of JSON objects (children before parents) suitable for
//! incremental syncing with tools like rsync.
//!
//! ```ignore
//! use rsync_safe_db::{Entity, serialize};
//! use uuid::Uuid;
//!
//! #[derive(Entity)]
//! #[entity(type = "test")]
//! struct Test {
//!     id: Uuid,
//!     #[property] test: String,
//!     #[property] value: String,
//!     #[attribute] a: AttrA,
//! }
//!
//! #[derive(Entity)]
//! #[entity(type = "attr_a")]
//! struct AttrA {
//!     id: Uuid,
//!     #[property] something: String,
//! }
//!
//! // Owned sum type of every entity in the system. Deriving `Entity` generates a
//! // dispatching impl, so `All` can be used wherever an `IsEntity` is expected.
//! #[derive(Entity)]
//! enum All { Test(Test), AttrA(AttrA) }
//! ```
//!
//! `#[attribute]` fields may be any type that implements `IsEntity` — a concrete entity
//! (as above) or, if you need a heterogeneous child, `Box<All>` (add `impl IsEntity for
//! Box<T>` to break recursive size cycles).

pub mod deserialize;
mod entity;
mod record;
pub mod serialize;
mod unmarshal;

pub use deserialize::deserialize;
pub use entity::{IsEntity, ListAttribute, Relationship};
pub use record::Record;
pub use rsync_safe_db_macros::Entity;
pub use serialize::{collection_id, serialize};
pub use unmarshal::Unmarshal;

/// The reserved entity-type discriminator for reference-list collection-node records.
///
/// When an entity declares a `#[attribute] field: Vec<T>`, [`serialize`] emits a synthetic record
/// with this type for the attribute's collection node. [`deserialize`] skips these records during
/// enum dispatch (they have no concrete variant) but uses their id as the `PartOf` target to
/// resolve list members.
pub const ATTRIBUTE_LIST_TYPE: &str = "__attribute_list";

pub use serde_json;
pub use uuid;
