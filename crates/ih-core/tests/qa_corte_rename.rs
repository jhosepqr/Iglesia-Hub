use camino::{Utf8Path, Utf8PathBuf};
use ih_core::{StorageCommand, StorageReply};
use ih_store::{ShowId, open_root};
use std::fs;
#[test]
fn qa_corte_entre_publicar_y_borrar_deja_el_show_abrible() {
    let d = tempfile::tempdir().unwrap();
    let root = Utf8PathBuf::from_path_buf(d.path().to_owned()).unwrap();
    let fx =
        Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("../../qa-fixtures/freeshow-real/FreeShow");
    fs::create_dir_all(root.join("Shows")).unwrap();
    fs::create_dir_all(root.join("Config")).unwrap();
    fs::copy(
        fx.join("Shows/CANCIÓN ALELUYA.show"),
        root.join("Shows/CANCIÓN ALELUYA.show"),
    )
    .unwrap();
    // Estado tras un corte: destino publicado, origen sin borrar.
    fs::copy(
        root.join("Shows/CANCIÓN ALELUYA.show"),
        root.join("Shows/Nuevo.show"),
    )
    .unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let r = rt.block_on(async {
        let e = ih_core::spawn(open_root(&root).unwrap());
        e.storage()
            .unwrap()
            .enqueue(StorageCommand::OpenShow(
                ShowId::new("9b64796815f").unwrap(),
            ))
            .await
            .unwrap()
            .wait()
            .await
    });
    assert!(matches!(r, Ok(StorageReply::Show(_))), "{r:?}");
}
