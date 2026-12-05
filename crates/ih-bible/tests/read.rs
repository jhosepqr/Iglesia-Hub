use ih_bible::{
    BibleError, BibleLibrary, LookupError, Scripture, Verse, VerseId, build_full_reference_range,
    get_reference_text, join_range, open_file,
};
use ih_model::{BibleFile, format_freeshow_edit, parse_bible, write_bible};
use std::fs;

const UNICODE: &[u8] = include_bytes!("fixtures/unicode.fsb");
const LEGACY: &[u8] = include_bytes!("fixtures/legacy.fsb");
const INVALID: &[u8] = include_bytes!("fixtures/invalid.fsb");

#[test]
fn lists_books_chapters_verses_and_looks_up_references() {
    let bible = Scripture::from_bytes(UNICODE).unwrap();
    assert_eq!(bible.id, "test-ñ");
    assert_eq!(bible.name, "Lectura de prueba");
    assert_eq!(bible.metadata["editor"], "Andrés");
    assert_eq!(
        bible.copyright.as_deref(),
        Some("Texto inventado para las pruebas")
    );

    let books = bible.books();
    assert_eq!(books.len(), 1);
    assert_eq!(
        books[0]
            .chapters()
            .iter()
            .map(|chapter| chapter.number)
            .collect::<Vec<_>>(),
        [1, 3]
    );
    let first_chapter = books[0].chapter(1).unwrap();
    assert_eq!(first_chapter.verses().len(), 7);
    assert_eq!(first_chapter.verses()[0].text, "Árbol y río 🌿");

    let texts = |verses: Vec<&Verse>| -> Vec<String> {
        verses.into_iter().map(|verse| verse.text.clone()).collect()
    };
    assert_eq!(
        texts(bible.range(1, 1, "3_2").unwrap().verses),
        ["Parte dos"]
    );
    assert_eq!(
        texts(bible.range(1, 1, "3-4+7").unwrap().verses),
        ["Parte uno", "Parte dos", "Siete"]
    );
    assert_eq!(
        texts(bible.range(1, 1, "4.1-4.2").unwrap().verses),
        ["Cuarto a", "Cuarto b"]
    );

    let selections = bible.search("1 ÁLAMOS 1:1+3_2 ; 3:2").unwrap();
    assert_eq!(selections.len(), 2);
    assert_eq!(selections[0].book.name, "1 Álamos");
    assert_eq!(
        texts(selections[0].verses.clone()),
        ["Árbol y río 🌿", "Parte dos"]
    );
    assert_eq!(texts(selections[1].verses.clone()), ["Otro capítulo"]);
    assert_eq!(bible.search("ál 1").unwrap()[0].verses.len(), 7);
    assert!(matches!(
        bible.search("Álamos 2:1"),
        Err(LookupError::Chapter(2))
    ));
    assert!(matches!(
        bible.search("Ál 3:1"),
        Err(LookupError::Verses(3))
    ));
}

#[test]
fn parses_subverses_and_formats_ranges_like_freeshow() {
    let id: VerseId = "3.5_2-7".parse().unwrap();
    assert_eq!(id.id(), 3.5);
    assert_eq!(id.subverse(), Some(2));
    assert_eq!(id.end_number(), Some(7.0));
    assert!("1_".parse::<VerseId>().is_err());
    assert!("2-1".parse::<VerseId>().is_err());
    assert_eq!(join_range(&[]).unwrap(), "");
    assert_eq!(join_range(&["3", "2", "4", "7"]).unwrap(), "2-4+7");
    let chapters: &[(u64, &[&str])] = &[(3, &["2"]), (1, &["3_1", "1", "2", "7"])];
    assert_eq!(
        build_full_reference_range(chapters).unwrap(),
        "1:1-3+7 ; 3:2"
    );
    assert_eq!(
        get_reference_text(&["Álamos", "Álamos", "Alamos"], chapters).unwrap(),
        "Álamos / Alamos 1:1-3+7 ; 3:2"
    );
    assert_eq!(
        get_reference_text(&["Álamos"], &[(3, &[])]).unwrap(),
        "Álamos 3"
    );
}

#[test]
fn keeps_every_verse_with_prebuilt_ranges_and_unsorted_decimals() {
    // FreeShow ordena antes de interpretar rangos y decimales (BUGS.md M54).
    assert_eq!(
        join_range(&["7", "3_2", "2", "3_1", "4-5"]).unwrap(),
        "2-5+7"
    );
    assert_eq!(join_range(&["4.2", "4.1"]).unwrap(), "4.1-4.2");
}

#[test]
fn loads_legacy_text_in_memory_without_touching_disk() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("antigua.fsb");
    fs::write(&file, LEGACY).unwrap();

    let bible = open_file(&file).unwrap();
    let verses = bible.book(1).unwrap().chapter(1).unwrap().verses();
    assert_eq!(verses[0].text, "Sólo texto antiguo ☀️");
    assert_eq!(verses[1].text, "");
    assert_eq!(verses[2].text, "Texto vigente");
    assert_eq!(fs::read(&file).unwrap(), LEGACY);
}

#[test]
fn lists_only_current_fsb_files_and_uses_legacy_fallback_for_open() {
    let temp = tempfile::tempdir().unwrap();
    let documents = temp.path().join("Documents");
    let data = documents.join("FreeShow");
    let current = data.join("Bibles");
    let legacy = documents.join("Bibles");
    let library = BibleLibrary::new(&data, &documents);
    assert!(library.list().unwrap().is_empty());
    assert!(!current.exists());

    fs::create_dir_all(current.join("no-es-archivo.fsb")).unwrap();
    fs::create_dir_all(&legacy).unwrap();
    fs::write(current.join("Álamos.v1.FsB"), UNICODE).unwrap();
    fs::write(current.join("no-es-biblia.json"), b"{}").unwrap();
    fs::write(current.join("Archivo roto.fsb"), INVALID).unwrap();
    fs::write(legacy.join("Archivo roto.fsb"), LEGACY).unwrap();
    fs::write(legacy.join("Edición antigua.FSB"), LEGACY).unwrap();
    fs::write(legacy.join("Álamos.v1.fsb"), LEGACY).unwrap();

    let entries = library.list().unwrap();
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>(),
        ["Archivo roto", "Álamos.v1"]
    );
    assert_eq!(entries[1].path, current.join("Álamos.v1.FsB"));
    assert_eq!(library.open(&entries[1].name).unwrap().id, "test-ñ");
    assert_eq!(library.open("Edición antigua").unwrap().id, "old-ñ");
    assert_eq!(library.open("Archivo roto").unwrap().id, "old-ñ");
    assert!(matches!(
        library.open("no existe"),
        Err(BibleError::NotFound(_))
    ));
    assert!(matches!(
        library.open("../Álamos.v1"),
        Err(BibleError::InvalidName(_))
    ));
    assert_eq!(fs::read(current.join("Archivo roto.fsb")).unwrap(), INVALID);
}

#[test]
fn returns_typed_errors_for_corrupt_files() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("corrupta.fsb");
    fs::write(&file, INVALID).unwrap();
    let library = BibleLibrary::new(temp.path(), temp.path());
    assert!(matches!(open_file(&file), Err(BibleError::Json(_))));
    fs::create_dir(temp.path().join("Bibles")).unwrap();
    fs::copy(&file, temp.path().join("Bibles/corrupta.fsb")).unwrap();
    assert!(matches!(library.open("corrupta"), Err(BibleError::Json(_))));
    assert!(matches!(
        Scripture::from_bytes(br#"{"name":"Biblia","books":[]}"#),
        Err(BibleError::Envelope)
    ));
    assert!(matches!(
        Scripture::from_bytes(br#"["id",{"name":"Biblia","books":true}]"#),
        Err(BibleError::InvalidField("books"))
    ));
    assert!(matches!(
        Scripture::from_bytes(br#"["id",{"name":"Biblia","books":[null]}]"#),
        Err(BibleError::InvalidField("books[]"))
    ));
    assert_eq!(fs::read(&file).unwrap(), INVALID);
}

#[test]
fn round_trips_the_original_fsb_bytes_through_the_js_formatter() {
    for original in [UNICODE, LEGACY] {
        Scripture::from_bytes(original).unwrap();
        let raw = parse_bible(original).unwrap().value;
        assert!(matches!(raw, BibleFile::Envelope { .. }));
        let serialized = write_bible(&raw).unwrap();
        assert_eq!(
            format_freeshow_edit(original, &serialized, false).unwrap(),
            original
        );
    }
}
