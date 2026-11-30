use camino::Utf8Path;
use ih_model::{Lenient, Presence};
use ih_store::{SaveError, ShowDocument, ShowId, open_root};

#[test]
fn dos_sesiones_no_se_sobrescriben_y_la_primera_puede_seguir_guardando() {
    let dir = tempfile::tempdir().unwrap();
    let shows = dir.path().join("Shows");
    std::fs::create_dir(&shows).unwrap();
    let file = shows.join("a.show");
    std::fs::write(&file, r#"["a",{"name":"Original"}]"#).unwrap();
    let root = open_root(Utf8Path::from_path(dir.path()).unwrap()).unwrap();
    let id = ShowId::new("a").unwrap();
    let mut first = ShowDocument::open(&root, &id).unwrap();
    let mut second = ShowDocument::open(&root, &id).unwrap();
    first.file.show.name = Presence::Value(Lenient::Valid("Uno".to_owned()));
    first.save().unwrap();
    second.file.show.name = Presence::Value(Lenient::Valid("Dos".to_owned()));
    assert!(matches!(second.save(), Err(SaveError::Conflict(_))));
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        r#"["a",{"name":"Uno"}]"#
    );
    first.file.show.name = Presence::Value(Lenient::Valid("Tres".to_owned()));
    first.save().unwrap();
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        r#"["a",{"name":"Tres"}]"#
    );
}
