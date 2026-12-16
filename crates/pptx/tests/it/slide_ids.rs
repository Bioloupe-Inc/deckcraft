//! A slide keeps its PowerPoint slide id (`p:sldId`) through open and save, so whatever refers to
//! a slide by it (sections, add-ins, tools that follow slides between saves) still finds it. A
//! copy gets an id of its own, wherever it ends up in the deck.

use std::io::{Cursor, Read, Write};

use deckcraft_engine::cmd::file::{open_presentation, save_bytes};
use deckcraft_engine::{DocState, Session};
use serde_json::json;

fn slide_ids(pptx: &[u8]) -> Vec<u32> {
    let mut xml = String::new();
    zip::ZipArchive::new(Cursor::new(pptx))
        .expect("zip")
        .by_name("ppt/presentation.xml")
        .expect("presentation")
        .read_to_string(&mut xml)
        .expect("read");
    xml.split("<p:sldId ").skip(1).map(|tag| tag.split('"').nth(1).and_then(|id| id.parse().ok()).expect("a slide id")).collect()
}

/// The package with its slide ids, in order, replaced by `ids`.
fn with_slide_ids(pptx: &[u8], ids: &[u32]) -> Vec<u8> {
    let mut src = zip::ZipArchive::new(Cursor::new(pptx)).expect("zip");
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..src.len() {
        let mut f = src.by_index(i).expect("entry");
        let name = f.name().to_string();
        let mut data = Vec::new();
        f.read_to_end(&mut data).expect("read");
        if name == "ppt/presentation.xml" {
            let mut xml = String::from_utf8(data).expect("utf8");
            for (old, new) in slide_ids(pptx).iter().zip(ids) {
                xml = xml.replacen(&format!("<p:sldId id=\"{old}\""), &format!("<p:sldId id=\"{new}\""), 1);
            }
            data = xml.into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default()).expect("start");
        out.write_all(&data).expect("write");
    }
    out.finish().expect("finish").into_inner()
}

fn open(pptx: &[u8]) -> Session {
    let mut s = Session::new();
    s.add_document(DocState::new(open_presentation("deck.pptx", pptx).expect("open"), None, "deck".into()));
    s
}

fn save(s: &Session) -> Vec<u8> {
    save_bytes(&s.doc().expect("doc").doc, "pptx").expect("save")
}

#[test]
fn slides_keep_their_ids_and_a_copy_gets_its_own() {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({})).expect("slide");
    s.execute("slide.new", &json!({})).expect("slide");
    // Ids as another writer leaves them: not in order, with gaps.
    let theirs = [300, 1042, 777];
    let pptx = with_slide_ids(&save(&s), &theirs);
    assert_eq!(slide_ids(&pptx), theirs);

    let mut s = open(&pptx);
    assert_eq!(slide_ids(&save(&s)), theirs, "a save keeps each slide's id");

    // A copy moved in front of its original: the original still keeps the id.
    s.execute("slide.duplicate", &json!({"index": 0})).expect("duplicate");
    s.execute("slide.move", &json!({"from": 1, "to": 0})).expect("move");
    let saved = save(&s);
    let ids = slide_ids(&saved);
    assert_eq!(ids[1..], theirs, "the slides read from the file keep their ids");
    assert!(ids[0] >= 256 && !theirs.contains(&ids[0]), "the copy has an id of its own: {ids:?}");
    assert_eq!(slide_ids(&save(&open(&saved))), ids, "and keeps it from then on");
}
