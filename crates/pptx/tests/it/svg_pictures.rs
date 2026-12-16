//! SVG pictures. PowerPoint saves one as the vector (`asvg:svgBlip`) beside a raster rendition
//! (`a:blip/@r:embed`); other writers save the vector alone. Both are kept through open and
//! save, the vector is drawn, and a save writes a PNG beside a vector that has none.

use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use deckcraft_engine::cmd::file::save_bytes;
use deckcraft_engine::render::{RenderOpts, render_slide};
use deckcraft_model::style::PictureFill;
use deckcraft_model::{Presentation, Shape, ShapeId, ShapeKind, Xfrm, defaults};

/// One #3366cc square.
const SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#3366cc"/></svg>"##;

/// A deck whose only shape is an SVG picture at (100, 100), 50 × 50 pt.
fn deck() -> Presentation {
    let mut p = defaults::new_presentation(None);
    let media = p.add_media("icon.svg", "image/svg+xml", SVG.to_vec()).expect("media");
    let slide = Arc::make_mut(&mut p.slides[0]);
    slide.shapes.clear();
    slide.shapes.push(Shape {
        id: ShapeId(900),
        name: "Icon".into(),
        xfrm: Some(Xfrm::new(100.0, 100.0, 50.0, 50.0)),
        kind: ShapeKind::Picture { fill: PictureFill { media, ..Default::default() } },
        ..Default::default()
    });
    p
}

fn parts(pptx: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(Cursor::new(pptx)).expect("zip");
    (0..zip.len())
        .map(|i| {
            let mut f = zip.by_index(i).expect("entry");
            let mut data = Vec::new();
            f.read_to_end(&mut data).expect("read");
            (f.name().to_string(), data)
        })
        .collect()
}

fn slide_xml(pptx: &[u8]) -> String {
    let (_, data) = parts(pptx).into_iter().find(|(n, _)| n == "ppt/slides/slide1.xml").expect("slide");
    String::from_utf8(data).expect("utf8")
}

/// The picture's `a:blip` start tag and whether it names a vector.
fn blip(pptx: &[u8]) -> (String, bool) {
    let xml = slide_xml(pptx);
    let tag = xml.split("<a:blip").nth(1).and_then(|rest| rest.split('>').next()).expect("a blip").to_string();
    (tag, xml.contains("<asvg:svgBlip "))
}

fn media_of(pptx: &[u8], ext: &str) -> Vec<Vec<u8>> {
    parts(pptx).into_iter().filter(|(n, _)| n.starts_with("ppt/media/") && n.ends_with(ext)).map(|(_, d)| d).collect()
}

fn fill(p: &Presentation) -> &PictureFill {
    let ShapeKind::Picture { fill } = &p.slides[0].shapes[0].kind else { panic!("a picture") };
    fill
}

/// The colour drawn in the middle of the picture.
fn drawn(p: &Presentation) -> [u8; 4] {
    render_slide(p, 0, &RenderOpts { scale: 2.0, ..Default::default() }).pixel(250, 250)
}

fn is_the_square(c: [u8; 4]) -> bool {
    c[0].abs_diff(0x33) < 8 && c[1].abs_diff(0x66) < 8 && c[2].abs_diff(0xcc) < 8 && c[3] > 250
}

#[test]
fn an_svg_picture_is_drawn_and_saved_as_a_vector_beside_a_png() {
    let p = deck();
    assert!(is_the_square(drawn(&p)), "{:?}", drawn(&p));

    let mut saved = save_bytes(&p, "pptx").expect("save");
    for _ in 0..2 {
        let (tag, vector) = blip(&saved);
        assert!(tag.contains("r:embed") && vector, "a raster in the blip and the vector in its extension: {tag}");
        assert_eq!(media_of(&saved, ".svg"), [SVG.to_vec()], "the vector is kept as it was");
        assert_eq!(media_of(&saved, ".png").len(), 1, "one PNG rendition, not one more each save");

        let q = deckcraft_pptx::import(&saved).expect("open");
        let f = fill(&q);
        let vector = f.svg.and_then(|id| q.media(id)).expect("the picture names its vector");
        assert_eq!(vector.data.as_slice(), SVG);
        assert!(is_the_square(drawn(&q)), "{:?}", drawn(&q));
        saved = save_bytes(&q, "pptx").expect("save again");
    }
}

#[test]
fn a_picture_saved_as_a_vector_alone_is_kept_and_drawn() {
    // As written by tools that save no raster: the blip has only the extension.
    let with_png = save_bytes(&deck(), "pptx").expect("save");
    let (tag, _) = blip(&with_png);
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, mut data) in parts(&with_png) {
        if name == "ppt/slides/slide1.xml" {
            data = String::from_utf8(data).expect("utf8").replacen(&format!("<a:blip{tag}>"), "<a:blip>", 1).into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default()).expect("start");
        out.write_all(&data).expect("write");
    }
    let vector_only = out.finish().expect("finish").into_inner();
    assert!(!blip(&vector_only).0.contains("r:embed"));

    let p = deckcraft_pptx::import(&vector_only).expect("open");
    let f = fill(&p);
    assert_eq!(p.media(f.media).expect("the picture's image").data.as_slice(), SVG, "the vector is the picture");
    assert!(is_the_square(drawn(&p)), "{:?}", drawn(&p));

    let saved = save_bytes(&p, "pptx").expect("save");
    let (tag, vector) = blip(&saved);
    assert!(tag.contains("r:embed") && vector, "saved with a PNG beside the vector: {tag}");
    assert_eq!(media_of(&saved, ".svg"), [SVG.to_vec()]);
}
