<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->
# inca-node

The retained virtual tree (`VirtualTree`) and the pure logic that goes with it: the data and attributes
of a node, its markup and the filters for typed and pasted text.

Everything here is plain data and functions. A caller builds a tree, mutates it and asks questions
of it.

```rust
use inca_node::VirtualTree;

let mut tree = VirtualTree::new();
let document = tree.create_node("#document")?;
let html = tree.create_node("html")?;
tree.set_document(document);
tree.append_child(document, html)?;
tree.set_attribute(html, "class", "note")?;

assert_eq!(tree.get(html).unwrap().parent(), Some(document));
```

## The tree

A node has a local name, attributes kept in insertion order, style props and child links. A node has
one parent: attaching it to a new parent detaches it from the old one. The tag `"#text"` makes a
text node.

A parentless node that is neither the document, held nor the content of a template is an orphan.
`VirtualTree::sweep` frees every orphan with its subtree, and a held node stays out of the sweep. A
node can also be destroyed on its own, and a subtree can be cloned.

A `template` element owns a content fragment. The fragment has no parent, and it goes with the
template.

Markup parses into the tree as the children of a context node. `VirtualTree::parse_html_with` calls
a hook for each `style` attribute as the parser creates its element, and the hook stores the
attribute and returns the warning lines. A node, or the children of a node, writes back as markup.

The tree answers the node relations and the text operations of the DOM: the ancestors and
siblings of a node, the position of one node against another, and the reading and editing of
text data. It also records the pointer and focus state that `:hover`, `:active`, `:focus` and
`:focus-within` match.

## Text filters

Filters for typed and pasted text drop control characters. In a one-line control a pasted line
break becomes one space, and a multi-line control keeps it as LF.

## Scope

A caller builds the tree through the calls
above and reads it back.
