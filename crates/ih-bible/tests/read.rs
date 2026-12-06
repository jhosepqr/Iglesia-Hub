use ih_bible::{
    BibleError, BibleLibrary, LookupError, Scripture, Verse, VerseId, build_full_reference_range,
    get_reference_text, join_range, open_file,
};
use ih_model::{BibleFile, format_freeshow_edit, parse_bible, write_bible};
use std::{fs, path::Path};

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
    assert_eq!(join_range(&["3-5", "1", "2"]).unwrap(), "1-5");
    assert_eq!(join_range(&["1", "2-4", "6"]).unwrap(), "1-4+6");
    assert_eq!(
        join_range(&["7", "3_2", "2", "3_1", "4-5"]).unwrap(),
        "2-5+7"
    );
    assert_eq!(join_range(&["4.2", "4.1"]).unwrap(), "4.1-4.2");
}

#[test]
fn skips_invalid_labels_and_matches_freeshow_for_ordered_ranges() {
    // Resultados del joinRange de scripture.ts:421 con divisor ':'.
    let cases: &[(&[&str], &str)] = &[
        (&["1", "x"], "1"),
        (&["", "NaN", "x"], ""),
        (&["4", "2", "3", "7"], "2-4+7"),
        (&["3_2", "1", "3_1", "3", "2"], "1-3"),
        (&["4.1", "4.2"], "4.1-4.2"),
        (&["1-3", "2", "3", "6"], "1-3+6"),
        (&["2:3", "1:3_2", "1:1", "1:2", "2:5"], "1:1-3 ; 2:3+5"),
        (&["1", "2:3", "2:2"], "1 ; 2:2-3"),
    ];
    for &(input, expected) in cases {
        assert_eq!(join_range(input).unwrap(), expected, "{input:?}");
    }
    let selections: &[(u64, &[&str])] = &[(1, &["1", "x", "", "NaN"]), (2, &["2:3", "2:5"])];
    assert_eq!(
        build_full_reference_range(selections).unwrap(),
        "1:1 ; 2:3+5"
    );
}

#[test]
fn opens_real_b_fsb() {
    assert_real_bible("B.FSB");
}

#[test]
fn opens_real_rv1909_muestra() {
    assert_real_bible("RV1909 muestra.fsb");
}

fn assert_real_bible(filename: &str) {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../qa-fixtures/freeshow-real/FreeShow");
    let file = root.join("Bibles").join(filename);
    let library = BibleLibrary::new(&root, &root);
    let name = file.file_stem().unwrap().to_str().unwrap();
    for bible in [
        open_file(&file, None).unwrap(),
        library.open(name, None).unwrap(),
    ] {
        assert_eq!(bible.name, "RV1909 muestra");
        let passage = bible.range(1, 1, "1").unwrap();
        assert_eq!(
            (passage.book.number, passage.book.name.as_str()),
            (1, "Génesis")
        );
        assert_eq!(passage.chapter.number, 1);
        assert_eq!(passage.verses.len(), 1);
        assert_eq!(passage.verses[0].number.id(), 1.0);
        assert_eq!(
            passage.verses[0].text,
            "En el principio crió Dios los cielos y la tierra."
        );
    }
    println!("{filename}: Génesis 1:1 verificado por ruta y por catálogo");
}

fn bible_with_verses(verses: &str) -> Scripture {
    let bytes = format!(
        r#"["id",{{"name":"Prueba","books":[{{"number":1,"name":"Libro","chapters":[{{"number":"1","verses":[{verses}]}}]}}]}}]"#
    );
    Scripture::from_bytes(bytes.as_bytes()).unwrap()
}

fn verse_texts(bible: &Scripture) -> Vec<&str> {
    bible
        .book(1)
        .unwrap()
        .chapter(1)
        .unwrap()
        .verses()
        .iter()
        .map(|verse| verse.text.as_str())
        .collect()
}

#[test]
fn migrates_all_empty_or_missing_text_when_first_verse_has_value() {
    let bible = bible_with_verses(
        r#"
        {"number":1,"value":"Primero"},
        {"number":2,"text":"","value":"Vacío"},
        {"number":3,"text":null,"value":"Nulo"},
        {"number":4},
        {"number":5,"text":null},
        {"number":6,"text":"Actual","value":"Anterior"}
    "#,
    );
    assert_eq!(
        verse_texts(&bible),
        ["Primero", "Vacío", "Nulo", "", "", "Actual"]
    );
}

#[test]
fn does_not_migrate_later_values_when_first_verse_has_no_value() {
    let bible = bible_with_verses(
        r#"
        {"number":1,"text":"Primero"},
        {"number":2,"text":"","value":"Anterior"},
        {"number":3,"text":null,"value":"Anterior"},
        {"number":4,"value":"Anterior"},
        {"number":5}
    "#,
    );
    assert_eq!(verse_texts(&bible), ["Primero", "", "", "", ""]);
}

#[test]
fn uses_expected_id_and_basename_and_ignores_trailing_tuple_items() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("Bibles");
    fs::create_dir(&folder).unwrap();
    let file = folder.join("Nombre local.FSB");
    let bytes = br#"["id-del-archivo",{"books":[]},42,{"name":"sobra"},null]"#;
    fs::write(&file, bytes).unwrap();
    let library = BibleLibrary::new(temp.path(), temp.path());

    let from_disk = open_file(&file, None).unwrap();
    assert_eq!(from_disk.id, "id-del-archivo");
    assert_eq!(open_file(&file, Some("")).unwrap().id, "id-del-archivo");
    assert_eq!(from_disk.name, "Nombre local");
    assert_eq!(open_file(&file, Some("id-pedido")).unwrap().id, "id-pedido");
    let from_catalog = library.open("Nombre local", Some("id-catálogo")).unwrap();
    assert_eq!(from_catalog.id, "id-catálogo");
    assert_eq!(from_catalog.name, "Nombre local");
    assert_eq!(
        library.open("Nombre local", Some("")).unwrap().id,
        "id-del-archivo"
    );
    assert_eq!(fs::read(&file).unwrap(), bytes);
}

#[test]
fn loads_legacy_text_in_memory_without_touching_disk() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("antigua.fsb");
    fs::write(&file, LEGACY).unwrap();

    let bible = open_file(&file, None).unwrap();
    let verses = bible.book(1).unwrap().chapter(1).unwrap().verses();
    assert_eq!(verses[0].text, "Sólo texto antiguo ☀️");
    assert_eq!(verses[1].text, "No usar");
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
    assert_eq!(library.open(&entries[1].name, None).unwrap().id, "test-ñ");
    assert_eq!(library.open("Edición antigua", None).unwrap().id, "old-ñ");
    assert_eq!(
        library.open("Archivo roto", Some("pedido")).unwrap().id,
        "pedido"
    );
    assert!(matches!(
        library.open("no existe", None),
        Err(BibleError::NotFound(_))
    ));
    assert!(matches!(
        library.open("../Álamos.v1", None),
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
    assert!(matches!(open_file(&file, None), Err(BibleError::Json(_))));
    fs::create_dir(temp.path().join("Bibles")).unwrap();
    fs::copy(&file, temp.path().join("Bibles/corrupta.fsb")).unwrap();
    assert!(matches!(
        library.open("corrupta", None),
        Err(BibleError::Json(_))
    ));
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
