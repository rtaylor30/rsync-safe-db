# Remote Synchronization Safe Database

A **rsync-safe, append-friendly entity database**. Define entities as plain structs,
serialize an entity tree to a flat, dependency-ordered list of JSON objects (children
before parents), and sync that list incrementally with tools like `rsync` — appending new
records never disturbs existing ones, and every record is self-contained.

> ⚠️ **Pre-alpha.** This project is heavily under construction and active experimentation.
> APIs, data formats, and semantics are all subject to breaking change without notice. Do
> not rely on this for anything real yet.

## Purpose

Most databases assume a single coordinating server: writes mutate in-place state, and
replication requires a live connection or a conflict-resolving sync protocol. This project
targets a different shape of system — one where state is exchanged as **files** and merged
with **plain file-copy tools** (rsync, rclone, a shared folder, a tarball over email).

To make that work, the database is serialized to an **append-friendly, dependency-ordered
log** of self-describing JSON records:

- **Post-order**: every child entity is serialized before its parent, so all dependencies
  appear before anything that references them. A consumer can reconstruct the tree in a
  single forward pass.
- **Append-friendly**: adding a new entity (a new comment, a revised document) means
  appending records to the end of the log; existing records are untouched. rsync sees only
  the new bytes.
- **rsync-safe**: because records are independent JSON objects in a stable order, an
  incremental rsync transfers only the records that changed or were added — no rewrite of
  the whole file, no fragile binary diffs.
- **Reference-based relationships**: entities can link to each other by id rather than
  nesting, so large or shared subgraphs are stored once and pointed at, keeping the log
  deduplicated and diff-friendly.

## Packages

This repository is multi-language by design (the same log format is intended to be
readable/writable from several runtimes). Today only the Rust package is implemented.

| Package | Status |
| --- | --- |
| [`package/rust`](package/rust) | Reference implementation (this is where the format is being designed) |
| [`package/livespec`](package/livespec) | Specification sketches (experimental) |
| [`package/python`](package/python) | Planned |
| [`package/typescript`](package/typescript) | Planned |

## How the Rust package works

### Entities and the derive macro

Entities are plain structs that derive [`Entity`](package/rust/src/lib.rs). The derive walks
the struct's fields and routes each one by a helper attribute:

| Attribute | Meaning |
| --- | --- |
| `#[id]` (or a field named `id`) | The entity's UUID identifier |
| `#[property]` | Serialized data (any `serde` value). A `Vec<T>` here is **embedded** inline as one property. |
| `#[attribute]` on `field: T` | An **embedded** single child entity (`T: IsEntity`), serialized before the parent |
| `#[attribute]` on `field: Vec<T>` | A **reference-list** attribute (`T: IsEntity`): members are stored *by reference* |
| `#[relationship(parent)]` / `#[relationship(supercedes)]` | A declared relationship to another entity by id (field type `Uuid`) |

A registry enum (one variant per entity type) derives `Entity` too; the derive generates the
dispatching `IsEntity` impl, the `Unmarshal` impl (driven by the record's `type`
discriminator), and `TryFrom<Enum>` downcasts for each variant. No user-supplied factory is
needed for deserialization.

```rust
use rsync_safe_db::{deserialize, serialize, Entity};
use uuid::Uuid;

#[derive(Clone, Entity)]
#[entity(type = "document")]
struct Document {
    id: Uuid,
    #[property] title: String,
    /// A reference-list attribute: comments are stored by reference, not embedded.
    #[attribute] comments: Vec<Comment>,
}

#[derive(Clone, Entity)]
#[entity(type = "comment")]
struct Comment {
    id: Uuid,
    #[property] body: String,
    /// This comment replaces an older one (stored + round-tripped).
    #[relationship(supercedes)] supersedes: Uuid,
}

/// The set of every entity type in the system. Deriving `Entity` generates the dispatch.
#[derive(Clone, Entity)]
enum All { Document(Document), Comment(Comment) }
```

### Serialization

`serialize(&entity)` walks the tree post-order and emits one JSON object per entity:

```json
{"type":"comment","id":"…","properties":{"body":"first"},"attributes":{},
 "relationships":[{"kind":"supercedes","target":"…"},{"kind":"part_of","target":"…"}]}
{"type":"__attribute_list","id":"…","properties":{},"attributes":{},"relationships":[]}
{"type":"document","id":"…","properties":{"title":"Hello"},
 "attributes":{"comments":"…"},"relationships":[]}
```

- **Embedded single attributes** (`#[attribute] field: T`) are serialized as children and
  referenced from the parent's `attributes` map by id.
- **Reference-list attributes** (`#[attribute] field: Vec<T>`) are serialized *by reference*:
  each member becomes its own dangling record carrying a `part_of` relationship to a
  per-attribute **collection node** (a synthetic `__attribute_list` record with just an id),
  and the parent's `attributes` map points at that node. This is what lets a document have a
  `comments` list without embedding every comment inline — comments can also be appended
  independently over time.
- **Members are emitted sorted by id**, so the output is deterministic given the same set of
  members.

### Deserialization

`deserialize::<All>(&entries)` parses each entry into a `Record`, builds a reverse index of
`part_of` relationships (collection-node id → member ids), resolves child references by id,
and dispatches on `record.type` to reconstruct the correct entity. Reference-list fields are
repopulated as `Vec<T>`, **sorted by id**. Synthetic `__attribute_list` records are skipped
during dispatch (they have no enum variant) but their id is used as the `part_of` target.

### Relationships

Relationships are a typed enum, not a string map:

- **`Parent`** — the entity's parent is the target.
- **`PartOf`** — the entity is a member of the target attribute-list collection node. This is
  the structural link that binds reference-list members to their list; it is injected
  automatically by `serialize` and resolved by `deserialize` (not declared manually).
- **`Supercedes`** — the entity is meant to replace the target entity. Currently stored and
  round-tripped only; resolution of the replacement is left to the caller (deliberately
  conservative for now).

### A note on collection-node ids

Each reference-list attribute gets a collection node whose id is a **UUIDv7**, allocated when
the node is emitted. Because v7 ids are not derived from the parent, re-serializing the same
in-memory document mints a *new* collection-node id (and new `part_of` targets). This is fine
for the intended **append-only** usage — the node is written once and never regenerated — but
it means re-serializing from memory is not byte-stable for reference lists. Storing the node
id on the parent (assigned once, persisted) is the path to full re-serialize stability; this
is still being designed.

## Status

Pre-alpha. The on-disk log format, the derive-macro ergonomics, and the relationship model
are all in flight. See the Rust package for the current shape of things; expect churn.
