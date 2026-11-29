//! Mide `parse_bible` sobre un `.fsb` inventado del tamaño de una biblia.
//!
//! 66 libros, unos 31 000 versículos y alrededor de 5 MB, con texto en
//! Unicode. No es un texto bíblico: es una frase de ensayo repetida.
//!
//! ```text
//! cargo bench -p ih-model --bench bible_parse
//! ```

use ih_model::{BibleFile, parse_bible};
use std::hint::black_box;
use std::time::Instant;

const BOOKS: u64 = 66;
const CHAPTERS_PER_BOOK: u64 = 18;
const VERSES_PER_CHAPTER: u64 = 26;
const VERSE: &str = "El ensayo del río llevó la canción hasta la lámpara, y nadie copió el párrafo. La ñandú miró el número dos y siguió de largo por la orilla. ";
const SAMPLES: usize = 21;

fn main() {
    let bytes = generate();
    let verses = BOOKS * CHAPTERS_PER_BOOK * VERSES_PER_CHAPTER;
    let before = hwm_kib();
    let started = Instant::now();
    let warmup = parse_bible(&bytes).expect("warmup");
    let first_ms = started.elapsed().as_secs_f64() * 1_000.0;
    let counted = count_verses(&warmup.value);
    let diagnostics = warmup.diagnostics.len();
    drop(warmup);
    let mut samples = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let started = Instant::now();
        let parsed = parse_bible(&bytes).expect("parse");
        let elapsed = started.elapsed();
        black_box(count_verses(&parsed.value));
        samples.push(elapsed.as_secs_f64() * 1_000.0);
    }
    samples.sort_by(f64::total_cmp);
    let after = hwm_kib();
    // Rango más cercano: el índice es ceil(p * n) - 1.
    let p95 = samples[SAMPLES * 95 / 100];
    let median = samples[SAMPLES / 2];
    println!("bytes={}", bytes.len());
    println!("libros={BOOKS}");
    println!("versiculos_generados={verses}");
    println!("versiculos_leidos={counted}");
    println!("diagnosticos={diagnostics}");
    println!("hwm_antes_kib={before}");
    println!("hwm_despues_kib={after}");
    println!("maquina={}", machine());
    println!("ms_primera={first_ms:.1}");
    println!(
        "ms_min={:.1} ms_mediana={median:.1} ms_p95={p95:.1} ms_max={:.1}",
        samples[0],
        samples[SAMPLES - 1]
    );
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
    let uname = std::process::Command::new("uname")
        .args(["-srm"])
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .unwrap_or_default();
    format!("{model}; MemTotal {total}; {}", uname.trim())
}

fn generate() -> Vec<u8> {
    let mut out = String::from(r#"["ensayo",{"name":"Ensayo","books":["#);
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

fn count_verses(file: &BibleFile) -> usize {
    let Some(bible) = file.bible().as_valid() else {
        return 0;
    };
    let Some(books) = bible.books.typed() else {
        return 0;
    };
    let mut total = 0;
    for book in books {
        let Some(book) = book.as_valid() else {
            continue;
        };
        let Some(chapters) = book.chapters.typed() else {
            continue;
        };
        for chapter in chapters {
            let Some(chapter) = chapter.as_valid() else {
                continue;
            };
            total += chapter.verses.typed().map(Vec::len).unwrap_or(0);
        }
    }
    total
}

fn hwm_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in status.lines() {
        let Some(rest) = line.strip_prefix("VmHWM:") else {
            continue;
        };
        return rest
            .split_whitespace()
            .next()
            .unwrap_or("0")
            .parse()
            .unwrap_or(0);
    }
    0
}
