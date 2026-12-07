//! Inkscape's own edits, addressed by node key the way Inkboard addressed
//! them, turned into Xmesh ops against the session.

use crate::bridge::{invalid, now_ms, root, Bridge};
use crate::names::expanded;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use xmesh::{IdNode, IdNodeKind, NodeId, Op};
use xtxp_mobile::session::Change;
use xtxp_mobile::tree::node_key;
use xtxp_mobile::XtxpError;

/// One edit made in Inkscape. Elements are named by key (`client:clock`).
/// Positions are given as "after this element" (`None` = first), so
/// children only Inkscape has, or only the shared document has, never shift
/// where an edit lands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum LocalOp {
    /// Sets an attribute, or removes it when `value` is `None`.
    Attr {
        node: String,
        name: String,
        value: Option<String>,
    },
    /// Inserts `xml` (one or more nodes) into `parent`.
    Insert {
        parent: String,
        after: Option<String>,
        xml: String,
    },
    Remove {
        node: String,
    },
    Move {
        node: String,
        parent: String,
        after: Option<String>,
    },
    /// Sets the text right after `after` in `parent` (inserting it if
    /// there is none there).
    Text {
        parent: String,
        after: Option<String>,
        value: String,
    },
}

pub fn parse_key(key: &str) -> Result<NodeId, XtxpError> {
    let (client, clock) = key
        .split_once(':')
        .ok_or_else(|| invalid(format!("bad node key {key:?}")))?;
    Ok(NodeId {
        client: client.parse().map_err(|_| invalid(format!("bad node key {key:?}")))?,
        clock: clock.parse().map_err(|_| invalid(format!("bad node key {key:?}")))?,
    })
}

/// The node's path from the root element and the node.
pub(crate) fn locate(fragment: &[IdNode], id: NodeId) -> Option<(Vec<u32>, &IdNode)> {
    fn walk<'a>(n: &'a IdNode, id: NodeId, path: &mut Vec<u32>) -> Option<&'a IdNode> {
        if n.id == id {
            return Some(n);
        }
        if let IdNodeKind::Element { children, .. } = &n.node {
            for (i, c) in children.iter().enumerate() {
                path.push(i as u32);
                if let Some(found) = walk(c, id, path) {
                    return Some(found);
                }
                path.pop();
            }
        }
        None
    }
    let mut path = Vec::new();
    let found = walk(root(fragment)?, id, &mut path)?;
    Some((path, found))
}

pub(crate) fn children(n: &IdNode) -> &[IdNode] {
    match &n.node {
        IdNodeKind::Element { children, .. } => children,
        IdNodeKind::Text(_) => &[],
    }
}

/// The child index right after the element `after` (0 when `None`).
fn index_after(parent: &IdNode, after: &Option<String>) -> Result<u32, XtxpError> {
    match after {
        None => Ok(0),
        Some(k) => {
            let id = parse_key(k)?;
            children(parent)
                .iter()
                .position(|c| c.id == id)
                .map(|i| i as u32 + 1)
                .ok_or_else(|| invalid(format!("{k} is not a child of the parent")))
        }
    }
}

fn find<'a>(tree: &'a [IdNode], key: &str) -> Result<(Vec<u32>, &'a IdNode), XtxpError> {
    locate(tree, parse_key(key)?).ok_or_else(|| invalid(format!("no node {key}")))
}

fn utf16_len(s: &str) -> u32 {
    s.encode_utf16().count() as u32
}

fn escape_text(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Element keys in a subtree, in document order.
pub(crate) fn element_keys(n: &IdNode, out: &mut Vec<String>) {
    if let IdNodeKind::Element { name, children, .. } = &n.node {
        if !xmesh::names::is_reserved(name) {
            out.push(node_key(n.id));
        }
        for c in children {
            element_keys(c, out);
        }
    }
}

/// The Xmesh ops for one local op against `tree`, and for an op that
/// creates nodes, the parent they appear in.
fn ops_for(
    tree: &[IdNode],
    op: &LocalOp,
) -> Result<(Vec<Op>, Option<NodeId>), XtxpError> {
    match op {
        LocalOp::Attr { node, name, value } => {
            let (path, _) = find(tree, node)?;
            let name = expanded(name).ok_or_else(|| invalid(format!("unknown prefix in {name}")))?;
            Ok((
                vec![match value {
                    Some(v) => Op::SetAttr {
                        path,
                        name,
                        value: v.clone(),
                    },
                    None => Op::RemoveAttr { path, name },
                }],
                None,
            ))
        }
        LocalOp::Insert { parent, after, xml } => {
            let (path, p) = find(tree, parent)?;
            let index = index_after(p, after)?;
            Ok((
                vec![Op::Insert {
                    parent: path,
                    index,
                    xml: xml.clone(),
                }],
                Some(p.id),
            ))
        }
        LocalOp::Remove { node } => {
            let (path, _) = find(tree, node)?;
            Ok((vec![Op::Remove { path }], None))
        }
        LocalOp::Move {
            node,
            parent,
            after,
        } => {
            let (path, _) = find(tree, node)?;
            let (new_parent, p) = find(tree, parent)?;
            let index = index_after(p, after)?;
            // A move is a delete and a copy (decision 20): the copy has new IDs.
            Ok((
                vec![Op::Move {
                    path,
                    new_parent,
                    index,
                }],
                Some(p.id),
            ))
        }
        LocalOp::Text {
            parent,
            after,
            value,
        } => {
            let (path, p) = find(tree, parent)?;
            let index = index_after(p, after)?;
            match children(p).get(index as usize).map(|c| &c.node) {
                Some(IdNodeKind::Text(old)) => {
                    if old == value {
                        return Ok((vec![], None));
                    }
                    let mut at = path.clone();
                    at.push(index);
                    let mut ops = vec![];
                    if !old.is_empty() {
                        ops.push(Op::DeleteText {
                            path: at.clone(),
                            offset: 0,
                            len: utf16_len(old),
                        });
                    }
                    if !value.is_empty() {
                        ops.push(Op::InsertText {
                            path: at,
                            offset: 0,
                            text: value.clone(),
                        });
                    }
                    Ok((ops, None))
                }
                _ => Ok((
                    vec![Op::Insert {
                        parent: path,
                        index,
                        xml: escape_text(value),
                    }],
                    Some(p.id),
                )),
            }
        }
    }
}

impl Bridge {
    /// Applies Inkscape's edits to the session as one pending change named
    /// `summary`, and returns the keys of the elements it created, in
    /// document order: an insert's, and a move's (a move is a delete and a
    /// copy, so the moved subtree gets new keys). A `live` edit (a drag in progress) isn't written to disk, and
    /// a run of live edits with one summary stays one pending change, ended
    /// by the gesture's final, non-live edit.
    pub fn apply_local(
        &self,
        ops: &[LocalOp],
        summary: &str,
        live: bool,
    ) -> Result<Vec<String>, XtxpError> {
        let mut s = self.lock();
        let mut shown = self.shown.lock().unwrap();
        let mut keys = Vec::new();
        let mut changed = false;
        for op in ops {
            let tree = s.doc().tree_with_ids();
            let (xops, creates_in) = ops_for(&tree, op)?;
            if xops.is_empty() {
                continue;
            }
            s.doc().edit(&xops).map_err(invalid)?;
            changed = true;
            let after = s.doc().tree_with_ids();
            let mut new_nodes = Vec::new();
            if let Some(parent) = creates_in {
                let mut old = HashSet::new();
                all_ids(&tree, &mut old);
                let (_, p) = locate(&after, parent).ok_or_else(|| invalid("parent vanished"))?;
                new_nodes = children(p).iter().filter(|c| !old.contains(&c.id)).cloned().collect();
                for c in &new_nodes {
                    element_keys(c, &mut keys);
                }
            }
            crate::patch::mirror(&mut shown, &after, op, &new_nodes)?;
        }
        if !changed {
            return Ok(keys);
        }
        let mut live_summary = self.live_summary.lock().unwrap();
        let continues = live_summary.as_deref() == Some(summary)
            && s.meta.pending.last().map(|c| c.summary.as_str()) == Some(summary);
        let change = Change {
            summary: summary.to_string(),
            at_ms: now_ms(),
        };
        if continues {
            *s.meta.pending.last_mut().unwrap() = change;
        } else {
            s.meta.pending.push(change);
        }
        *live_summary = live.then(|| summary.to_string());
        s.revision += 1;
        drop(live_summary);
        self.saved_later(&s, live)?;
        Ok(keys)
    }
}

fn all_ids(nodes: &[IdNode], out: &mut HashSet<NodeId>) {
    for n in nodes {
        out.insert(n.id);
        all_ids(children(n), out);
    }
}
