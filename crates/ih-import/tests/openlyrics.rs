use ih_import::{OpenLyricsError, openlp_song, openlyrics};
use ih_model::{playback_slides, slide_lines};
use rusqlite::Connection;

const GOLDEN: &str = include_str!("../../../docs/rust-migration/golden-examples/openlp/canto.xml");

#[test]
fn importa_el_ejemplo_openlyrics_con_letras_unicode_y_saltos() {
    let file = openlyrics("canto", GOLDEN).unwrap();
    assert_eq!(file.show.name.typed().unwrap(), "Canto de prueba");
    let slides = playback_slides(&file.show, None);
    assert_eq!(slides.len(), 1);
    assert_eq!(
        slide_lines(slides[0].1),
        ["En el principio, Señor", "Ñandú 🎶 שלום"]
    );
}

#[test]
fn lee_openlp_en_solo_lectura_y_respeta_el_orden_repetido() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("songs.sqlite");
    let db = Connection::open(&source).unwrap();
    db.execute_batch("CREATE TABLE songs (id INTEGER PRIMARY KEY, title TEXT, alternate_title TEXT, lyrics TEXT, verse_order TEXT);").unwrap();
    let xml = r#"<song><lyrics><verse type="v" label="1"><![CDATA[Texto & voz]]></verse><verse name="c1"><lines>🎵<chord name="G7"/> coro</lines></verse></lyrics></song>"#;
    db.execute(
        "INSERT INTO songs VALUES (4,'Título','Alternativo',?1,'C1 V1 C1')",
        [xml],
    )
    .unwrap();
    drop(db);
    let original = std::fs::read(&source).unwrap();
    let file = openlp_song("importado", &source, 4).unwrap();
    assert_eq!(file.show.name.typed().unwrap(), "Alternativo");
    let slides = playback_slides(&file.show, None);
    let lines: Vec<_> = slides.iter().map(|(_, slide)| slide_lines(slide)).collect();
    assert_eq!(
        lines,
        [vec!["🎵 coro"], vec!["Texto & voz"], vec!["🎵 coro"]]
    );
    let item = slides[0].1.items.typed().unwrap()[0].as_valid().unwrap();
    let line = item.lines.typed().unwrap()[0].as_valid().unwrap();
    let chord = line.chords.typed().unwrap()[0].as_valid().unwrap();
    assert_eq!(chord.pos.typed(), Some(&2));
    assert_eq!(chord.key.typed().map(String::as_str), Some("G7"));
    assert!(matches!(
        openlp_song("importado", &source, 5),
        Err(OpenLyricsError::MissingSong(5))
    ));
    assert_eq!(std::fs::read(&source).unwrap(), original);
}
