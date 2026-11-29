//! `open_root` sobre 3000 shows y 5 biblias del tamaño del bench de `ih-model`.
//!
//! El proceso que mide no genera los archivos: así el RSS es el de la lectura.
//!
//! ```text
//! cargo bench -p ih-store --bench open_root --locked
//! ```

use camino::{Utf8Path, Utf8PathBuf};
use ih_store::{BIBLES_FOLDER, SHOWS_FOLDER, open_root};
use std::hint::black_box;
use std::io::Write;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

const SHOWS: usize = 3000;
const BIBLES: usize = 5;
const OPEN_SAMPLES: usize = 21;
const BOOKS: u64 = 66;
const CHAPTERS_PER_BOOK: u64 = 18;
const VERSES_PER_CHAPTER: u64 = 26;
const VERSE: &str = "El ensayo del río llevó la canción hasta la lámpara, y nadie copió el párrafo. La ñandú miró el número dos y siguió de largo por la orilla. ";

fn main() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--medir") {
        let dir = args.next().expect("falta la carpeta");
        measure(&Utf8PathBuf::from(dir));
        return;
    }
    let temp = tempfile::tempdir().expect("temp");
    let root = Utf8PathBuf::from_path_buf(temp.path().to_path_buf()).expect("utf-8");
    generate(&root);
    let exe = std::env::current_exe().expect("exe");
    let output = Command::new(exe)
        .arg("--medir")
        .arg(root.as_str())
        .output()
        .expect("medir");
    if !output.status.success() {
        eprintln!("{}", String::from_utf8_lossy(&output.stderr));
        std::process::exit(output.status.code().unwrap_or(1));
    }
    print!("{}", String::from_utf8_lossy(&output.stdout));
    println!("commit={}", git_head());
    println!("maquina={}", machine());
}

fn measure(root: &Utf8Path) {
    let before = hwm_kib();
    let warmup = open_root(root).expect("warmup");
    black_box(warmup.list_shows().len());
    drop(warmup);
    let mut samples = Vec::with_capacity(OPEN_SAMPLES);
    for _ in 0..OPEN_SAMPLES {
        let started = Instant::now();
        let data = open_root(root).expect("abrir");
        black_box(data.list_shows().len());
        black_box(data.list_bibles().len());
        samples.push(started.elapsed().as_secs_f64() * 1_000.0);
        drop(data);
    }
    samples.sort_by(f64::total_cmp);
    let after_open = hwm_kib();
    let data = open_root(root).expect("cargar");
    let show_id = data
        .list_shows()
        .iter()
        .find_map(|show| show.id.clone())
        .expect("show");
    let bible_id = data
        .list_bibles()
        .iter()
        .find_map(|bible| bible.id.clone())
        .expect("biblia");
    let started = Instant::now();
    let show = data.load_show(&show_id).expect("load show");
    let show_ms = started.elapsed().as_secs_f64() * 1_000.0;
    black_box(&show.file);
    let started = Instant::now();
    let bible = data.load_bible(&bible_id).expect("load biblia");
    let bible_ms = started.elapsed().as_secs_f64() * 1_000.0;
    black_box(&bible.file);
    let after_load = hwm_kib();
    let median = samples[OPEN_SAMPLES / 2];
    let p95 = samples[OPEN_SAMPLES * 95 / 100];
    println!("shows={}", data.list_shows().len());
    println!("biblias={}", data.list_bibles().len());
    println!(
        "open_ms_min={:.1} open_ms_mediana={median:.1} open_ms_p95={p95:.1} open_ms_max={:.1}",
        samples[0],
        samples[OPEN_SAMPLES - 1]
    );
    println!("load_show_ms={show_ms:.1}");
    println!("load_bible_ms={bible_ms:.1}");
    println!("hwm_antes_kib={}", fmt_kib(before));
    println!("hwm_open_kib={}", fmt_kib(after_open));
    println!("hwm_load_kib={}", fmt_kib(after_load));
}

fn fmt_kib(value: Option<u64>) -> String {
    value
        .map(|kib| kib.to_string())
        .unwrap_or_else(|| "-".to_owned())
}

fn generate(root: &Utf8Path) {
    let shows = root.join(SHOWS_FOLDER);
    let bibles = root.join(BIBLES_FOLDER);
    std::fs::create_dir_all(shows.as_std_path()).expect("shows");
    std::fs::create_dir_all(bibles.as_std_path()).expect("bibles");
    for index in 0..SHOWS {
        let path = shows.join(format!("canto-{index:04}.show"));
        write_file(path.as_std_path(), show_bytes(index).as_bytes());
    }
    for index in 0..BIBLES {
        let id = format!("ensayo-{index}");
        let path = bibles.join(format!("{id}.fsb"));
        let bytes = bible_bytes(&id);
        println!("fsb_bytes={}:{}", id, bytes.len());
        write_file(path.as_std_path(), &bytes);
    }
}

fn write_file(path: &Path, bytes: &[u8]) {
    let mut file = std::fs::File::create(path).expect("crear");
    file.write_all(bytes).expect("escribir");
}

fn show_bytes(index: usize) -> String {
    let name = format!("Canción {index} ñ");
    let name_json = serde_json::to_string(&name).expect("nombre");
    let slide = r#"{"group":"","items":[{"lines":[{"text":[{"value":"Estrofa del ensayo, río y lámpara.","style":"font-size: 80px"}]}]}]}"#;
    format!(
        r#"["s{index}",{{"name":{name_json},"category":"song","slides":{{"a":{slide},"b":{slide},"c":{slide}}},"layouts":{{"default":{{"name":"Default","slides":[{{"id":"a"}}]}}}},"meta":{{}}}}]"#
    )
}

fn bible_bytes(id: &str) -> Vec<u8> {
    let mut out = format!(r#"["{id}",{{"name":"Ensayo {id}","books":["#);
    for book in 1..=BOOKS {
        if book > 1 {
            out.push(',');
        }
        out.push_str(r#"{"number":"#);
        out.push_str(&book.to_string());
        out.push_str(r#","name":"Libro "#);
        out.push_str(&book.to_string());
        out.push_str(r#"","chapters":["#);
        for chapter in 1..=CHAPTERS_PER_BOOK {
            if chapter > 1 {
                out.push(',');
            }
            out.push_str(r#"{"number":"#);
            out.push_str(&chapter.to_string());
            out.push_str(r#","verses":["#);
            for verse in 1..=VERSES_PER_CHAPTER {
                if verse > 1 {
                    out.push(',');
                }
                out.push_str(r#"{"number":"#);
                out.push_str(&verse.to_string());
                out.push_str(r#","text":""#);
                out.push_str(VERSE);
                out.push_str(r#""}"#);
            }
            out.push_str("]}");
        }
        out.push_str("]}");
    }
    out.push_str("]}]");
    out.into_bytes()
}

fn hwm_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        let Some(rest) = line.strip_prefix("VmHWM:") else {
            continue;
        };
        return rest.split_whitespace().next()?.parse().ok();
    }
    None
}

fn git_head() -> String {
    Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|hash| hash.trim().to_owned())
        .unwrap_or_else(|| "desconocido".to_owned())
}

fn machine() -> String {
    let cpu = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let model = cpu
        .lines()
        .find_map(|line| line.strip_prefix("model name\t: "))
        .unwrap_or("cpu desconocida");
    let mem = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let total = mem
        .lines()
        .find_map(|line| line.strip_prefix("MemTotal:"))
        .map(str::trim)
        .unwrap_or("?");
    let uname = Command::new("uname")
        .args(["-srm"])
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .unwrap_or_default();
    format!("{model}; MemTotal {total}; {}", uname.trim())
}
