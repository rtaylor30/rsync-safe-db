---
spec: !DataObject
    name: entity
    attributes:
    -
        name: id
        type: uuid7
    -
        name: attributes
        type: entity[]
    -
        name: properties
        type: Map[String, Any]
---


