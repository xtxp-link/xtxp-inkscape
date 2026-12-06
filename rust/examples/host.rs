//! A y-sweet-compatible host on this machine, for trying Inkscape without
//! the Worker: `cargo run --example host -- 8090`, then open
//! `http://127.0.0.1:8090/logo@main` in Inkscape. Documents live in memory.

use std::collections::HashMap;
use std::net::TcpListener;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tungstenite::{accept_hdr, Message};
use xtxp_wire::host::{ConnId, Host};

#[derive(Default)]
struct Doc {
    host: Option<Host>,
    conns: HashMap<ConnId, Sender<Vec<u8>>>,
}

fn main() {
    let port = std::env::args().nth(1).unwrap_or_else(|| "8090".into());
    let listener = TcpListener::bind(format!("127.0.0.1:{port}")).expect("bind");
    eprintln!("host listening on 127.0.0.1:{port}");
    let docs: Arc<Mutex<HashMap<String, Doc>>> = Default::default();
    for stream in listener.incoming().flatten() {
        let docs = docs.clone();
        std::thread::spawn(move || {
            let mut path = String::new();
            let ws = accept_hdr(stream, |req: &tungstenite::handshake::server::Request, resp| {
                path = req.uri().path().to_string();
                Ok(resp)
            });
            let Ok(mut ws) = ws else { return };
            // /d/{doc}/ws/{doc}
            let name = path.split('/').nth(2).unwrap_or("doc").to_string();
            let (tx, rx) = channel();
            let conn = {
                let mut g = docs.lock().unwrap();
                let d = g.entry(name.clone()).or_default();
                let host = d.host.get_or_insert_with(Host::new);
                let (conn, first) = host.connect();
                for f in first {
                    let _ = tx.send(f);
                }
                d.conns.insert(conn, tx);
                conn
            };
            eprintln!("{name}: connection {conn}");
            let _ = ws.get_mut().set_read_timeout(Some(Duration::from_millis(20)));
            loop {
                while let Ok(f) = rx.try_recv() {
                    if ws.send(Message::Binary(f.into())).is_err() {
                        break;
                    }
                }
                match ws.read() {
                    Ok(Message::Binary(frame)) => {
                        let mut g = docs.lock().unwrap();
                        let d = g.get_mut(&name).unwrap();
                        let out = d.host.as_mut().unwrap().receive(conn, &frame);
                        for (to, f) in out {
                            if let Some(s) = d.conns.get(&to) {
                                let _ = s.send(f);
                            }
                        }
                    }
                    Ok(Message::Close(_)) => break,
                    Ok(_) => {}
                    Err(tungstenite::Error::Io(e))
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            || e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(_) => break,
                }
            }
            let mut g = docs.lock().unwrap();
            let d = g.get_mut(&name).unwrap();
            d.conns.remove(&conn);
            d.host.as_mut().unwrap().disconnect(conn);
            eprintln!("{name}: connection {conn} closed");
        });
    }
}
