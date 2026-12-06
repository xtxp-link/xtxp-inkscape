//! The Inkscape muppet end to end, with xtxp-wire's in-process y-sweet.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use xtxp_inkscape_core::{Bridge, Child, LocalOp, Patch, XtxpError};
use xtxp_mobile::address::Address;
use xtxp_mobile::session::DEFAULT_REMOTE;
use xtxp_mobile::sync::Link;
use xtxp_wire::fake_host::{ConnId, FakeHost};

const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" viewBox="0 0 120 80"><g id="sky" inkscape:label="Sky"><circle id="sun" cx="95" cy="18" r="10"/></g><g id="ground"><rect id="field" x="0" y="55" width="120" height="25"/>grass<rect id="house" x="20" y="35" width="30" height="20"/></g><text id="title" x="60" y="76">xtxp</text></svg>"##;

#[derive(Clone, Default)]
struct Host(Arc<Mutex<(Option<FakeHost>, HashMap<ConnId, VecDeque<Vec<u8>>>)>>);

impl Host {
    fn new() -> Host {
        let h = Host::default();
        h.0.lock().unwrap().0 = Some(FakeHost::new());
        h
    }
    fn canonical(&self) -> String {
        self.0.lock().unwrap().0.as_ref().unwrap().doc().canonical()
    }
    fn link(&self) -> Box<dyn Link> {
        let mut g = self.0.lock().unwrap();
        let (conn, frames) = g.0.as_mut().unwrap().connect();
        g.1.insert(conn, frames.into());
        Box::new(HostLink { host: self.clone(), conn })
    }
}

struct HostLink {
    host: Host,
    conn: ConnId,
}

impl Link for HostLink {
    fn send(&mut self, frame: Vec<u8>) -> Result<(), String> {
        let mut g = self.host.0.lock().unwrap();
        let out = g.0.as_mut().unwrap().receive(self.conn, &frame);
        for (to, f) in out {
            g.1.entry(to).or_default().push_back(f);
        }
        Ok(())
    }
    fn recv(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        let f = self.host.0.lock().unwrap().1.get_mut(&self.conn).and_then(|q| q.pop_front());
        if f.is_none() {
            std::thread::sleep(wait.min(Duration::from_millis(2)));
        }
        Ok(f)
    }
    fn close(&mut self) {
        let mut g = self.host.0.lock().unwrap();
        g.0.as_mut().unwrap().disconnect(self.conn);
        g.1.remove(&self.conn);
    }
}

fn open() -> (tempfile::TempDir, Bridge) {
    let dir = tempfile::tempdir().unwrap();
    let b = Bridge::open(dir.path(), DEFAULT_REMOTE).unwrap();
    (dir, b)
}

fn seeded() -> (tempfile::TempDir, Bridge) {
    let (d, b) = open();
    b.seed(SVG).unwrap();
    b.snapshot();
    (d, b)
}

/// The key of the element with `id="{id}"` in a snapshot.
fn key(snapshot: &str, id: &str) -> String {
    let at = snapshot.find(&format!("id=\"{id}\"")).unwrap_or_else(|| panic!("no #{id}"));
    let start = snapshot[..at].rfind('<').unwrap();
    let end = at + snapshot[at..].find('>').unwrap();
    let tag = &snapshot[start..end];
    let k = tag.find("data-xtxp-node=\"").unwrap() + 16;
    tag[k..k + tag[k..].find('"').unwrap()].to_string()
}

fn k(b: &Bridge, id: &str) -> String {
    let s = b.snapshot();
    key(&s, id)
}

fn merge(b: &Bridge, host: &Host) {
    b.merge_now_with(&mut |_a: &Address| Ok(host.link())).unwrap();
}

fn attr(node: &str, name: &str, value: Option<&str>) -> LocalOp {
    LocalOp::Attr {
        node: node.into(),
        name: name.into(),
        value: value.map(Into::into),
    }
}

fn wait_for(what: &str, cond: impl Fn() -> bool) {
    let t = Instant::now();
    while !cond() {
        assert!(t.elapsed() < Duration::from_secs(10), "timed out: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn snapshot_of_seeded_session_marks_elements() {
    let (_d, b) = seeded();
    let s = b.snapshot();
    assert!(s.contains("id=\"sun\""), "{s}");
    assert!(s.contains("data-xtxp-node=\""), "{s}");
}

#[test]
fn reopen_keeps_state() {
    let (d, b) = seeded();
    b.apply_local(&[attr(&k(&b, "sun"), "r", Some("12"))], "Sun", false).unwrap();
    b.flush().unwrap();
    let before = b.snapshot();
    drop(b);
    let again = Bridge::open(d.path(), DEFAULT_REMOTE).unwrap();
    assert_eq!(again.snapshot().replace(char::is_numeric, ""), before.replace(char::is_numeric, ""));
    assert!(again.snapshot().contains("r=\"12\""));
}

#[test]
fn attr_sets_and_removes() {
    let (_d, b) = seeded();
    let sun = k(&b, "sun");
    b.apply_local(&[attr(&sun, "fill", Some("#f5b700")), attr(&sun, "inkscape:label", Some("Sun"))], "Sun", false)
        .unwrap();
    let s = b.snapshot();
    assert!(s.contains("fill=\"#f5b700\"") && s.contains("inkscape:label=\"Sun\""), "{s}");
    b.apply_local(&[attr(&sun, "fill", None)], "Sun", false).unwrap();
    assert!(!b.snapshot().contains("#f5b700"));
}

#[test]
fn insert_returns_new_keys_in_order() {
    let (_d, b) = seeded();
    let sky = k(&b, "sky");
    let keys = b
        .apply_local(
            &[LocalOp::Insert {
                parent: sky.clone(),
                after: Some(k(&b, "sun")),
                xml: r#"<g id="cloud"><ellipse id="puff"/></g>"#.into(),
            }],
            "Add cloud",
            false,
        )
        .unwrap();
    let s = b.snapshot();
    assert_eq!(keys, vec![key(&s, "cloud"), key(&s, "puff")]);
    assert!(s.find("id=\"sun\"").unwrap() < s.find("id=\"cloud\"").unwrap());
}

#[test]
fn move_between_groups() {
    let (_d, b) = seeded();
    let (house, sky, sun) = (k(&b, "house"), k(&b, "sky"), k(&b, "sun"));
    let keys = b
        .apply_local(&[LocalOp::Move { node: house.clone(), parent: sky, after: Some(sun) }], "Move", false)
        .unwrap();
    let s = b.snapshot();
    assert_eq!(keys, vec![key(&s, "house")], "a move is a copy with a new key");
    assert_ne!(keys[0], house);
    let sky_at = s.find("id=\"sky\"").unwrap();
    let ground_at = s.find("id=\"ground\"").unwrap();
    let house_at = s.find("id=\"house\"").unwrap();
    assert!(sky_at < house_at && house_at < ground_at, "{s}");
}

#[test]
fn text_replaces_content() {
    let (_d, b) = seeded();
    let title = k(&b, "title");
    b.apply_local(&[LocalOp::Text { parent: title, after: None, value: "hello".into() }], "Title", false)
        .unwrap();
    assert!(b.snapshot().contains(">hello</text>"));
}

#[test]
fn resolve_skips_unsynced_siblings() {
    // "grass" text sits between field and house: an insert after house must
    // land after house, not one place early.
    let (_d, b) = seeded();
    b.apply_local(
        &[LocalOp::Insert {
            parent: k(&b, "ground"),
            after: Some(k(&b, "house")),
            xml: r#"<rect id="shed"/>"#.into(),
        }],
        "Shed",
        false,
    )
    .unwrap();
    let s = b.snapshot();
    assert!(s.find("id=\"house\"").unwrap() < s.find("id=\"shed\"").unwrap(), "{s}");
    assert!(s.find("grass").unwrap() < s.find("id=\"house\"").unwrap(), "{s}");
}

#[test]
fn live_drag_is_one_pending_change() {
    let (_d, b) = seeded();
    let sun = k(&b, "sun");
    for i in 0..30 {
        b.apply_local(&[attr(&sun, "transform", Some(&format!("translate({i} 0)")))], "Moved sun", true)
            .unwrap();
    }
    b.apply_local(&[attr(&sun, "transform", Some("translate(30 0)"))], "Moved sun", false).unwrap();
    assert_eq!(b.status().pending, vec!["Moved sun".to_string()]);
    b.apply_local(&[attr(&sun, "r", Some("3"))], "Moved sun", false).unwrap();
    assert_eq!(b.status().pending.len(), 2, "a new gesture is a new change");
}

#[test]
fn live_ops_do_not_write_state() {
    let (d, b) = seeded();
    b.flush().unwrap();
    let state = d.path().join("state.ydoc");
    let before = std::fs::read(&state).unwrap();
    let sun = k(&b, "sun");
    for i in 0..10 {
        b.apply_local(&[attr(&sun, "cx", Some(&i.to_string()))], "Drag", true).unwrap();
    }
    assert_eq!(std::fs::read(&state).unwrap(), before);
    b.flush_if_dirty().unwrap();
    assert_ne!(std::fs::read(&state).unwrap(), before);
}

fn pair() -> (Host, (tempfile::TempDir, Bridge), (tempfile::TempDir, Bridge)) {
    let host = Host::new();
    let a = seeded();
    merge(&a.1, &host);
    let b = open();
    merge(&b.1, &host);
    b.1.snapshot();
    (host, a, b)
}

#[test]
fn no_change_no_patches() {
    let (_h, _a, (_d, b)) = pair();
    assert_eq!(b.take_patches(), vec![]);
}

#[test]
fn attr_change() {
    let (host, (_da, a), (_db, b)) = pair();
    a.apply_local(&[attr(&k(&a, "sun"), "r", Some("4"))], "Sun", false).unwrap();
    merge(&a, &host);
    merge(&b, &host);
    assert_eq!(
        b.take_patches(),
        vec![Patch::Attr { node: k(&a, "sun"), name: "r".into(), value: Some("4".into()) }]
    );
    assert_eq!(b.take_patches(), vec![], "taken once");
}

#[test]
fn new_element_is_child_new() {
    let (host, (_da, a), (_db, b)) = pair();
    a.apply_local(
        &[LocalOp::Insert { parent: k(&a, "sky"), after: None, xml: r#"<rect id="kite"/>"#.into() }],
        "Kite",
        false,
    )
    .unwrap();
    merge(&a, &host);
    merge(&b, &host);
    let p = b.take_patches();
    let Patch::Children { node, children } = &p[0] else { panic!("{p:?}") };
    assert_eq!(*node, k(&a, "sky"));
    match &children[0] {
        Child::New { xml } => assert!(xml.contains("id=\"kite\"") && xml.contains("data-xtxp-node"), "{xml}"),
        c => panic!("{c:?}"),
    }
    assert_eq!(children[1], Child::Keep { key: k(&a, "sun") });
}

#[test]
fn removed_element_absent_from_children() {
    let (host, (_da, a), (_db, b)) = pair();
    let field = k(&a, "field");
    a.apply_local(&[LocalOp::Remove { node: field.clone() }], "Remove", false).unwrap();
    merge(&a, &host);
    merge(&b, &host);
    let p = b.take_patches();
    let Patch::Children { children, .. } = &p[0] else { panic!("{p:?}") };
    assert!(!children.contains(&Child::Keep { key: field }));
    assert!(children.contains(&Child::Text { value: "grass".into() }));
}

#[test]
fn move_shows_keep_in_new_parent() {
    let (host, (_da, a), (_db, b)) = pair();
    let house = k(&a, "house");
    a.apply_local(&[LocalOp::Move { node: house.clone(), parent: k(&a, "sky"), after: None }], "Move", false)
        .unwrap();
    merge(&a, &host);
    merge(&b, &host);
    let p = b.take_patches();
    let sky = p
        .iter()
        .find_map(|p| match p {
            Patch::Children { node, children } if *node == k(&a, "sky") => Some(children.clone()),
            _ => None,
        })
        .expect("sky children");
    // A move is a delete and a copy (decision 20): it arrives as a new element.
    match &sky[0] {
        Child::New { xml } => assert!(xml.contains("id=\"house\""), "{xml}"),
        c => panic!("{c:?}"),
    }
    assert!(!sky.contains(&Child::Keep { key: house }));
}

#[test]
fn local_edit_not_echoed() {
    let (_d, b) = seeded();
    let sky = k(&b, "sky");
    b.apply_local(&[attr(&k(&b, "sun"), "r", Some("1"))], "Sun", false).unwrap();
    b.apply_local(
        &[LocalOp::Insert { parent: sky.clone(), after: None, xml: r#"<rect id="kite"/>"#.into() }],
        "Kite",
        false,
    )
    .unwrap();
    b.apply_local(&[LocalOp::Text { parent: k(&b, "title"), after: None, value: "x".into() }], "T", false)
        .unwrap();
    assert_eq!(b.take_patches(), vec![]);
}

#[test]
fn remote_change_kept_across_local_edit() {
    // A remote edit merged but not yet taken must still arrive after a
    // local edit elsewhere.
    let (host, (_da, a), (_db, b)) = pair();
    a.apply_local(&[attr(&k(&a, "sun"), "r", Some("4"))], "Sun", false).unwrap();
    merge(&a, &host);
    merge(&b, &host);
    b.apply_local(&[attr(&k(&a, "house"), "x", Some("1"))], "House", false).unwrap();
    assert_eq!(
        b.take_patches(),
        vec![Patch::Attr { node: k(&a, "sun"), name: "r".into(), value: Some("4".into()) }]
    );
}

#[test]
fn queued_remote_attr_does_not_clobber_local() {
    let (host, (_da, a), (_db, b)) = pair();
    let sun = k(&a, "sun");
    a.apply_local(&[attr(&sun, "transform", Some("translate(9 9)"))], "Remote", false).unwrap();
    merge(&a, &host);
    merge(&b, &host);
    b.apply_local(&[attr(&sun, "transform", Some("translate(1 1)"))], "Drag", true).unwrap();
    assert!(b
        .take_patches()
        .iter()
        .all(|p| !matches!(p, Patch::Attr { name, .. } if name == "transform")));
}

fn follow(b: &Bridge, host: &Host, changes: &Arc<AtomicUsize>) {
    let (h, c) = (host.clone(), changes.clone());
    b.start_follow_with(
        Box::new(move |_a: &Address| Ok(h.link())),
        Box::new(move || {
            c.fetch_add(1, Ordering::SeqCst);
        }),
    );
}

#[test]
fn two_bridges_see_each_others_edits() {
    let (host, (_da, a), (_db, b)) = pair();
    let (ca, cb) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    follow(&a, &host, &ca);
    follow(&b, &host, &cb);
    wait_for("both connected", || a.status().connected && b.status().connected);
    let sun = k(&a, "sun");
    a.apply_local(&[attr(&sun, "r", Some("7"))], "Sun", true).unwrap();
    wait_for("b hears a", || cb.load(Ordering::SeqCst) > 0 && b.snapshot().contains("r=\"7\""));
    b.apply_local(&[attr(&sun, "cx", Some("1"))], "Sun", false).unwrap();
    wait_for("a hears b", || a.snapshot().contains("cx=\"1\""));
    wait_for("pending cleared", || a.status().pending.is_empty() && b.status().pending.is_empty());
    a.stop_follow();
    b.stop_follow();
}

#[test]
fn paused_bridge_sends_nothing_until_merge() {
    let (host, (_da, a), (_db, _b)) = pair();
    a.set_paused(true).unwrap();
    let c = Arc::new(AtomicUsize::new(0));
    follow(&a, &host, &c);
    a.apply_local(&[attr(&k(&a, "sun"), "r", Some("5"))], "Sun", false).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(!host.canonical().contains("r=\"5\""));
    assert!(!a.status().connected);
    assert_eq!(a.status().pending, vec!["Sun".to_string()]);
    merge(&a, &host);
    assert!(host.canonical().contains("r=\"5\""));
    a.stop_follow();
}

#[test]
fn follow_reconnects_after_drop() {
    let (host, (_da, a), _b) = pair();
    let tries = Arc::new(AtomicUsize::new(0));
    let (h, t) = (host.clone(), tries.clone());
    a.apply_local(&[attr(&k(&a, "sun"), "r", Some("6"))], "Sun", false).unwrap();
    a.start_follow_with(
        Box::new(move |_a: &Address| {
            if t.fetch_add(1, Ordering::SeqCst) == 0 {
                Err(XtxpError::Network { msg: "offline".into() })
            } else {
                Ok(h.link())
            }
        }),
        Box::new(|| {}),
    );
    wait_for("error recorded", || a.status().remotes[0].last_error.is_some() || a.status().connected);
    wait_for("reconnected", || a.status().connected);
    wait_for("edit delivered", || host.canonical().contains("r=\"6\""));
    assert!(tries.load(Ordering::SeqCst) >= 2);
    a.stop_follow();
}

#[test]
fn empty_session_filled_by_merge_now() {
    let host = Host::new();
    let (_da, a) = seeded();
    merge(&a, &host);
    let (_db, b) = open();
    assert!(b.is_empty());
    merge(&b, &host);
    assert!(!b.is_empty());
    assert!(b.snapshot().contains("id=\"sun\""));
}
