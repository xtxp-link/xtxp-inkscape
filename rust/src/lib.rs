//! The XTXP muppet inside Inkscape (Inkboard XTXP edition).
//!
//! Built on the Android app's crate: its [`Session`](xtxp_mobile::session::Session)
//! keeps the local document, pending changes and remotes, and its follow loop
//! holds the live connection. This crate adds what Inkscape needs on top:
//! edits addressed by node key (Inkboard's tracker keys, now Xmesh node ids),
//! remote changes handed back as patches against what Inkscape shows, and a
//! C interface.

pub mod bridge;
pub mod ffi;
pub mod live;
pub mod local;
pub mod names;
pub mod patch;

pub use bridge::Bridge;
pub use live::{RemoteView, Status};
pub use local::LocalOp;
pub use patch::{Child, Patch};
pub use xtxp_mobile::XtxpError;
