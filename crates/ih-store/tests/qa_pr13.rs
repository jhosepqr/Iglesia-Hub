//! QA del PR #13 (`cc3dc969`). No cambia la lógica de producto.
//!
//! El oráculo de `name` es `node`: `JSON.parse(text)[1].name`, el mismo
//! `JSON.parse` de `parseJSON` (`files.ts:1373-1390`).

use camino::{Utf8Path, Utf8PathBuf};
use ih_model::{Diagnostic, DiagnosticKind, Lenient, ParseError, Presence};
use ih_store::{
    BIBLES_FOLDER, FileFailure, LoadedBible, SHOWS_FOLDER, ShowId, StoreError, open_root,
};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;
use unicode_normalization::UnicodeNormalization;

fn temp_root(label: &str) -> (tempfile::TempDir, Utf8PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix(label)
        .tempdir()
        .expect("temp");
    let root = Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).expect("utf-8");
    fs::create_dir_all(root.join(SHOWS_FOLDER)).expect("shows");
    fs::create_dir_all(root.join(BIBLES_FOLDER)).expect("bibles");
    (dir, root)
}

fn write_at(root: &Utf8Path, folder: &str, file: &str, bytes: &[u8]) {
    fs::write(root.join(folder).join(file), bytes).expect(file);
}

fn node_name(json: &str) -> String {
    let script = r#"
const fs = require("fs");
const text = fs.readFileSync(0, "utf8");
try {
  const value = JSON.parse(text);
  const body = Array.isArray(value) ? value[1] : value;
  if (body === null || body === undefined || typeof body !== "object" || !Object.prototype.hasOwnProperty.call(body, "name")) {
    process.stdout.write("missing\n");
  } else if (typeof body.name === "string") {
    process.stdout.write("string " + JSON.stringify(body.name) + "\n");
  } else if (body.name === null) {
    process.stdout.write("null\n");
  } else if (typeof body.name === "number") {
    process.stdout.write("number " + JSON.stringify(body.name) + "\n");
  } else {
    process.stdout.write("other " + JSON.stringify(body.name) + "\n");
  }
} catch (error) {
  process.stdout.write("throw " + String(error && error.message) + "\n");
}
"#;
    let mut child = Command::new("node")
        .arg("-e")
        .arg(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("node");
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(json.as_bytes())
        .expect("escribir");
    drop(child.stdin.take());
    let output = child.wait_with_output().expect("esperar node");
    assert!(
        output.status.success(),
        "node: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("utf-8")
        .trim()
        .to_owned()
}

fn node_string(line: &str) -> Option<String> {
    let rest = line.strip_prefix("string ")?;
    serde_json::from_str(rest).ok()
}

fn presence_label(name: &Presence<Lenient<String>>) -> String {
    match name {
        Presence::Absent => "absent".to_owned(),
        Presence::Null => "null".to_owned(),
        Presence::Value(value) => match value.as_valid() {
            Some(text) => format!("str:{text}"),
            None => format!("raw:{}", value.raw_json().unwrap_or("")),
        },
    }
}

fn show_load_label(data: &ih_store::DataRoot, id: &str) -> String {
    let Some(id) = ShowId::new(id) else {
        return "err:id-vacio".to_owned();
    };
    match data.load_show(&id) {
        Ok(loaded) => presence_label(&loaded.file.show.name),
        Err(StoreError::ShowLoad { .. }) => "err:load".to_owned(),
        Err(error) => format!("err:{error}"),
    }
}

fn bible_load_label(data: &ih_store::DataRoot, id: &str) -> String {
    match data.load_bible(id) {
        Ok(loaded) => bible_label(&loaded),
        Err(StoreError::BibleLoad { .. }) => "err:load".to_owned(),
        Err(error) => format!("err:{error}"),
    }
}

fn bible_label(loaded: &LoadedBible) -> String {
    let bible = loaded.file.bible();
    let Some(bible) = bible.as_valid() else {
        return format!("bible-raw:{}", bible.raw_json().unwrap_or(""));
    };
    presence_label(&bible.name)
}

fn diag_has(diags: &[Diagnostic], kind: DiagnosticKind) -> bool {
    diags.iter().any(|note| note.kind == kind)
}

fn stem_of(file: &str) -> &str {
    file.rsplit_once('.').expect("extension").0
}

struct ShowCase {
    file: &'static str,
    id: &'static str,
    json: &'static str,
    /// `Last` sigue a JSON.parse si el name es un string no vacío.
    /// `Stem` es el tallo: el último name no es un string usable.
    /// `Stop` es el corte de un surrogate suelto: el índice no llega al último.
    expect: Expect,
}

enum Expect {
    Last,
    /// El índice usa el tallo. `load` es lo que devuelve `load_show`.
    /// `node` es la línea de `JSON.parse`.
    Stem {
        load: &'static str,
        node: &'static str,
    },
    /// Surrogate suelto en un `name` anterior: el índice corta.
    /// `JSON.parse` y `load_show` se quedan con el último string.
    SurrogateStopsEarly,
    /// Escape inválido: `JSON.parse` tira el archivo y el índice usa el tallo.
    BadEscape,
}

#[test]
fn qa_m24_shows_contra_json_parse() {
    let (_dir, root) = temp_root("qa-m24-show");
    let cases = [
        ShowCase {
            file: "s-dup.show",
            id: "s-dup",
            json: r#"["s-dup",{"name":"Primero","slides":{"a":{"name":"anidado"}},"name":"Segundo"}]"#,
            expect: Expect::Last,
        },
        ShowCase {
            file: "s-real-empty.show",
            id: "s-re",
            json: r#"["s-re",{"name":"Real","slides":{"a":{"name":"anidado"}},"name":""}]"#,
            expect: Expect::Stem {
                load: "str:",
                node: "string \"\"",
            },
        },
        ShowCase {
            file: "s-empty-real.show",
            id: "s-er",
            json: r#"["s-er",{"name":"","settings":{"name":"No"},"slides":{"s":{"name":"Diapo"}},"name":"Real"}]"#,
            expect: Expect::Last,
        },
        ShowCase {
            file: "s-num.show",
            id: "s-num",
            json: r#"["s-num",{"name":"Real","name":12}]"#,
            expect: Expect::Stem {
                load: "raw:12",
                node: "number 12",
            },
        },
        ShowCase {
            file: "s-null.show",
            id: "s-null",
            json: r#"["s-null",{"name":"Real","name":null}]"#,
            expect: Expect::Stem {
                load: "null",
                node: "null",
            },
        },
        ShowCase {
            file: "s-obj.show",
            id: "s-obj",
            json: r#"["s-obj",{"name":"Real","name":{"a":1}}]"#,
            expect: Expect::Stem {
                load: "raw:{\"a\":1}",
                node: "other {\"a\":1}",
            },
        },
        ShowCase {
            file: "s-nested.show",
            id: "s-nested",
            json: r#"["s-nested",{"settings":{"name":"Ajuste","activeLayout":"x"},"slides":{"s":{"name":"Diapo","items":[{"name":"otro"}]}}}]"#,
            expect: Expect::Stem {
                load: "absent",
                node: "missing",
            },
        },
        ShowCase {
            file: "s-nested-root.show",
            id: "s-nr",
            json: r#"["s-nr",{"settings":{"name":"Ajuste"},"slides":{"s":{"name":"Diapo"}},"name":"Raíz"}]"#,
            expect: Expect::Last,
        },
        ShowCase {
            file: "s-u.show",
            id: "s-u",
            json: r#"["s-u",{"name":"\u00e9"}]"#,
            expect: Expect::Last,
        },
        ShowCase {
            file: "s-pair.show",
            id: "s-pair",
            json: r#"["s-pair",{"name":"Alabanza \uD83D\uDE4C"}]"#,
            expect: Expect::Last,
        },
        ShowCase {
            file: "s-key.show",
            id: "s-key",
            json: r#"["s-key",{"na\u006de":"Ganador"}]"#,
            expect: Expect::Last,
        },
        ShowCase {
            file: "s-key-last.show",
            id: "s-kl",
            json: r#"["s-kl",{"name":"A","na\u006de":"B"}]"#,
            expect: Expect::Last,
        },
        ShowCase {
            file: "s-key-first.show",
            id: "s-kf",
            json: r#"["s-kf",{"na\u006de":"B","name":"A"}]"#,
            expect: Expect::Last,
        },
        ShowCase {
            file: "s-surr.show",
            id: "s-surr",
            json: r#"["s-surr",{"name":"\uD800","name":"Real"}]"#,
            expect: Expect::SurrogateStopsEarly,
        },
        ShowCase {
            file: "s-bad.show",
            id: "s-bad",
            json: r#"["s-bad",{"name":"\q","name":"Real"}]"#,
            expect: Expect::BadEscape,
        },
    ];
    for case in &cases {
        write_at(&root, SHOWS_FOLDER, case.file, case.json.as_bytes());
    }
    let data = open_root(&root).expect("abrir");
    let mut failures = Vec::new();
    for case in &cases {
        let node = node_name(case.json);
        let record = data
            .read_show(&ShowId::new(case.id).expect("id"))
            .unwrap_or_else(|error| panic!("{} no está en el índice: {error}", case.id));
        let index = record.name.clone();
        let load = show_load_label(&data, case.id);
        let fallback = diag_has(&record.diagnostics, DiagnosticKind::NameFallback);
        let stem = stem_of(case.file);
        let ok = match case.expect {
            Expect::Last => match node_string(&node) {
                Some(value) => {
                    !value.is_empty()
                        && index.as_deref() == Some(value.as_str())
                        && load == format!("str:{value}")
                        && !fallback
                        && record.error.is_none()
                }
                None => false,
            },
            Expect::Stem {
                load: expected_load,
                node: expected_node,
            } => {
                index.as_deref() == Some(stem)
                    && load == expected_load
                    && node == expected_node
                    && !fallback
                    && record.error.is_none()
            }
            Expect::SurrogateStopsEarly => {
                node_string(&node).as_deref() == Some("Real")
                    && index.as_deref() == Some(stem)
                    && fallback
                    && load == "str:Real"
                    && record.id.as_ref().is_some_and(|id| id.as_str() == case.id)
                    && record.diagnostics.iter().any(|note| {
                        note.kind == DiagnosticKind::NameFallback
                            && note.message.contains("rechaza el archivo")
                    })
            }
            Expect::BadEscape => {
                node.starts_with("throw")
                    && index.as_deref() == Some(stem)
                    && fallback
                    && load == "err:load"
                    && record.id.as_ref().is_some_and(|id| id.as_str() == case.id)
            }
        };
        if !ok {
            failures.push(format!(
                "{} index={index:?} load={load} node={node} fallback={fallback} diags={:?}",
                case.file,
                record
                    .diagnostics
                    .iter()
                    .map(|note| note.kind)
                    .collect::<Vec<_>>()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

struct BibleCase {
    file: &'static str,
    id: &'static str,
    json: &'static str,
    index: &'static str,
    load: &'static str,
}

#[test]
fn qa_fsb_name_antes_despues_y_partido_por_books() {
    let (_dir, root) = temp_root("qa-fsb");
    let cases = [
        BibleCase {
            file: "b-before.fsb",
            id: "b-before",
            json: r#"["b-before",{"name":"Uno","books":[{"name":"Genesis"}]}]"#,
            index: "Uno",
            load: "str:Uno",
        },
        BibleCase {
            file: "b-after.fsb",
            id: "b-after",
            json: r#"["b-after",{"copyright":"x","books":[{"name":"Genesis"}],"name":"Tarde"}]"#,
            // Desde 640cc4fa el índice no entra a `books` aunque no haya
            // `name` todavía. "Tarde" lo ve `load_bible`.
            index: "b-after",
            load: "str:Tarde",
        },
        BibleCase {
            file: "b-two.fsb",
            id: "b-two",
            json: r#"["b-two",{"name":"Uno","name":"Dos","books":[{"name":"Genesis"}]}]"#,
            index: "Dos",
            load: "str:Dos",
        },
        BibleCase {
            file: "b-split.fsb",
            id: "b-split",
            json: r#"["b-split",{"name":"Uno","books":[{"name":"Genesis"}],"name":"Dos"}]"#,
            index: "Uno",
            load: "str:Dos",
        },
        BibleCase {
            file: "b-empty-last.fsb",
            id: "b-empty-last",
            json: r#"["b-empty-last",{"name":"Real","books":[],"name":""}]"#,
            index: "Real",
            load: "str:",
        },
        BibleCase {
            file: "b-empty-first.fsb",
            id: "b-empty-first",
            json: r#"["b-empty-first",{"name":"","books":[{"name":"Genesis"}],"name":"Real"}]"#,
            // `""` borra el name y `books` corta. "Real" queda para la carga.
            index: "b-empty-first",
            load: "str:Real",
        },
    ];
    for case in &cases {
        write_at(&root, BIBLES_FOLDER, case.file, case.json.as_bytes());
    }
    let before = tree_sha256(root.as_std_path());
    let data = open_root(&root).expect("abrir");
    let after = tree_sha256(root.as_std_path());
    assert_eq!(before, after, "open_root escribió en el árbol");
    let mut failures = Vec::new();
    for case in &cases {
        let node = node_name(case.json);
        let record = data
            .read_bible(case.id)
            .unwrap_or_else(|error| panic!("{}: {error}", case.id));
        let load = bible_load_label(&data, case.id);
        let index = record.name.as_deref();
        if index != Some(case.index) || load != case.load {
            failures.push(format!(
                "{} index={index:?} load={load} node={node} esperado index={} load={}",
                case.file, case.index, case.load
            ));
        }
        eprintln!(
            "FSB {} index={} load={load} node={node}",
            case.file,
            index.unwrap_or("-")
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn qa_bom_y_archivos_cortos() {
    let (_dir, root) = temp_root("qa-bom");
    let shows = root.join(SHOWS_FOLDER);
    let samples: &[(&str, &[u8])] = &[
        ("cero.show", b""),
        ("uno.show", b"["),
        ("dos.show", b"[]"),
        ("tres.show", b"[{]"),
        ("ef.show", &[0xEF]),
        ("efbb.show", &[0xEF, 0xBB]),
        ("efbb00.show", &[0xEF, 0xBB, 0x00]),
        ("bom.show", &[0xEF, 0xBB, 0xBF]),
    ];
    for (name, bytes) in samples {
        fs::write(shows.join(name), bytes).expect(name);
    }
    let mut con_json = vec![0xEF, 0xBB, 0xBF];
    con_json.extend_from_slice(br#"["bomjson",{"name":"Canto","name":"Otro"}]"#);
    fs::write(shows.join("bomjson.show"), &con_json).expect("bomjson");
    let data = open_root(&root).expect("abrir");
    let by_name = |name: &str| {
        data.list_shows()
            .iter()
            .find(|show| show.file_name == name)
            .unwrap_or_else(|| panic!("falta {name}"))
    };
    assert_parse(by_name("cero.show"), |error| {
        matches!(error, ParseError::Empty { .. })
    });
    assert_parse(by_name("uno.show"), |error| {
        matches!(error, ParseError::Syntax { .. })
    });
    assert_parse(by_name("dos.show"), |error| {
        matches!(error, ParseError::NotTuple { .. })
    });
    assert_parse(by_name("tres.show"), |error| {
        matches!(error, ParseError::NotTuple { .. })
    });
    assert_parse(by_name("ef.show"), |error| {
        matches!(error, ParseError::Syntax { .. })
    });
    assert_parse(by_name("efbb.show"), |error| {
        matches!(error, ParseError::Syntax { .. })
    });
    assert_parse(by_name("efbb00.show"), |error| {
        matches!(error, ParseError::Syntax { .. })
    });
    for name in ["bom.show", "bomjson.show"] {
        let show = by_name(name);
        assert!(show.id.is_none(), "{name}");
        assert!(show.error.is_none(), "{name}: {:?}", show.error);
        assert_eq!(show.name.as_deref(), Some(stem_of(name)), "{name}");
        assert!(
            diag_has(&show.diagnostics, DiagnosticKind::LeadingBom),
            "{name}: {:?}",
            show.diagnostics
        );
    }
    assert!(matches!(
        data.load_show(&ShowId::new("bomjson").expect("id")),
        Err(StoreError::ShowNotFound { .. })
    ));
}

fn assert_parse(show: &ih_store::ShowRecord, pred: impl FnOnce(&ParseError) -> bool) {
    assert!(
        !diag_has(&show.diagnostics, DiagnosticKind::LeadingBom),
        "{} no es BOM: {:?}",
        show.file_name,
        show.diagnostics
    );
    match &show.error {
        Some(FileFailure::Parse(error)) if pred(error) => {}
        other => panic!("{}: {other:?}", show.file_name),
    }
    assert_eq!(show.name.as_deref(), Some(stem_of(&show.file_name)));
    assert!(show.id.is_none());
}

#[test]
fn qa_openat_marca_unico_show() {
    let (_dir, root) = temp_root("qa-openat");
    write_at(
        &root,
        SHOWS_FOLDER,
        "unico.show",
        br#"["unico",{"name":"Primero","slides":{"a":{"name":"anidado"}},"name":"Segundo"}]"#,
    );
    let mut bom = vec![0xEF, 0xBB, 0xBF];
    bom.extend_from_slice(br#"["bom",{"name":"Canto"}]"#);
    write_at(&root, SHOWS_FOLDER, "con-bom.show", &bom);
    let marker = std::env::temp_dir().join("qa-openat-root.txt");
    fs::write(&marker, root.as_str()).expect("path");
    let data = open_root(&root).expect("abrir");
    let show = data
        .read_show(&ShowId::new("unico").expect("id"))
        .expect("unico");
    assert_eq!(show.name.as_deref(), Some("Segundo"));
    let listed = data
        .list_shows()
        .iter()
        .find(|show| show.file_name == "con-bom.show")
        .expect("bom");
    assert!(diag_has(&listed.diagnostics, DiagnosticKind::LeadingBom));
    assert!(listed.id.is_none());
}

fn proc_u64(path: &str, prefix: &str) -> u64 {
    let text = fs::read_to_string(path).expect(path);
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(prefix) {
            return rest.split_whitespace().next().unwrap().parse().unwrap();
        }
    }
    panic!("sin {prefix} en {path}");
}

fn rchar() -> u64 {
    proc_u64("/proc/self/io", "rchar:")
}

fn hwm_kib() -> u64 {
    proc_u64("/proc/self/status", "VmHWM:")
}

fn write_filled(path: &Path, head: &str, fill: usize, tail: &str) {
    let mut file = File::create(path).expect("crear");
    file.write_all(head.as_bytes()).expect("head");
    let chunk = vec![b'a'; 8192];
    let mut left = fill;
    while left > 0 {
        let n = left.min(chunk.len());
        file.write_all(&chunk[..n]).expect("fill");
        left -= n;
    }
    file.write_all(tail.as_bytes()).expect("tail");
}

struct RssSample {
    name: String,
    rchar: u64,
    hwm_kib: u64,
    hash_igual: bool,
}

fn measure_one(bible: bool, metrics: bool) -> RssSample {
    let (_dir, root) = temp_root(if bible { "qa-rss-b" } else { "qa-rss-s" });
    let fill = 8 * 1024 * 1024;
    if bible {
        write_filled(
            root.join(BIBLES_FOLDER).join("b-huge.fsb").as_std_path(),
            r#"["b-huge",{"name":"Uno","books":""#,
            fill,
            r#"","name":"NoDebe"}]"#,
        );
    } else {
        write_filled(
            root.join(SHOWS_FOLDER).join("s-huge.show").as_std_path(),
            r#"["s-huge",{"name":"Primero","blob":""#,
            fill,
            r#"","name":"Despues"}]"#,
        );
    }
    let before_hash = tree_sha256(root.as_std_path());
    let (hwm0, rchar0) = if metrics {
        (hwm_kib(), rchar())
    } else {
        (0, 0)
    };
    let data = open_root(&root).expect("abrir");
    let (hwm1, rchar1) = if metrics {
        (hwm_kib(), rchar())
    } else {
        (0, 0)
    };
    let name = if bible {
        data.read_bible("b-huge")
            .expect("biblia")
            .name
            .clone()
            .unwrap_or_default()
    } else {
        data.read_show(&ShowId::new("s-huge").expect("id"))
            .expect("show")
            .name
            .clone()
            .unwrap_or_default()
    };
    let after_hash = tree_sha256(root.as_std_path());
    RssSample {
        name,
        rchar: rchar1.saturating_sub(rchar0),
        hwm_kib: hwm1.saturating_sub(hwm0),
        hash_igual: before_hash == after_hash,
    }
}

fn rss_child() {
    let bible = measure_one(true, true);
    let show = measure_one(false, true);
    let line = format!(
        "bible_name={} bible_rchar={} bible_hwm_kib={} show_name={} show_rchar={} show_hwm_kib={} hash_igual={}",
        bible.name,
        bible.rchar,
        bible.hwm_kib,
        show.name,
        show.rchar,
        show.hwm_kib,
        bible.hash_igual && show.hash_igual
    );
    eprintln!("{line}");
    fs::create_dir_all("/tmp/qa-logs").ok();
    fs::write("/tmp/qa-logs/rss.txt", &line).ok();
    assert!(bible.hash_igual && show.hash_igual);
    assert_eq!(bible.name, "Uno", "el índice no tenía que leer books");
    assert_eq!(show.name, "Despues");
    assert!(
        bible.rchar < 512 * 1024,
        "leyó books entero: {} bytes",
        bible.rchar
    );
    assert!(
        show.rchar > 7_000_000,
        "no recorrió el campo de 8 MiB: {}",
        show.rchar
    );
    assert!(
        bible.hwm_kib < 2048,
        "RSS de la biblia subió {} KiB",
        bible.hwm_kib
    );
    assert!(
        show.hwm_kib < 2048,
        "RSS del show subió {} KiB",
        show.hwm_kib
    );
}

#[test]
fn qa_rss_campo_enorme() {
    if !cfg!(target_os = "linux") {
        let bible = measure_one(true, false);
        let show = measure_one(false, false);
        assert!(bible.hash_igual && show.hash_igual);
        assert_eq!(bible.name, "Uno", "el índice no tenía que leer books");
        assert_eq!(show.name, "Despues");
        return;
    }
    if std::env::var_os("QA_RSS_CHILD").is_some() {
        rss_child();
        return;
    }
    let output = Command::new(std::env::current_exe().expect("exe"))
        .env("QA_RSS_CHILD", "1")
        .args(["qa_rss_campo_enorme", "--exact", "--test-threads=1"])
        .output()
        .expect("hijo");
    eprintln!("{}", String::from_utf8_lossy(&output.stderr));
    assert!(
        output.status.success(),
        "hijo {}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout)
    );
}

fn tree_sha256(root: &Path) -> String {
    let script = r#"
import hashlib, os, sys
root = sys.argv[1]
digest = hashlib.sha256()
for dirpath, dirs, files in os.walk(root):
    dirs.sort()
    for name in sorted(files):
        path = os.path.join(dirpath, name)
        rel = os.path.relpath(path, root).replace(os.sep, "/")
        digest.update(rel.encode())
        digest.update(b"\0")
        with open(path, "rb") as handle:
            digest.update(handle.read())
        digest.update(b"\0")
print(digest.hexdigest())
"#;
    let output = Command::new("python3")
        .arg("-c")
        .arg(script)
        .arg(root)
        .output()
        .expect("python");
    assert!(output.status.success());
    String::from_utf8(output.stdout)
        .expect("utf-8")
        .trim()
        .to_owned()
}

fn newest_mtime(root: &Path) -> SystemTime {
    let mut newest = SystemTime::UNIX_EPOCH;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("dir") {
            let entry = entry.expect("entry");
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let modified = entry.metadata().expect("meta").modified().expect("mtime");
            if modified > newest {
                newest = modified;
            }
        }
    }
    newest
}

#[test]
fn qa_fixture_real_no_cambia_el_arbol() {
    let root =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../qa-fixtures/freeshow-real/FreeShow");
    let utf8 = Utf8PathBuf::from_path_buf(root.clone()).expect("utf-8");
    let before = tree_sha256(&root);
    let mtime = newest_mtime(&root);
    let data = open_root(&utf8).expect("fixture");
    let after = tree_sha256(&root);
    assert_eq!(before, after);
    assert_eq!(newest_mtime(&root), mtime);

    let shows: Vec<_> = data.list_shows().iter().collect();
    let bibles: Vec<_> = data.list_bibles().iter().collect();
    let names: Vec<&str> = shows.iter().map(|show| show.file_name.as_str()).collect();
    // Git en un volumen sin distinción de mayúsculas deja un solo archivo
    // de la pareja A.show / a.show. En Linux están los dos.
    let ambos = names.contains(&"A.show") && names.contains(&"a.show");
    if cfg!(target_os = "linux") && ambos {
        assert_eq!(
            before,
            "b4dc9e8c34abba2d7bd5698ab0aa146c94f0679e15a708358e0abb3d556b3790"
        );
    }
    assert!(
        names.contains(&"A.show") || names.contains(&"a.show"),
        "{names:?}"
    );
    assert_eq!(shows.len(), if ambos { 8 } else { 7 }, "{names:?}");
    assert_eq!(bibles.len(), 2);
    assert!(
        shows
            .iter()
            .all(|show| show.file_name != "algo.show.tmp-123")
    );

    let equis = shows
        .iter()
        .find(|show| show.file_name == "X.SHOW")
        .expect("X.SHOW");
    let show_reopens = equis.path.with_extension("show").is_file();
    assert_eq!(equis.id.is_some(), show_reopens);
    assert_eq!(
        diag_has(&equis.diagnostics, DiagnosticKind::ShowCase),
        !show_reopens
    );
    assert_eq!(
        equis.name.as_deref(),
        Some(if show_reopens { "Welcome" } else { "X" })
    );

    let welcome = shows
        .iter()
        .find(|show| show.file_name == "Welcome.show")
        .expect("Welcome");
    assert_eq!(welcome.id.as_ref().map(ShowId::as_str), Some("default"));
    assert_eq!(welcome.name.as_deref(), Some("Welcome"));

    if ambos {
        let mayus = shows
            .iter()
            .find(|show| show.file_name == "A.show")
            .expect("A");
        let minus = shows
            .iter()
            .find(|show| show.file_name == "a.show")
            .expect("a");
        assert!(mayus.id.is_some() && minus.id.is_some());
        assert_ne!(
            mayus.id.as_ref().map(ShowId::as_str),
            minus.id.as_ref().map(ShowId::as_str)
        );
    }

    let biblia_mayus = bibles
        .iter()
        .find(|bible| bible.file_name == "B.FSB")
        .expect("B.FSB");
    let bible_reopens = biblia_mayus.path.with_extension("fsb").is_file();
    assert_eq!(biblia_mayus.id.is_some(), bible_reopens);
    assert_eq!(
        diag_has(&biblia_mayus.diagnostics, DiagnosticKind::ScriptureCase),
        !bible_reopens
    );
    assert_eq!(
        biblia_mayus.name.as_deref(),
        Some(if bible_reopens { "RV1909 muestra" } else { "B" })
    );

    let rv = bibles
        .iter()
        .find(|bible| bible.file_name == "RV1909 muestra.fsb")
        .expect("rv");
    assert_eq!(rv.id.as_deref(), Some("ba68940aaa8"));
    assert_eq!(rv.name.as_deref(), Some("RV1909 muestra"));

    let oculto = shows
        .iter()
        .find(|show| show.file_name == ".oculto.show")
        .expect("oculto");
    let cancion = shows
        .iter()
        .find(|show| show.file_name.nfc().eq("CANCIÓN ALELUYA.show".chars()))
        .expect("cancion");
    assert_eq!(
        oculto.id.as_ref().map(ShowId::as_str),
        cancion.id.as_ref().map(ShowId::as_str)
    );
    assert!(matches!(
        data.read_show(oculto.id.as_ref().expect("id")),
        Err(StoreError::DuplicateShowId { .. })
    ));

    let projects: Vec<_> = data
        .list_projects()
        .iter()
        .map(|project| project.name.unwrap_or("").to_owned())
        .collect();
    assert!(
        projects.iter().any(|name| name == "Example"),
        "{projects:?}"
    );
    assert!(
        projects.iter().any(|name| name == "Culto de prueba"),
        "{projects:?}"
    );
}
