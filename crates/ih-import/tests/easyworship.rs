use ih_import::{EasyWorshipError, easyworship_song};
use ih_model::{playback_slides, slide_lines};
use rusqlite::Connection;

#[test]
fn importa_letra_y_separadores_sin_escribir_en_la_base() {
    let temp = tempfile::tempdir().unwrap();
    let db = temp.path().join("SongsWords.db");
    {
        let connection = Connection::open(&db).unwrap();
        connection
            .execute_batch("CREATE TABLE word (song_id INTEGER, words TEXT);")
            .unwrap();
        connection
            .execute(
                "INSERT INTO word VALUES (?, ?)",
                (17, r"{\rtf1\ansi{\pard Canci\'f3n\par}{\pard Primera l\'ednea\par}{\pard \sdslidemarker\par}{\pard Coro\par}}"),
            )
            .unwrap();
    }
    let before = std::fs::read(&db).unwrap();
    let show = easyworship_song("canto", "Prueba", &db, 17).unwrap();
    let slides = playback_slides(&show.show, None);
    assert_eq!(slides.len(), 2);
    assert_eq!(slide_lines(slides[0].1), ["Canción", "Primera línea"]);
    assert_eq!(slide_lines(slides[1].1), ["Coro"]);
    assert!(matches!(
        easyworship_song("canto", "Prueba", &db, 99),
        Err(EasyWorshipError::MissingSong(99))
    ));
    assert_eq!(std::fs::read(&db).unwrap(), before);
}

#[test]
fn cruza_los_metadatos_por_rowid_y_conserva_ambas_bases() {
    let temp = tempfile::tempdir().unwrap();
    let words = temp.path().join("SongsWords.db");
    let songs = temp.path().join("Songs.db");
    Connection::open(&words)
        .unwrap()
        .execute("CREATE TABLE word (song_id INTEGER, words TEXT)", [])
        .unwrap();
    Connection::open(&words)
        .unwrap()
        .execute(
            "INSERT INTO word VALUES (17, ?)",
            [r"{\rtf1\ansi Letra\par}"],
        )
        .unwrap();
    Connection::open(&songs).unwrap().execute_batch(
        "CREATE TABLE song (title TEXT, author TEXT, copyright TEXT, reference_number INTEGER, description TEXT);
         INSERT INTO song (rowid, title, author, copyright, reference_number, description)
         VALUES (17, 'Título original', 'Autor', 'Derechos', 142, 'Notas');",
    ).unwrap();
    Connection::open(&words)
        .unwrap()
        .execute_batch(
            "INSERT INTO word VALUES (3, 'Letra'), (17, 'Letra anterior'), (22, 'Letra anterior'), (22, ''), (23, NULL);
         UPDATE word SET rowid = 99 WHERE song_id = 17 AND words LIKE '{%';",
        )
        .unwrap();
    let original = std::fs::read(&songs).unwrap();
    let original_words = std::fs::read(&words).unwrap();
    let show =
        ih_import::easyworship_song_with_metadata("id", "Alternativo", &words, 17, &songs).unwrap();
    assert_eq!(show.show.name.typed().unwrap(), "Título original");
    let meta = show.show.meta.typed().unwrap();
    assert_eq!(meta.author.typed().unwrap(), "Autor");
    assert_eq!(meta.copyright.typed().unwrap(), "Derechos");
    assert_eq!(meta.ccli.typed().unwrap(), "142");
    let layout = show.show.layouts.typed().unwrap()["default"]
        .as_valid()
        .unwrap();
    assert_eq!(layout.notes.typed().unwrap(), "Notas");
    assert_eq!(
        ih_import::easyworship_catalog(&words, Some(&songs)).unwrap(),
        [(3, None), (17, Some("Título original".to_owned()))]
    );
    assert_eq!(std::fs::read(&songs).unwrap(), original);
    assert_eq!(std::fs::read(&words).unwrap(), original_words);
}
