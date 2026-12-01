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
