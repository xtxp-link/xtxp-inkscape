//! The live connection, its status, and the `< + >` bar's controls.

use crate::bridge::{fresh_client_id, invalid, now_ms, Bridge};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use xtxp_mobile::address::Address;
use xtxp_mobile::follow::{follow_over, FollowListener};
use xtxp_mobile::session::Session;
use xtxp_mobile::sync::{self, Link, WsLink};
use xtxp_mobile::{XtxpError, SAMPLE_SVG};

/// Makes a connection to a remote; tests pass an in-process host.
pub type Connect = dyn FnMut(&Address) -> Result<Box<dyn Link>, XtxpError> + Send;

/// First wait after a dropped connection; it doubles up to [`MAX_BACKOFF`].
pub const FIRST_BACKOFF: Duration = Duration::from_secs(1);
pub const MAX_BACKOFF: Duration = Duration::from_secs(30);
/// How often an idle (paused) follow thread looks again.
const IDLE: Duration = Duration::from_millis(200);

pub(crate) struct Follow {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemoteView {
    pub address: String,
    pub connected: bool,
    pub last_error: Option<String>,
}

/// What the bar shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub paused: bool,
    pub connected: bool,
    pub pending: Vec<String>,
    pub remotes: Vec<RemoteView>,
}

struct Listener<'a> {
    stop: &'a AtomicBool,
    connected: &'a AtomicBool,
    on_change: &'a (dyn Fn() + Send + Sync),
}

impl FollowListener for Listener<'_> {
    fn changed(&self) {
        (self.on_change)();
    }
    fn keep_going(&self) -> bool {
        self.connected.store(true, Ordering::SeqCst);
        !self.stop.load(Ordering::SeqCst)
    }
}

fn first_remote(session: &Mutex<Session>) -> Option<String> {
    session
        .lock()
        .unwrap()
        .meta
        .remotes
        .first()
        .map(|r| r.address.clone())
}

/// Sleeps `d` in short steps, returning early (true) if asked to stop.
fn sleep_or_stop(d: Duration, stop: &AtomicBool) -> bool {
    let mut left = d;
    while !left.is_zero() {
        if stop.load(Ordering::SeqCst) {
            return true;
        }
        let step = left.min(Duration::from_millis(50));
        std::thread::sleep(step);
        left -= step;
    }
    stop.load(Ordering::SeqCst)
}

fn run(
    session: Arc<Mutex<Session>>,
    connected: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    mut connect: Box<Connect>,
    on_change: Box<dyn Fn() + Send + Sync>,
) {
    let mut backoff = FIRST_BACKOFF;
    while !stop.load(Ordering::SeqCst) {
        let paused = session.lock().unwrap().meta.paused;
        let Some(address) = first_remote(&session).filter(|_| !paused) else {
            connected.store(false, Ordering::SeqCst);
            if sleep_or_stop(IDLE, &stop) {
                break;
            }
            continue;
        };
        let listener = Listener {
            stop: &stop,
            connected: &connected,
            on_change: on_change.as_ref(),
        };
        let result = Address::parse(&address).and_then(|a| {
            let mut link = connect(&a)?;
            follow_over(
                &session,
                link.as_mut(),
                &address,
                fresh_client_id(),
                &listener,
                &now_ms,
            )
        });
        connected.store(false, Ordering::SeqCst);
        match result {
            Ok(()) => backoff = FIRST_BACKOFF, // stopped or paused
            Err(e) => {
                let _ = session
                    .lock()
                    .unwrap()
                    .record_error(&address, &e.to_string());
                on_change();
                if sleep_or_stop(backoff, &stop) {
                    break;
                }
                backoff = (backoff * 2).min(MAX_BACKOFF);
            }
        }
    }
    connected.store(false, Ordering::SeqCst);
}

fn ws_connect() -> Box<Connect> {
    Box::new(|a: &Address| WsLink::connect(a).map(|l| Box::new(l) as Box<dyn Link>))
}

impl Bridge {
    /// Follows the first remote live on a thread of its own: remote edits
    /// are merged as they arrive and `on_change` is called (from that
    /// thread), local edits go out as they're made. A dropped connection is
    /// retried after 1 s, doubling to 30 s. While paused it idles.
    pub fn start_follow(&self, on_change: Box<dyn Fn() + Send + Sync>) {
        self.start_follow_with(ws_connect(), on_change)
    }

    /// [`Bridge::start_follow`] with the connection made by `connect`.
    pub fn start_follow_with(&self, connect: Box<Connect>, on_change: Box<dyn Fn() + Send + Sync>) {
        self.stop_follow();
        let stop = Arc::new(AtomicBool::new(false));
        let (session, connected, s2) = (self.session.clone(), self.connected.clone(), stop.clone());
        let thread = std::thread::spawn(move || run(session, connected, s2, connect, on_change));
        *self.follow.lock().unwrap() = Some(Follow { stop, thread });
    }

    pub fn stop_follow(&self) {
        if let Some(f) = self.follow.lock().unwrap().take() {
            f.stop.store(true, Ordering::SeqCst);
            let _ = f.thread.join();
        }
    }

    pub fn status(&self) -> Status {
        let s = self.lock();
        let connected = self.connected.load(Ordering::SeqCst);
        Status {
            paused: s.meta.paused,
            connected,
            pending: s.meta.pending.iter().map(|c| c.summary.clone()).collect(),
            remotes: s
                .meta
                .remotes
                .iter()
                .enumerate()
                .map(|(i, r)| RemoteView {
                    address: r.address.clone(),
                    connected: connected && i == 0,
                    last_error: r.last_error.clone(),
                })
                .collect(),
        }
    }

    /// `<`: pauses merging both ways (truly offline), or resumes.
    pub fn set_paused(&self, paused: bool) -> Result<(), XtxpError> {
        self.lock().set_paused(paused)
    }

    /// `+`: one merge with every remote now, paused or not. A host that's
    /// empty, when this session is too, gets the sample drawing (the
    /// Android rule, so a shared document never gets two roots).
    pub fn merge_now(&self) -> Result<(), XtxpError> {
        let mut connect = ws_connect();
        self.merge_now_with(connect.as_mut())
    }

    pub fn merge_now_with(
        &self,
        connect: &mut dyn FnMut(&Address) -> Result<Box<dyn Link>, XtxpError>,
    ) -> Result<(), XtxpError> {
        let (mut state, mut sent, remotes) = {
            let s = self.lock();
            let remotes: Vec<String> = s.meta.remotes.iter().map(|r| r.address.clone()).collect();
            (s.full_state(), s.meta.pending.len(), remotes)
        };
        let seed = xmesh::Xmesh::seed(SAMPLE_SVG).map_err(invalid)?;
        let mut first_error = None;
        for address in remotes {
            let result = Address::parse(&address).and_then(|a| {
                let mut link = connect(&a)?;
                sync::sync_over(link.as_mut(), &state, fresh_client_id(), Some(&seed), sync::DEADLINE)
            });
            let mut s = self.lock();
            match result {
                Ok(done) => {
                    s.merge_remote(&done.state, sent, &address, now_ms())?;
                    sent = 0;
                    state = s.full_state();
                }
                Err(e) => {
                    s.record_error(&address, &e.to_string())?;
                    first_error.get_or_insert(e);
                }
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    /// `>`: adds a remote, as `{host}/{path}@{name}` or a page URL.
    pub fn add_remote(&self, address: &str) -> Result<(), XtxpError> {
        self.lock().add_remote(address)
    }

    pub fn remove_remote(&self, address: &str) -> Result<(), XtxpError> {
        self.lock().remove_remote(address)
    }
}
