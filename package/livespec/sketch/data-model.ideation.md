---
name: data model
type: ideation
---

# Data Modeling

Making the files specific to a boundary that is generally safe from contention. In other words, I think the entities
or persons that are going to be making the changes, are going to have a file assigned directly to them. That way
the synchronization from the different people into the remote synchronized service won't be writing over each other.

I want to make it such that each of the transactions are going to be line by line in a NDJSON file per person.
Each of the transactions will have a UUID7, so that it all can be reconstructed into a linear line of transactions
across all individuals. The application itself is responsible for trying its best to resolve merging issues.

I had this concept of a node being the scope of something that is updated in its entirety. Thus it is important for
each data model to be split up into smaller nodes such that it won't be a problem for multiple people to work on the
same thing. The only contention should come when two people are working on the same node. In this case, they should
be wary of that, as they will overwrite each others work.

## Lists

For conflict free appends to a list, each node will reference it's parent with an edge type, indicating the list that
it belongs to. The timestamp will always be the ordering. If there is another ordering that needs to be done, then
it will go by rank followed by timestamp. This will still have issues, thus conflicts will need to be resolved.

Instead of an edge type, there should just be a target node that belongs to a parent node (e.g. a document) that knows
it is a list and looks for all items that are linking back to it.

*Challenge*: it will be difficult to resolve ordering conflicts that are not timestamp based.

## Documents

Each document consists of named node attributes, each of which has its own identifier. This is so that the document
and its attributes can always be modified individually, allowing for a much better collaboration experience.

## Transactions

There can be a concept of transactions, that upon save will check for any modified files and verify that no conflicts
occur on the nodes that are being updated. This is a powerful mechanism to notify a user that their set of changes is
going to be impacted by another person's change and they should review it.

## So What

Entity has an id, a set of named pointers to other entities, and a set of properties, and metadata.

Metadata is automatically determined about the node (such as created, updated, type, etc.)

ID is a UUID7.

It is possible to "collect" relationships that are referencing an entity.

These are all referenced with a particular edge type.

### Doing Edges in this Paradigm

## Entity Transactions and History

- Each writer is going to have their own unique id (maybe employee id)
    - In this case, we assume in good faith that the user will keep to their own
- Each writer will have "saves" for the exact entity and its properties that are saved (first occurrence is a create)
- Save completely overwrites the values of that entity
- It "must not" change the pointer to the attributes that are created in reference to it, that is static.
    - Thus that means that the floating attributes must be written first, and then the id's can be referenced back in the primary aggregate root

## Relation to the Project Management Goal

The goal is to create a system that will allow for a much better way to share information and provide data to things
like automated systems, LLMs etc.

## Rust

Because I want this to be targeted towards Tauri and Rust applications, and it to include capabiltiies such as Tantivy
and other embedded databases.

