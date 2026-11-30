use camino::Utf8Path;
use ih_store::{SearchHit, SearchIndex, SearchIndexError};
use rusqlite::Connection;
use std::fs;

#[test]
fn reconstruye_desde_shows_al_reabrir_y_al_borrar_la_base() {
    let dir = tempfile::tempdir().unwrap();
    let root = Utf8Path::from_path(dir.path()).unwrap();
    let shows = root.join("Shows");
    fs::create_dir(&shows).unwrap();
    let path = shows.join("cancion.show");
    let original = r#"["canto",{"name":"Canción","slides":{"s":{"items":[{"lines":[{"text":[{"value":"Ale"},{"value":"luya viva"}]}]}]}}}]"#;
    fs::write(&path, original).unwrap();
    fs::write(shows.join("roto.show"), "[").unwrap();
    let database = root.join("shows.sqlite");
    let expected = [SearchHit {
        id: "canto".to_owned(),
        name: "Canción".to_owned(),
    }];

    let index = SearchIndex::open(root, &database).unwrap();
    assert_eq!(index.skipped_shows(), 1);
    assert_eq!(index.search("CANCION").unwrap(), expected);
    assert_eq!(index.search("aleluya viva").unwrap(), expected);
    assert!(index.search("viva OR otro").unwrap().is_empty());
    assert!(index.search("\"").unwrap().is_empty());
    assert!(index.search(" ").unwrap().is_empty());
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    drop(index);

    fs::remove_file(&database).unwrap();
    let index = SearchIndex::open(root, &database).unwrap();
    assert_eq!(index.search("aleluya").unwrap(), expected);
    drop(index);

    fs::remove_file(&path).unwrap();
    let index = SearchIndex::open(root, &database).unwrap();
    assert!(index.search("aleluya").unwrap().is_empty());
}

#[test]
fn conserva_bases_ajenas_y_versiones_desconocidas() {
    let dir = tempfile::tempdir().unwrap();
    let root = Utf8Path::from_path(dir.path()).unwrap();
    let database = root.join("otra.sqlite");
    let db = Connection::open(&database).unwrap();
    db.execute_batch("CREATE TABLE datos (valor TEXT); INSERT INTO datos VALUES ('conservar');")
        .unwrap();
    assert!(matches!(
        SearchIndex::open(root, &database),
        Err(SearchIndexError::ForeignDatabase)
    ));
    let value: String = db
        .query_row("SELECT valor FROM datos", [], |row| row.get(0))
        .unwrap();
    assert_eq!(value, "conservar");

    let future = root.join("futuro.sqlite");
    drop(SearchIndex::open(root, &future).unwrap());
    let db = Connection::open(&future).unwrap();
    db.pragma_update(None, "user_version", 2).unwrap();
    assert!(matches!(
        SearchIndex::open(root, &future),
        Err(SearchIndexError::UnsupportedVersion(2))
    ));
}

#[test]
fn conserva_la_cache_si_no_se_puede_listar_shows() {
    let dir = tempfile::tempdir().unwrap();
    let root = Utf8Path::from_path(dir.path()).unwrap();
    let shows = root.join("Shows");
    fs::create_dir(&shows).unwrap();
    fs::write(shows.join("canto.show"), r#"["canto",{"name":"Canto"}]"#).unwrap();
    let database = root.join("shows.sqlite");
    let index = SearchIndex::open(root, &database).unwrap();

    fs::rename(&shows, root.join("Shows-anterior")).unwrap();
    fs::write(&shows, "").unwrap();
    assert!(matches!(
        SearchIndex::open(root, &database),
        Err(SearchIndexError::ShowsUnreadable { .. })
    ));
    assert_eq!(index.search("canto").unwrap().len(), 1);
}
