//! Carpeta con la forma de FreeShow. Los fixtures viven en `ih-model`.

use camino::{Utf8Path, Utf8PathBuf};
use ih_model::{CompatWarning, DiagnosticKind, Project};
use ih_store::{
    BIBLES_FOLDER, CONFIG_FOLDER, DataRoot, Document, FileFailure, FolderDiagnostic, SHOWS_FOLDER,
    ShowId, StoreError, open_root,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../ih-model/tests/fixtures")
        .join(name);
    fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn raiz(nombre: &str) -> (tempfile::TempDir, Utf8PathBuf) {
    let dir = tempfile::tempdir().expect("temp");
    let root = Utf8PathBuf::from_path_buf(dir.path().to_path_buf())
        .expect("temp utf-8")
        .join(nombre);
    fs::create_dir_all(&root).expect("mkdir");
    (dir, root)
}

fn escribe(path: &Utf8Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("mkdir");
    }
    fs::write(path.as_std_path(), bytes).unwrap_or_else(|error| panic!("{path}: {error}"));
}

/// Archivos con sus bytes y carpetas con `None`. Una carpeta nueva se ve.
fn foto(root: &Utf8Path) -> BTreeMap<String, Option<Vec<u8>>> {
    let mut out = BTreeMap::new();
    recorrer(root, root, &mut out);
    out
}

fn recorrer(root: &Utf8Path, dir: &Utf8Path, out: &mut BTreeMap<String, Option<Vec<u8>>>) {
    for entry in fs::read_dir(dir.as_std_path()).unwrap_or_else(|error| panic!("{dir}: {error}")) {
        let entry = entry.unwrap_or_else(|error| panic!("{dir}: {error}"));
        let path = Utf8PathBuf::from_path_buf(entry.path())
            .unwrap_or_else(|path| panic!("nombre no utf-8 en el fixture: {}", path.display()));
        let relativo = path
            .strip_prefix(root)
            .expect("prefijo")
            .as_str()
            .replace('\\', "/");
        if path.is_dir() {
            out.insert(format!("{relativo}/"), None);
            recorrer(root, &path, out);
        } else {
            let bytes =
                fs::read(path.as_std_path()).unwrap_or_else(|error| panic!("{path}: {error}"));
            out.insert(relativo, Some(bytes));
        }
    }
}

fn ids_de_items(project: &Project) -> Vec<String> {
    project
        .shows
        .typed()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            item.as_valid()
                .and_then(|item| item.id.typed().map(ToOwned::to_owned))
        })
        .collect()
}

fn carpeta_de_freeshow() -> (tempfile::TempDir, Utf8PathBuf) {
    let (dir, root) = raiz("Datos");
    let shows = root.join(SHOWS_FOLDER);
    let bibles = root.join(BIBLES_FOLDER);
    let config = root.join(CONFIG_FOLDER);
    escribe(&shows.join("Welcome.show"), &fixture("show-welcome.show"));
    escribe(&shows.join("Ñandú.show"), &fixture("show-unicode.show"));
    escribe(
        &shows.join(".oculto.show"),
        br#"["oculto",{"name":"Oculto"}]"#,
    );
    escribe(
        &shows.join("~$Canto.show"),
        br#"["temp-office",{"name":"Temporal"}]"#,
    );
    escribe(&shows.join("notas.txt"), b"no es un show");
    escribe(&shows.join(".DS_Store"), b"basura");
    escribe(&shows.join("Canto.show.tmp-1"), b"temporal");
    escribe(&shows.join("Thumbs.db"), b"thumbs");
    escribe(&shows.join("Canto.show~"), b"backup");
    fs::create_dir_all(shows.join("carpeta.show")).expect("dir show");
    escribe(
        &shows.join("carpeta.show").join("adentro.show"),
        br#"["adentro",{"name":"Adentro"}]"#,
    );
    escribe(&bibles.join("Prueba.fsb"), &fixture("bible-mini.fsb"));
    escribe(&bibles.join("suelta.fsb"), &fixture("bible-bare.json"));
    escribe(&bibles.join("leeme.txt"), b"no es fsb");
    escribe(&config.join("projects.json"), &fixture("projects.json"));
    escribe(
        &config.join("settings_synced.json"),
        &fixture("settings-synced.json"),
    );
    escribe(&config.join("themes.json"), &fixture("themes.json"));
    escribe(&config.join("stage.json"), &fixture("stage.json"));
    escribe(&config.join("overlays.json"), &fixture("overlays.json"));
    escribe(&config.join("templates.json"), &fixture("templates.json"));
    escribe(&config.join("events.json"), &fixture("events.json"));
    escribe(&config.join("settings.json"), br#"{"language":"decoy"}"#);
    escribe(&config.join("notas.txt"), b"no es un store");
    escribe(
        &root.join("settings.json"),
        &fixture("settings-outputs.json"),
    );
    let mut startup = vec![0xEF, 0xBB, 0xBF];
    startup.extend_from_slice(
        br#"{"loaded":false,"dataPath":"C:\\Iglesia\\Datos","maximized":true,"disableHardwareAcceleration":null,"graphicsDevice":null,"churchAppsClientSecret":"secreto-de-prueba"}"#,
    );
    escribe(&root.join("config.json"), &startup);
    escribe(
        &root.join("shows.json"),
        br#"{"fantasma":{"name":"Fantasma"}}"#,
    );
    escribe(
        &root.join("ACCESS.json"),
        br#"{"token":"secreto-de-prueba"}"#,
    );
    (dir, root)
}

#[test]
fn lee_shows_biblias_proyectos_y_no_escribe() {
    let (_dir, root) = carpeta_de_freeshow();
    let antes = foto(&root);
    let data = open_root(&root).expect("abrir");

    let nombres: BTreeSet<&str> = data
        .list_shows()
        .iter()
        .map(|show| show.file_name.as_str())
        .collect();
    assert_eq!(
        nombres,
        BTreeSet::from([".oculto.show", "Welcome.show", "Ñandú.show", "~$Canto.show",])
    );
    let welcome = data
        .read_show(&ShowId::new("default").expect("id"))
        .expect("welcome");
    assert_eq!(welcome.name.as_deref(), Some("Welcome"));
    assert_eq!(welcome.file_name, "Welcome.show");
    assert!(welcome.diagnostics.is_empty());
    assert!(welcome.error.is_none());
    let cargado = data
        .load_show(&ShowId::new("default").expect("id"))
        .expect("árbol");
    assert!(cargado.compat.is_none());
    assert!(welcome.same_id.is_empty());

    let unicode = data
        .read_show(&ShowId::new("uni-1").expect("id"))
        .expect("unicode");
    assert_eq!(unicode.name.as_deref(), Some("Ñandú"));
    assert!(unicode.path.as_str().ends_with("Ñandú.show"));
    assert!(unicode.error.is_none());
    assert!(
        data.shows_named("Ñandú")
            .expect("nombre")
            .iter()
            .any(|show| show.id.as_ref().map(ShowId::as_str) == Some("uni-1"))
    );
    assert!(data.read_show(&ShowId::new("oculto").expect("id")).is_ok());
    assert!(
        data.read_show(&ShowId::new("temp-office").expect("id"))
            .is_ok()
    );
    assert!(matches!(
        data.read_show(&ShowId::new("fantasma").expect("id")),
        Err(StoreError::ShowNotFound { .. })
    ));
    assert!(matches!(
        data.read_show(&ShowId::new("adentro").expect("id")),
        Err(StoreError::ShowNotFound { .. })
    ));
    assert!(
        !data
            .list_shows()
            .iter()
            .any(|show| show.file_name == "notas.txt" || show.file_name == "Thumbs.db")
    );

    assert_eq!(data.list_bibles().len(), 2);
    let biblia = data.read_bible("biblia-prueba").expect("biblia");
    assert_eq!(biblia.file_name, "Prueba.fsb");
    assert!(biblia.error.is_none());
    assert_eq!(
        data.bibles_named("Texto de prueba").expect("nombre").len(),
        2
    );
    assert_eq!(data.bibles_named("Prueba").expect("tallo").len(), 1);
    assert_eq!(data.bibles_named("suelta").expect("tallo").len(), 1);
    assert!(data.bibles_named("suelta").expect("tallo")[0].id.is_none());

    let domingo = data.read_project("domingo").expect("proyecto");
    assert_eq!(domingo.name, Some("Domingo"));
    assert_eq!(
        ids_de_items(domingo.project),
        vec![
            "show-bienvenida".to_owned(),
            r"\\servidor\media\a.mp4".to_owned(),
            r"C:\Iglesia\niños\loop.mp4".to_owned(),
        ]
    );
    assert_eq!(data.projects_named("Domingo").len(), 1);
    assert!(matches!(
        data.read_project("no-esta"),
        Err(StoreError::ProjectNotFound { .. })
    ));

    let settings = data.settings().value().expect("settings de la raíz");
    let principal = settings.outputs.typed().expect("outputs")["principal"]
        .as_valid()
        .expect("principal");
    assert_eq!(
        principal.bounds.typed().expect("bounds").x.typed(),
        Some(&-1920)
    );

    let startup = data.startup_config().value().expect("config.json");
    assert_eq!(startup.data_path.as_deref(), Some(r"C:\Iglesia\Datos"));
    assert_eq!(startup.maximized, Some(true));
    assert_eq!(startup.loaded, Some(false));
    assert_eq!(startup.disable_hardware_acceleration, None);
    assert_eq!(startup.graphics_device, None);
    assert!(data.startup_config().diagnostics().is_empty());
    let volcado = format!("{data:?}");
    assert!(
        !volcado.contains("secreto-de-prueba"),
        "el secreto de config.json no se queda en el índice"
    );

    assert!(data.config().themes.value().is_some());
    assert!(data.config().stage.value().is_some());
    assert!(data.config().overlays.value().is_some());
    assert!(data.config().templates.value().is_some());
    assert!(data.config().events.value().is_some());
    assert!(data.config().synced_settings.value().is_some());
    assert!(data.non_utf8_paths().is_empty());
    assert_eq!(foto(&root), antes);
}

#[test]
fn un_archivo_roto_no_tira_la_carpeta() {
    let (_dir, root) = raiz("roto");
    let shows = root.join(SHOWS_FOLDER);
    escribe(&shows.join("roto.show"), b"{");
    escribe(&shows.join("cortado.show"), &fixture("show-truncated.show"));
    escribe(&shows.join("Welcome.show"), &fixture("show-welcome.show"));
    let config = root.join(CONFIG_FOLDER);
    escribe(&config.join("projects.json"), &fixture("projects.json"));
    escribe(&config.join("overlays.json"), b"{");
    let antes = foto(&root);

    let data = open_root(&root).expect("la carpeta abre igual");
    let cortado = data
        .read_show(&ShowId::new("trunc-1").expect("id"))
        .expect("índice");
    assert!(cortado.error.is_none());
    assert_eq!(cortado.name.as_deref(), Some("cortado"));
    let cargado = data
        .load_show(&ShowId::new("trunc-1").expect("id"))
        .expect("rescate");
    assert_eq!(cargado.compat, Some(CompatWarning::Truncated));

    let roto = data
        .list_shows()
        .iter()
        .find(|show| show.file_name == "roto.show")
        .expect("roto está en la lista");
    assert!(roto.id.is_none());
    assert!(matches!(roto.error, Some(FileFailure::Parse(_))));
    assert!(data.read_show(&ShowId::new("default").expect("id")).is_ok());
    assert!(data.read_project("domingo").is_ok());
    assert!(matches!(data.config().overlays, Document::Failed { .. }));
    assert_eq!(foto(&root), antes);
}

#[test]
fn ids_repetidos_no_se_reescriben() {
    let (_dir, root) = raiz("duplicados");
    let shows = root.join(SHOWS_FOLDER);
    let a = br#"["dup-1",{"name":"Primero"}]"#;
    let b = br#"["dup-1",{"name":"Segundo"}]"#;
    escribe(&shows.join("mismo-a.show"), a);
    escribe(&shows.join("mismo-b.show"), b);
    escribe(&shows.join("vacio-a.show"), br#"["",{"name":"Sin id"}]"#);
    escribe(
        &shows.join("vacio-b.show"),
        br#"["",{"name":"Otro vacio"}]"#,
    );
    let bibles = root.join(BIBLES_FOLDER);
    escribe(
        &bibles.join("una.fsb"),
        br#"["misma",{"name":"Una","books":[]}]"#,
    );
    escribe(
        &bibles.join("otra.fsb"),
        br#"["misma",{"name":"Otra","books":[]}]"#,
    );
    let antes = foto(&root);
    let data = open_root(&root).expect("abrir");

    let error = data
        .read_show(&ShowId::new("dup-1").expect("id"))
        .expect_err("id repetido");
    let StoreError::DuplicateShowId { paths, .. } = error else {
        panic!("se esperaba DuplicateShowId");
    };
    assert_eq!(paths.len(), 2);
    let registro = data
        .list_shows()
        .iter()
        .find(|show| show.file_name == "mismo-a.show")
        .expect("listado");
    assert_eq!(registro.same_id.len(), 2);
    assert!(
        registro
            .same_id
            .iter()
            .any(|path| path.as_str().ends_with("mismo-b.show"))
    );

    let vacios: Vec<_> = data
        .list_shows()
        .iter()
        .filter(|show| show.file_name.starts_with("vacio"))
        .collect();
    assert_eq!(vacios.len(), 2);
    assert!(
        vacios
            .iter()
            .all(|show| show.id.is_none() && show.same_id.is_empty())
    );

    let error = data.read_bible("misma").expect_err("biblia repetida");
    let StoreError::DuplicateBibleId { paths, .. } = error else {
        panic!("se esperaba DuplicateBibleId");
    };
    assert_eq!(paths.len(), 2);
    assert_eq!(foto(&root), antes);
}

const PROYECTO: &[u8] =
    br#"{"projects":{"local":{"name":"Local","shows":[{"id":"s1","type":"show","name":"Canto"}]}}}"#;

#[test]
fn las_secciones_que_faltan_no_tiran_la_raiz() {
    let (_dir, root) = raiz("faltan");
    let data = open_root(&root).expect("abre sin Shows, Bibles ni Config");
    assert!(data.list_shows().is_empty());
    assert!(data.list_bibles().is_empty());
    assert!(data.projects().is_missing());
    assert_eq!(data.diagnostics().len(), 3);
    for carpeta in [SHOWS_FOLDER, BIBLES_FOLDER, CONFIG_FOLDER] {
        let nota = data
            .diagnostics()
            .iter()
            .find(|nota| nota.path.file_name() == Some(carpeta))
            .unwrap_or_else(|| panic!("falta el diagnóstico de {carpeta}"));
        assert_eq!(nota.failure.kind, ErrorKind::NotFound);
    }

    let (_dir, root) = raiz("falta-shows");
    escribe(
        &root.join(BIBLES_FOLDER).join("libro.fsb"),
        br#"["b1",{"name":"Texto","books":[]}]"#,
    );
    escribe(&root.join(CONFIG_FOLDER).join("projects.json"), PROYECTO);
    let data = open_root(&root).expect("Shows ausente no tira el resto");
    assert!(data.list_shows().is_empty());
    assert!(data.load_bible("b1").is_ok());
    assert!(data.read_project("local").is_ok());
    assert_eq!(data.diagnostics().len(), 1);
    assert_eq!(data.diagnostics()[0].failure.kind, ErrorKind::NotFound);
    assert_eq!(data.diagnostics()[0].path.file_name(), Some(SHOWS_FOLDER));
}

#[test]
fn un_archivo_en_lugar_de_carpeta_no_tira_la_raiz() {
    for carpeta in [SHOWS_FOLDER, BIBLES_FOLDER, CONFIG_FOLDER] {
        let (_dir, root) = raiz(carpeta);
        escribe(&root.join(carpeta), b"no es carpeta");
        if carpeta != SHOWS_FOLDER {
            escribe(
                &root.join(SHOWS_FOLDER).join("canto.show"),
                br#"["s1",{"name":"Canto"}]"#,
            );
        }
        if carpeta != BIBLES_FOLDER {
            escribe(
                &root.join(BIBLES_FOLDER).join("libro.fsb"),
                br#"["b1",{"name":"Texto","books":[]}]"#,
            );
        }
        if carpeta != CONFIG_FOLDER {
            escribe(&root.join(CONFIG_FOLDER).join("projects.json"), PROYECTO);
        }
        let data = open_root(&root).unwrap_or_else(|error| panic!("{carpeta}: {error}"));
        assert_eq!(data.diagnostics().len(), 1, "{carpeta}");
        let nota = &data.diagnostics()[0];
        assert_eq!(nota.path.file_name(), Some(carpeta));
        assert_eq!(nota.failure.kind, ErrorKind::NotADirectory);
        assert_eq!(nota.failure.message, "no es una carpeta");
        if carpeta != SHOWS_FOLDER {
            assert!(data.load_show(&ShowId::new("s1").expect("id")).is_ok());
        } else {
            assert!(data.list_shows().is_empty());
        }
        if carpeta != BIBLES_FOLDER {
            assert!(data.load_bible("b1").is_ok());
        } else {
            assert!(data.list_bibles().is_empty());
        }
        if carpeta != CONFIG_FOLDER {
            assert!(data.read_project("local").is_ok());
        } else {
            assert!(data.projects().is_missing());
        }
    }
}

/// `chmod 000` en la raíz: `stat` cierra y `read_dir` no. `readFolder`
/// (`files.ts:60-68`) devuelve `[]`, así que `open_root` es `Ok`. El
/// diagnóstico de la raíz queda en `diagnostics()`. Si el proceso es root,
/// o el sistema ignora el modo, se sale sin afirmar.
#[cfg(unix)]
#[test]
fn una_raiz_sin_permisos_abre_y_deja_el_diagnostico() {
    use std::os::unix::fs::PermissionsExt;
    if corre_como_root() {
        return;
    }
    let (_dir, root) = raiz("cerrada");
    escribe(
        &root.join(SHOWS_FOLDER).join("canto.show"),
        br#"["s1",{"name":"Canto"}]"#,
    );
    let _restaurar = Restaurar(root.clone());
    let mut perms = fs::metadata(root.as_std_path())
        .expect("meta")
        .permissions();
    perms.set_mode(0o000);
    fs::set_permissions(root.as_std_path(), perms).expect("chmod");
    if fs::read_dir(root.as_std_path()).is_ok() {
        return;
    }
    let data = open_root(&root).expect("chmod 000 no es Err");
    assert!(data.list_shows().is_empty());
    let nota = data
        .diagnostics()
        .iter()
        .find(|nota| nota.path == data.path())
        .expect("falta el diagnóstico de la raíz");
    assert_eq!(nota.failure.kind, ErrorKind::PermissionDenied);
}

/// `readFolder` devuelve `[]` si no hay permiso. El test no corre como
/// `#[ignore]`: si el proceso es root, o el sistema ignora el modo, se sale
/// sin afirmar, porque `000` no llega a negar la lectura.
#[cfg(unix)]
#[test]
fn una_seccion_sin_permisos_no_tira_la_raiz() {
    use std::os::unix::fs::PermissionsExt;
    if corre_como_root() {
        return;
    }
    for carpeta in [SHOWS_FOLDER, BIBLES_FOLDER, CONFIG_FOLDER] {
        let (_dir, root) = raiz(carpeta);
        escribe(
            &root.join(SHOWS_FOLDER).join("canto.show"),
            br#"["s1",{"name":"Canto"}]"#,
        );
        escribe(
            &root.join(BIBLES_FOLDER).join("libro.fsb"),
            br#"["b1",{"name":"Texto","books":[]}]"#,
        );
        escribe(&root.join(CONFIG_FOLDER).join("projects.json"), PROYECTO);
        let dir = root.join(carpeta);
        let _restaurar = Restaurar(dir.clone());
        let mut perms = fs::metadata(dir.as_std_path())
            .unwrap_or_else(|error| panic!("{carpeta}: {error}"))
            .permissions();
        perms.set_mode(0o000);
        fs::set_permissions(dir.as_std_path(), perms)
            .unwrap_or_else(|error| panic!("{carpeta}: {error}"));
        if fs::read_dir(dir.as_std_path()).is_ok() {
            return;
        }
        let data = open_root(&root).unwrap_or_else(|error| panic!("{carpeta}: {error}"));
        let nota = data
            .diagnostics()
            .iter()
            .find(|nota| nota.path.file_name() == Some(carpeta))
            .unwrap_or_else(|| panic!("falta el diagnóstico de {carpeta}"));
        assert_eq!(nota.failure.kind, ErrorKind::PermissionDenied);
        if carpeta == SHOWS_FOLDER {
            assert!(data.list_shows().is_empty());
        } else {
            assert!(data.load_show(&ShowId::new("s1").expect("id")).is_ok());
        }
        if carpeta == BIBLES_FOLDER {
            assert!(data.list_bibles().is_empty());
        } else {
            assert!(data.load_bible("b1").is_ok());
        }
        if carpeta == CONFIG_FOLDER {
            assert!(data.projects().is_missing());
        } else {
            assert!(data.read_project("local").is_ok());
        }
    }
}

#[cfg(unix)]
fn corre_como_root() -> bool {
    let Ok(status) = fs::read_to_string("/proc/self/status") else {
        return false;
    };
    status
        .lines()
        .find_map(|line| {
            let rest = line.strip_prefix("Uid:")?;
            let effective = rest.split_whitespace().nth(1)?;
            Some(effective == "0")
        })
        .unwrap_or(false)
}

#[cfg(unix)]
struct Restaurar(Utf8PathBuf);

#[cfg(unix)]
impl Drop for Restaurar {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let Ok(meta) = fs::metadata(self.0.as_std_path()) else {
            return;
        };
        let mut perms = meta.permissions();
        perms.set_mode(0o755);
        let _ = fs::set_permissions(self.0.as_std_path(), perms);
    }
}

#[test]
fn la_raiz_tiene_que_ser_una_carpeta() {
    let dir = tempfile::tempdir().expect("temp");
    let archivo = Utf8PathBuf::from_path_buf(dir.path().to_path_buf())
        .expect("utf-8")
        .join("datos");
    fs::write(archivo.as_std_path(), b"archivo").expect("escribir");
    let error = open_root(&archivo).expect_err("archivo");
    assert!(matches!(error, StoreError::NotADirectory { .. }));

    let ausente = Utf8PathBuf::from_path_buf(dir.path().to_path_buf())
        .expect("utf-8")
        .join("no-existe-674e");
    let error = open_root(&ausente).expect_err("ausente");
    assert!(matches!(error, StoreError::NotFound { .. }));
}

#[test]
fn maximized_con_otro_tipo_avisa_y_queda_en_none() {
    let (_dir, root) = raiz("config");
    escribe(
        &root.join("config.json"),
        br#"{"maximized":"si","dataPath":12}"#,
    );
    let data = open_root(&root).expect("abre");
    let startup = data.startup_config();
    let Document::Loaded {
        value, diagnostics, ..
    } = startup
    else {
        panic!("config.json es JSON, el tipo mal no tira el archivo");
    };
    assert_eq!(value.maximized, None);
    assert_eq!(value.data_path, None);
    assert!(diagnostics.iter().any(|item| item.path == "maximized"));
    assert!(diagnostics.iter().any(|item| item.path == "dataPath"));
}

#[test]
fn el_item_conserva_la_tilde() {
    let (_dir, root) = raiz("tilde");
    escribe(
        &root.join(CONFIG_FOLDER).join("projects.json"),
        br#"{"projects":{"local":{"name":"Local","shows":[{"id":"~/loop.mp4","type":"video","name":"loop.mp4"}]}}}"#,
    );
    let data = open_root(&root).expect("abrir");
    let project = data.read_project("local").expect("proyecto");
    assert_eq!(ids_de_items(project.project), vec!["~/loop.mp4".to_owned()]);
}

#[cfg(unix)]
#[test]
fn un_symlink_roto_queda_en_la_lista() {
    let (_dir, root) = raiz("links");
    let shows = root.join(SHOWS_FOLDER);
    escribe(&shows.join("real.show"), br#"["real",{"name":"Real"}]"#);
    std::os::unix::fs::symlink("real.show", shows.join("alias.show")).expect("symlink");
    std::os::unix::fs::symlink("no-esta.show", shows.join("roto.show")).expect("roto");
    let data = open_root(&root).expect("abrir");
    let alias = data
        .list_shows()
        .iter()
        .find(|show| show.file_name == "alias.show")
        .expect("alias");
    assert_eq!(alias.id.as_ref().map(ShowId::as_str), Some("real"));
    assert!(alias.error.is_none());
    let roto = data
        .list_shows()
        .iter()
        .find(|show| show.file_name == "roto.show")
        .expect("roto");
    assert!(matches!(roto.error, Some(FileFailure::Io(_))));
    let error = data
        .read_show(&ShowId::new("real").expect("id"))
        .expect_err("el alias y el archivo tienen el mismo id");
    assert!(matches!(error, StoreError::DuplicateShowId { .. }));
}

/// Copia de `qa-fixtures/freeshow-real/FreeShow` (rama
/// `qa/freeshow-real-folder`, `3eb0ba59`). Cada caso muta su copia.
#[test]
fn reproducciones_de_qa_sobre_la_carpeta_real() {
    bom_sobre_welcome();
    seccion_como_archivo(CONFIG_FOLDER);
    seccion_como_archivo(SHOWS_FOLDER);
    seccion_como_archivo(BIBLES_FOLDER);
    #[cfg(unix)]
    shows_sin_permisos();
}

fn copia_arbol(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("mkdir");
    for entry in fs::read_dir(src).expect("leer") {
        let entry = entry.expect("entrada");
        let to = dst.join(entry.file_name());
        let kind = entry.file_type().expect("tipo");
        if kind.is_dir() {
            copia_arbol(&entry.path(), &to);
        } else if kind.is_file() {
            fs::copy(entry.path(), &to).expect("copiar");
        }
    }
}

fn copia_fixture() -> (tempfile::TempDir, Utf8PathBuf) {
    let src =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../qa-fixtures/freeshow-real/FreeShow");
    assert!(
        src.is_dir(),
        "falta el fixture de FreeShow en {}",
        src.display()
    );
    let dir = tempfile::tempdir().expect("temp");
    let root = Utf8PathBuf::from_path_buf(dir.path().join("FreeShow")).expect("utf-8");
    copia_arbol(&src, root.as_std_path());
    // `X.SHOW` y `B.FSB` son los mismos bytes con la extensión en mayúsculas.
    // En Windows el índice los abre y chocan de id con `Welcome.show` y el
    // `.fsb` real. Esos dos casos ya tienen test propio.
    let _ = fs::remove_file(root.join(SHOWS_FOLDER).join("X.SHOW").as_std_path());
    let _ = fs::remove_file(root.join(BIBLES_FOLDER).join("B.FSB").as_std_path());
    (dir, root)
}

fn poner_archivo(path: &Utf8Path) {
    fs::remove_dir_all(path.as_std_path()).expect("sacar carpeta");
    fs::write(path.as_std_path(), b"no es carpeta").expect("archivo");
}

fn nota_de_carpeta<'a>(data: &'a DataRoot, nombre: &str) -> &'a FolderDiagnostic {
    data.diagnostics()
        .iter()
        .find(|note| note.path.file_name() == Some(nombre))
        .unwrap_or_else(|| panic!("{nombre} no está en {:?}", data.diagnostics()))
}

fn assert_welcome(data: &DataRoot) {
    let id = ShowId::new("default").expect("id");
    let show = data.read_show(&id).expect("Welcome");
    assert!(show.path.as_str().ends_with("Welcome.show"));
    assert_eq!(show.name.as_deref(), Some("Welcome"));
    let loaded = data.load_show(&id).expect("carga Welcome");
    assert_eq!(loaded.file.id.as_str(), "default");
}

fn assert_biblia(data: &DataRoot) {
    let bible = data.read_bible("ba68940aaa8").expect("RV1909");
    assert!(bible.path.as_str().ends_with("RV1909 muestra.fsb"));
    data.load_bible("ba68940aaa8").expect("carga la biblia");
}

fn assert_proyectos(data: &DataRoot) {
    let example = data.read_project("default").expect("Example");
    assert_eq!(example.name, Some("Example"));
    let culto = data.read_project("96815fc992d").expect("culto");
    assert_eq!(culto.name, Some("Culto de prueba"));
}

fn bom_sobre_welcome() {
    let (_dir, root) = copia_fixture();
    let welcome =
        fs::read(root.join(SHOWS_FOLDER).join("Welcome.show").as_std_path()).expect("Welcome.show");
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(&welcome);
    escribe(&root.join(SHOWS_FOLDER).join("bom.show"), &bytes);
    let data = open_root(&root).expect("el BOM no tira la carpeta");
    let bom = data
        .list_shows()
        .iter()
        .find(|show| show.file_name == "bom.show")
        .expect("bom.show está en la lista");
    assert!(bom.id.is_none());
    assert!(bom.error.is_none());
    assert_eq!(bom.name.as_deref(), Some("bom"));
    assert!(
        bom.diagnostics.iter().any(|note| {
            note.kind == DiagnosticKind::LeadingBom && note.message.contains("files.ts:1377")
        }),
        "{:?}",
        bom.diagnostics
    );
    assert_welcome(&data);
    assert_biblia(&data);
    assert_proyectos(&data);
    assert!(data.diagnostics().is_empty());
}

fn seccion_como_archivo(nombre: &str) {
    let (_dir, root) = copia_fixture();
    poner_archivo(&root.join(nombre));
    let data = open_root(&root).expect("una sección que es archivo no tira la raíz");
    let nota = nota_de_carpeta(&data, nombre);
    assert_eq!(nota.failure.kind, ErrorKind::NotADirectory);
    assert_eq!(nota.failure.message, "no es una carpeta");
    match nombre {
        SHOWS_FOLDER => {
            assert!(data.list_shows().is_empty());
            assert_biblia(&data);
            assert_proyectos(&data);
        }
        BIBLES_FOLDER => {
            assert!(data.list_bibles().is_empty());
            assert_welcome(&data);
            assert_proyectos(&data);
        }
        CONFIG_FOLDER => {
            assert!(matches!(data.projects(), Document::Missing));
            assert_welcome(&data);
            assert_biblia(&data);
        }
        _ => panic!("sección {nombre}"),
    }
}

#[cfg(unix)]
fn shows_sin_permisos() {
    use std::os::unix::fs::PermissionsExt;
    if corre_como_root() {
        return;
    }
    let (_dir, root) = copia_fixture();
    let shows = root.join(SHOWS_FOLDER);
    let _restaurar = Restaurar(shows.clone());
    let mut perms = fs::metadata(shows.as_std_path())
        .expect("meta")
        .permissions();
    perms.set_mode(0o000);
    fs::set_permissions(shows.as_std_path(), perms).expect("chmod");
    if fs::read_dir(shows.as_std_path()).is_ok() {
        return;
    }
    let data = open_root(&root).expect("Shows sin permisos no tira la raíz");
    assert!(data.list_shows().is_empty());
    let nota = nota_de_carpeta(&data, SHOWS_FOLDER);
    assert_eq!(nota.failure.kind, ErrorKind::PermissionDenied);
    assert_biblia(&data);
    assert_proyectos(&data);
}

/// Carpeta real de FreeShow. `IH_FREESHOW_DATA` es el data path, sin pasos
/// extra: `Shows/`, `Bibles/` (la clave `scriptures` de `dataFolderNames`,
/// `src/electron/utils/files.ts:359` en `main`) y `Config/` con
/// `projects.json`. `settings.json` y `config.json` se leen si están en
/// esa raíz.
///
/// ```text
/// IH_FREESHOW_DATA=/ruta/al/data/path cargo test -p ih-store --test folder -- --ignored abre_una_carpeta_real_de_freeshow
/// ```
#[test]
#[ignore = "necesita IH_FREESHOW_DATA con una carpeta real de FreeShow"]
fn abre_una_carpeta_real_de_freeshow() {
    let raw = std::env::var("IH_FREESHOW_DATA")
        .unwrap_or_else(|_| panic!("IH_FREESHOW_DATA tiene que apuntar al data path de FreeShow"));
    let data = open_root(Utf8Path::new(&raw))
        .unwrap_or_else(|error| panic!("open_root sobre {raw} falló: {error}"));
    let _ = data.list_shows();
    let _ = data.list_bibles();
    let _ = data.list_projects();
    let _ = data.config();
}
