use std::path::Path;

use ih_render::{DocumentError, DocumentPage};

#[test]
fn rasterizes_two_distinct_pages_without_changing_the_source() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dos-paginas.pdf");
    let first = DocumentPage::open(&path).unwrap();
    assert_eq!(first.count(), 2);
    assert!(first.step(-1).is_none());
    let second = first.step(1).unwrap();
    assert!(second.step(1).is_none());
    let red = first.rasterize().unwrap();
    let blue = second.rasterize().unwrap();
    assert_eq!(red.width, 1920);
    assert_eq!(red.height, 1080);
    assert!(red.bgra[2] > red.bgra[0]);
    assert!(blue.bgra[0] > blue.bgra[2]);
}

#[test]
fn rejects_an_unreadable_pdf() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("corrupto.pdf");
    std::fs::write(&file, b"invalid data").unwrap();
    assert!(matches!(DocumentPage::open(&file), Err(DocumentError::Pdf)));
}
