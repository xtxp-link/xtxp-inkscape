//! Another muppet on the same document, for trying Inkscape by hand or in a
//! script. Each command merges once, so it sees what Inkscape sent.
//!
//!   peer ADDRESS show                 the drawing as canonical SVG
//!   peer ADDRESS set ID NAME VALUE    sets an attribute on the element with id=ID
//!                                     (or with that node key, like 0:244)
//!   peer ADDRESS unset ID NAME        removes an attribute
//!   peer ADDRESS add PARENT_ID XML    appends XML to the element with id=PARENT_ID

use xtxp_inkscape_core::{Bridge, LocalOp};

fn key(svg: &str, id: &str) -> String {
    if id.contains(':') {
        return id.to_string(); // already a node key, like 0:244
    }
    let at = svg.find(&format!("id=\"{id}\"")).unwrap_or_else(|| panic!("no element with id={id}"));
    let start = svg[..at].rfind('<').unwrap();
    let tag = &svg[start..at + svg[at..].find('>').unwrap()];
    let k = tag.find("data-xtxp-node=\"").unwrap() + 16;
    tag[k..k + tag[k..].find('"').unwrap()].to_string()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = tempfile_dir();
    let b = Bridge::open(&dir, &args[0]).unwrap();
    b.merge_now().unwrap();
    let svg = b.snapshot();
    match args[1].as_str() {
        "show" => println!("{svg}"),
        "set" => {
            b.apply_local(
                &[LocalOp::Attr { node: key(&svg, &args[2]), name: args[3].clone(), value: Some(args[4].clone()) }],
                "peer",
                false,
            )
            .unwrap();
            b.merge_now().unwrap();
        }
        "unset" => {
            b.apply_local(&[LocalOp::Attr { node: key(&svg, &args[2]), name: args[3].clone(), value: None }], "peer", false)
                .unwrap();
            b.merge_now().unwrap();
        }
        "add" => {
            b.apply_local(
                &[LocalOp::Insert { parent: key(&svg, &args[2]), after: None, xml: args[3].clone() }],
                "peer",
                false,
            )
            .unwrap();
            b.merge_now().unwrap();
        }
        c => panic!("unknown command {c}"),
    }
    let _ = std::fs::remove_dir_all(dir);
}

fn tempfile_dir() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("xtxp-peer-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

