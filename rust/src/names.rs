//! Attribute names as Inkscape writes them (`inkscape:label`) and as Xmesh
//! keeps them (`{uri}label`).

use xmesh::names::{expand, split, FIXED_PREFIXES};

/// `inkscape:label` → `{http://www.inkscape.org/namespaces/inkscape}label`;
/// unprefixed names stay as they are. `None` for an unknown prefix.
pub fn expanded(name: &str) -> Option<String> {
    if name.starts_with('{') {
        return Some(name.to_string());
    }
    match name.split_once(':') {
        None => Some(name.to_string()),
        Some((prefix, local)) => FIXED_PREFIXES
            .iter()
            .find(|(p, _)| *p == prefix)
            .map(|(_, uri)| expand(Some(uri), local)),
    }
}

/// The reverse of [`expanded`]: `None` for a namespace Inkscape has no
/// fixed prefix for.
pub fn prefixed(expanded: &str) -> Option<String> {
    match split(expanded) {
        (None, local) => Some(local.to_string()),
        (Some(uri), local) => FIXED_PREFIXES
            .iter()
            .find(|(_, u)| *u == uri)
            .map(|(p, _)| format!("{p}:{local}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let e = expanded("inkscape:label").unwrap();
        assert_eq!(e, "{http://www.inkscape.org/namespaces/inkscape}label");
        assert_eq!(prefixed(&e).unwrap(), "inkscape:label");
        assert_eq!(expanded("d").unwrap(), "d");
        assert_eq!(prefixed("d").unwrap(), "d");
        assert!(expanded("foo:bar").is_none());
    }
}
