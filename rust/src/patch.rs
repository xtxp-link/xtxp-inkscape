//! Remote changes, handed to Inkscape as patches against what it shows.

use crate::bridge::{invalid, root, Bridge};
use crate::local::{children, parse_key, LocalOp};
use crate::names::{expanded, prefixed};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use xmesh::{IdNode, IdNodeKind, NodeId};
use xtxp_mobile::tree::{marked, node_key};
use xtxp_mobile::XtxpError;

/// One change for Inkscape to make. Elements are named by key.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Patch {
    /// Sets an attribute (prefixed name, as Inkscape writes it), or removes
    /// it when `value` is `None`.
    Attr {
        node: String,
        name: String,
        value: Option<String>,
    },
    /// The element's synced children are now exactly these, in this order.
    /// Children Inkscape has that the shared document doesn't (comments,
    /// `sodipodi:namedview`) aren't listed and stay where they are.
    Children { node: String, children: Vec<Child> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Child {
    /// An element Inkscape already has, wherever it is now.
    Keep { key: String },
    Text { value: String },
    /// A new element: canonical XML with every element marked.
    New { xml: String },
}

fn is_synced_element(n: &IdNode) -> bool {
    matches!(&n.node, IdNodeKind::Element { name, .. } if !xmesh::names::is_reserved(name))
}

fn index_by_id<'a>(n: &'a IdNode, out: &mut HashMap<NodeId, &'a IdNode>) {
    if is_synced_element(n) {
        out.insert(n.id, n);
        for c in children(n) {
            index_by_id(c, out);
        }
    }
}

/// The child list as Inkscape sees it, against `known` elements.
fn child_list(n: &IdNode, known: &HashMap<NodeId, &IdNode>) -> Vec<Child> {
    children(n)
        .iter()
        .filter_map(|c| match &c.node {
            IdNodeKind::Text(t) => Some(Child::Text { value: t.clone() }),
            IdNodeKind::Element { name, .. } if xmesh::names::is_reserved(name) => None,
            IdNodeKind::Element { .. } if known.contains_key(&c.id) => Some(Child::Keep {
                key: node_key(c.id),
            }),
            IdNodeKind::Element { .. } => Some(Child::New {
                xml: xmesh::canonical(&marked(std::slice::from_ref(c))),
            }),
        })
        .collect()
}

fn attrs(n: &IdNode) -> &[(String, String)] {
    match &n.node {
        IdNodeKind::Element { attrs, .. } => attrs,
        IdNodeKind::Text(_) => &[],
    }
}

/// What turns `prev` into `cur`, parents before children. Elements new in
/// `cur` arrive whole inside their parent's `Children` patch.
pub fn diff(prev: &[IdNode], cur: &[IdNode]) -> Vec<Patch> {
    let mut before = HashMap::new();
    if let Some(r) = root(prev) {
        index_by_id(r, &mut before);
    }
    let mut out = Vec::new();
    if let Some(r) = root(cur) {
        walk(r, &before, &mut out);
    }
    out
}

fn walk(n: &IdNode, before: &HashMap<NodeId, &IdNode>, out: &mut Vec<Patch>) {
    let Some(old) = before.get(&n.id) else {
        return; // new: its parent's Children patch carries it whole
    };
    let key = node_key(n.id);
    let (old_attrs, new_attrs) = (attrs(old), attrs(n));
    for (name, value) in new_attrs {
        if old_attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v) != Some(value) {
            if let Some(name) = prefixed(name) {
                out.push(Patch::Attr {
                    node: key.clone(),
                    name,
                    value: Some(value.clone()),
                });
            }
        }
    }
    for (name, _) in old_attrs {
        if !new_attrs.iter().any(|(k, _)| k == name) {
            if let Some(name) = prefixed(name) {
                out.push(Patch::Attr {
                    node: key.clone(),
                    name,
                    value: None,
                });
            }
        }
    }
    let now = child_list(n, before);
    if now != child_list(old, before) {
        out.push(Patch::Children {
            node: key,
            children: now,
        });
    }
    for c in children(n) {
        if is_synced_element(c) {
            walk(c, before, out);
        }
    }
}

fn element_mut<'a>(tree: &'a mut [IdNode], id: NodeId) -> Option<&'a mut IdNode> {
    fn walk(n: &mut IdNode, id: NodeId) -> Option<&mut IdNode> {
        if n.id == id {
            return Some(n);
        }
        if let IdNodeKind::Element { children, .. } = &mut n.node {
            for c in children.iter_mut() {
                if let Some(f) = walk(c, id) {
                    return Some(f);
                }
            }
        }
        None
    }
    tree.iter_mut().find_map(|n| walk(n, id))
}

fn children_mut(n: &mut IdNode) -> Option<&mut Vec<IdNode>> {
    match &mut n.node {
        IdNodeKind::Element { children, .. } => Some(children),
        IdNodeKind::Text(_) => None,
    }
}

fn take(tree: &mut [IdNode], id: NodeId) -> Option<IdNode> {
    fn walk(n: &mut IdNode, id: NodeId) -> Option<IdNode> {
        let kids = children_mut(n)?;
        if let Some(i) = kids.iter().position(|c| c.id == id) {
            return Some(kids.remove(i));
        }
        kids.iter_mut().find_map(|c| walk(c, id))
    }
    tree.iter_mut().find_map(|n| walk(n, id))
}

fn position_after(kids: &[IdNode], after: &Option<String>) -> Option<usize> {
    match after {
        None => Some(0),
        Some(k) => {
            let id = parse_key(k).ok()?;
            kids.iter().position(|c| c.id == id).map(|i| i + 1)
        }
    }
}

/// Makes `shown` reflect a local op just applied (`after` is the session
/// tree after it, `new_nodes` what an insert created), so Inkscape's own edits never come back as patches while
/// remote changes still do. Nodes `shown` no longer has are skipped: a
/// remote change removed them and its patch is on the way.
pub(crate) fn mirror(
    shown: &mut Vec<IdNode>,
    _after: &[IdNode],
    op: &LocalOp,
    new_nodes: &[IdNode],
) -> Result<(), XtxpError> {
    match op {
        LocalOp::Attr { node, name, value } => {
            let id = parse_key(node)?;
            let name = expanded(name).ok_or_else(|| invalid("unknown prefix"))?;
            if let Some(IdNode {
                node: IdNodeKind::Element { attrs, .. },
                ..
            }) = element_mut(shown, id)
            {
                attrs.retain(|(k, _)| *k != name);
                if let Some(v) = value {
                    attrs.push((name, v.clone()));
                    attrs.sort();
                }
            }
        }
        LocalOp::Remove { node } => {
            take(shown, parse_key(node)?);
        }
        LocalOp::Insert { parent, after: a, .. } | LocalOp::Text { parent, after: a, .. } => {
            let Some(p) = element_mut(shown, parse_key(parent)?) else {
                return Ok(());
            };
            let kids = children_mut(p).unwrap();
            let at = position_after(kids, a).unwrap_or(kids.len());
            match (op, kids.get_mut(at)) {
                // Text replaced in place: shown keeps its node, with the new value.
                (LocalOp::Text { value, .. }, Some(IdNode { node: IdNodeKind::Text(t), .. }))
                    if new_nodes.is_empty() =>
                {
                    *t = value.clone()
                }
                _ => {
                    for (i, c) in new_nodes.iter().enumerate() {
                        kids.insert(at + i, c.clone());
                    }
                }
            }
        }
        LocalOp::Move {
            node,
            parent,
            after: a,
        } => {
            take(shown, parse_key(node)?);
            if let Some(p) = element_mut(shown, parse_key(parent)?) {
                let kids = children_mut(p).unwrap();
                let at = position_after(kids, a).unwrap_or(kids.len());
                for (i, c) in new_nodes.iter().enumerate() {
                    kids.insert(at + i, c.clone());
                }
            }
        }
    }
    Ok(())
}

impl Bridge {
    /// What changed remotely since Inkscape last looked; afterwards Inkscape
    /// is taken to show the session as it is now.
    pub fn take_patches(&self) -> Vec<Patch> {
        let s = self.lock();
        let cur = s.doc().tree_with_ids();
        let mut shown = self.shown.lock().unwrap();
        let patches = diff(&shown, &cur);
        *shown = cur;
        patches
    }
}
