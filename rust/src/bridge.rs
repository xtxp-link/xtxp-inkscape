//! One open XTXP document: the Android app's session, plus what Inkscape
//! currently shows of it.

use crate::live::Follow;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use xmesh::{IdNode, IdNodeKind};
use xtxp_mobile::session::Session;
use xtxp_mobile::tree;
use xtxp_mobile::XtxpError;

/// Same files the Android session writes.
const STATE: &str = "state.ydoc";
const META: &str = "meta.json";

/// A non-live edit is written to disk at most this often; `flush` writes the rest.
pub const SAVE_EVERY: Duration = Duration::from_secs(2);

pub struct Bridge {
    pub(crate) dir: PathBuf,
    pub(crate) session: Arc<Mutex<Session>>,
    /// The tree as Inkscape has it: the last snapshot or patches handed out,
    /// with Inkscape's own edits applied.
    pub(crate) shown: Mutex<Vec<IdNode>>,
    /// The summary of the live gesture whose pending change is last in the list.
    pub(crate) live_summary: Mutex<Option<String>>,
    pub(crate) dirty: AtomicBool,
    pub(crate) last_save: Mutex<Instant>,
    pub(crate) follow: Mutex<Option<Follow>>,
    pub(crate) connected: Arc<AtomicBool>,
}

pub(crate) fn invalid(msg: impl ToString) -> XtxpError {
    XtxpError::Invalid { msg: msg.to_string() }
}

pub(crate) fn store(msg: impl ToString) -> XtxpError {
    XtxpError::Store { msg: msg.to_string() }
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// A fresh client ID per open (decision 19), as the Android app does.
pub(crate) fn fresh_client_id() -> u64 {
    use rand::Rng;
    // Xmesh client IDs must fit in 32 bits.
    rand::thread_rng().gen_range(1..(1u64 << 32))
}

/// The root element of a document fragment.
pub(crate) fn root(fragment: &[IdNode]) -> Option<&IdNode> {
    fragment.iter().find(|n| match &n.node {
        IdNodeKind::Element { name, .. } => !xmesh::names::is_reserved(name),
        IdNodeKind::Text(_) => false,
    })
}

impl Bridge {
    /// Opens the session kept in `dir`. A new session gets `address` as its
    /// only remote; an existing one keeps its remotes.
    pub fn open(dir: &Path, address: &str) -> Result<Bridge, XtxpError> {
        let is_new = !dir.join(META).exists();
        let mut session = Session::open(dir, fresh_client_id())?;
        if is_new {
            session.meta.remotes.clear();
            session.add_remote(address)?;
        }
        Ok(Bridge {
            dir: dir.to_path_buf(),
            session: Arc::new(Mutex::new(session)),
            shown: Mutex::new(Vec::new()),
            live_summary: Mutex::new(None),
            dirty: AtomicBool::new(false),
            last_save: Mutex::new(Instant::now()),
            follow: Mutex::new(None),
            connected: Arc::new(AtomicBool::new(false)),
        })
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Session> {
        self.session.lock().unwrap()
    }

    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    /// The whole drawing as canonical SVG, every element marked with
    /// `data-xtxp-node="client:clock"`. What it returns is now what Inkscape shows.
    pub fn snapshot(&self) -> String {
        let s = self.lock();
        let tree = s.doc().tree_with_ids();
        let svg = xmesh::canonical(&tree::marked(&tree));
        *self.shown.lock().unwrap() = tree;
        svg
    }

    /// Writes the state and meta to disk.
    pub fn flush(&self) -> Result<(), XtxpError> {
        let s = self.lock();
        self.write(&s)
    }

    pub(crate) fn write(&self, s: &Session) -> Result<(), XtxpError> {
        fs::write(self.dir.join(STATE), s.full_state()).map_err(store)?;
        fs::write(
            self.dir.join(META),
            serde_json::to_vec_pretty(&s.meta).map_err(store)?,
        )
        .map_err(store)?;
        self.dirty.store(false, Ordering::SeqCst);
        *self.last_save.lock().unwrap() = Instant::now();
        Ok(())
    }

    /// After an edit: write now if a write is due and the edit isn't live,
    /// otherwise leave it for later.
    pub(crate) fn saved_later(&self, s: &Session, live: bool) -> Result<(), XtxpError> {
        let due = self.last_save.lock().unwrap().elapsed() >= SAVE_EVERY;
        if !live && due {
            self.write(s)
        } else {
            self.dirty.store(true, Ordering::SeqCst);
            Ok(())
        }
    }

    /// Writes if anything is waiting; for a timer and for closing.
    pub fn flush_if_dirty(&self) -> Result<(), XtxpError> {
        if self.dirty.load(Ordering::SeqCst) {
            self.flush()
        } else {
            Ok(())
        }
    }

    /// Starts an empty session from `svg`. Tests and tools only: the app
    /// never starts a shared document offline.
    pub fn seed(&self, svg: &str) -> Result<(), XtxpError> {
        let seed = xmesh::Xmesh::seed(svg).map_err(invalid)?;
        self.lock().start_with(&seed)
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.stop_follow();
        let _ = self.flush_if_dirty();
    }
}
