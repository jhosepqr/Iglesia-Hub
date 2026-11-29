//! Pruebas de QA del lector de encabezado. No cambian el producto.
//!
//! El fuzz largo está ignorado: corre varios minutos y se pide con
//! `--ignored`.

use crate::error::FileFailure;
use crate::header::{DocKind, Header, HeaderRead, read_header_from};
use std::io::{Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

struct TakeChunks<'a> {
    rest: &'a [u8],
    size: usize,
}

impl Read for TakeChunks<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.rest.is_empty() || buf.is_empty() {
            return Ok(0);
        }
        let n = self.size.min(buf.len()).min(self.rest.len());
        buf[..n].copy_from_slice(&self.rest[..n]);
        self.rest = &self.rest[n..];
        Ok(n)
    }
}

fn read_chunks(bytes: &[u8], chunk: usize, kind: DocKind) -> Result<HeaderRead, FileFailure> {
    let mut reader = TakeChunks {
        rest: bytes,
        size: chunk,
    };
    read_header_from(&mut reader, kind, || bytes.len() as u64)
}

fn assert_no_es_bom(bytes: &[u8], chunk: usize) {
    match read_chunks(bytes, chunk, DocKind::Show) {
        Ok(HeaderRead::LeadingBom) => panic!("trato {bytes:?} como BOM con lecturas de {chunk}"),
        Ok(HeaderRead::Parsed(header)) => {
            panic!("parseó {bytes:?} y no tenía que: {header:?}")
        }
        Err(_) => {}
    }
}

#[test]
fn qa_lector_de_a_un_byte_ve_el_bom_completo() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(br#"["bom",{"name":"Canto","name":"Otro"}]"#);
    for chunk in [1usize, 2, 3, 8] {
        match read_chunks(&bytes, chunk, DocKind::Show) {
            Ok(HeaderRead::LeadingBom) => {}
            Ok(HeaderRead::Parsed(header)) => {
                panic!("chunk {chunk}: parseó {:?}", header.name)
            }
            Err(error) => panic!("chunk {chunk}: {error}"),
        }
    }
}

#[test]
fn qa_lector_de_a_un_byte_no_toma_un_bom_parcial() {
    let parciales: &[&[u8]] = &[
        b"",
        b"[",
        b"[]",
        b"[{]",
        &[0xEF],
        &[0xEF, 0xBB],
        &[0xEF, 0xBB, 0x00],
        &[0xEF, 0xBB, b'['],
        b"   ",
    ];
    for bytes in parciales {
        for chunk in [1usize, 2, 8] {
            assert_no_es_bom(bytes, chunk);
        }
    }
}

#[test]
fn qa_clave_escapada_de_a_un_byte_es_name() {
    let cases: &[(&[u8], &str)] = &[
        (br#"["id",{"na\u006de":"Ganador"}]"#, "Ganador"),
        (br#"["id",{"\u006eame":"Ganador"}]"#, "Ganador"),
        (br#"["id",{"n\u0061me":"Ganador"}]"#, "Ganador"),
        (
            br#"["id",{"\u006e\u0061\u006d\u0065":"Ganador"}]"#,
            "Ganador",
        ),
        (br#"["id",{"name":"A","na\u006de":"B"}]"#, "B"),
        (br#"["id",{"na\u006de":"B","name":"A"}]"#, "A"),
        (br#"["id",{"name":"\u00e9"}]"#, "é"),
        (br#"["id",{"name":"\uD83D\uDE4C"}]"#, "\u{1F64C}"),
    ];
    for (bytes, name) in cases {
        for chunk in [1usize, 2, 3, 7, 64, 8192] {
            let HeaderRead::Parsed(header) = read_chunks(bytes, chunk, DocKind::Show)
                .unwrap_or_else(|error| panic!("chunk {chunk} bytes {bytes:?}: {error}"))
            else {
                panic!("BOM inesperado");
            };
            assert_eq!(header.id.as_deref(), Some("id"), "chunk {chunk}");
            assert_eq!(header.name.as_deref(), Some(*name), "chunk {chunk}");
            assert!(!header.name_rejected, "chunk {chunk}");
        }
    }
}

struct XorShift(u64);

impl XorShift {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        if x == 0 {
            x = 0x9E37_79B9_7F4A_7C15;
        }
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        debug_assert!(n > 0);
        (self.next_u64() % u64::try_from(n).expect("n")) as usize
    }
}

fn gen_text(rng: &mut XorShift) -> String {
    const PIECES: [&str; 8] = ["a", "Z", " ", "é", "ñ", "名", "🙌", "0"];
    let n = 1 + rng.below(8);
    let mut out = String::new();
    for _ in 0..n {
        out.push_str(PIECES[rng.below(PIECES.len())]);
    }
    out
}

fn name_key(rng: &mut XorShift) -> &'static str {
    const KEYS: [&str; 4] = [
        r#""name""#,
        r#""na\u006de""#,
        r#""\u006eame""#,
        r#""n\u0061me""#,
    ];
    KEYS[rng.below(KEYS.len())]
}

fn other_key(rng: &mut XorShift) -> &'static str {
    const KEYS: [&str; 5] = [
        r#""settings""#,
        r#""slides""#,
        r#""books""#,
        r#""meta""#,
        r#""category""#,
    ];
    KEYS[rng.below(KEYS.len())]
}

fn name_value(rng: &mut XorShift) -> String {
    match rng.below(8) {
        0 => serde_json::to_string(&gen_text(rng)).expect("json"),
        1 => "\"\"".to_owned(),
        2 => "\"\\u00e9\"".to_owned(),
        3 => "\"\\uD83D\\uDE4C\"".to_owned(),
        4 => rng.below(5).to_string(),
        5 => "null".to_owned(),
        6 => r#"{"name":"anidado","settings":{"name":"cfg"}}"#.to_owned(),
        _ => r#"[{"name":"no"},true]"#.to_owned(),
    }
}

fn other_value(rng: &mut XorShift) -> String {
    match rng.below(4) {
        0 => r#"{"name":"anidado","slides":{"a":{"name":"diapo"}}}"#.to_owned(),
        1 => "null".to_owned(),
        2 => serde_json::to_string(&gen_text(rng)).expect("json"),
        _ => {
            let n = 1 + rng.below(1500);
            format!("\"{}\"", "x".repeat(n))
        }
    }
}

fn generate(rng: &mut XorShift) -> (String, String) {
    let id = format!("id{}", rng.below(1_000_000));
    let n = 1 + rng.below(6);
    let mut fields = Vec::with_capacity(n);
    for _ in 0..n {
        if rng.below(3) == 0 {
            fields.push(format!("{}:{}", name_key(rng), name_value(rng)));
        } else {
            fields.push(format!("{}:{}", other_key(rng), other_value(rng)));
        }
    }
    let json = format!("[\"{id}\",{{{}}}]", fields.join(","));
    (id, json)
}

enum Oracle {
    NonEmpty(String),
    NotAName,
    Bad(String),
}

fn node_batch(docs: &[String]) -> Vec<Oracle> {
    let script = r#"
const fs = require("fs");
const text = fs.readFileSync(0, "utf8");
for (const line of text.split("\n")) {
  if (!line) continue;
  try {
    const value = JSON.parse(line);
    const body = Array.isArray(value) ? value[1] : value;
    const name = body && Object.prototype.hasOwnProperty.call(body, "name") ? body.name : undefined;
    if (typeof name === "string") {
      process.stdout.write("S" + JSON.stringify(name) + "\n");
    } else {
      process.stdout.write("N\n");
    }
  } catch (error) {
    process.stdout.write("E" + String(error && error.message) + "\n");
  }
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
    {
        let stdin = child.stdin.as_mut().expect("stdin");
        for doc in docs {
            stdin.write_all(doc.as_bytes()).expect("escribir");
            stdin.write_all(b"\n").expect("nl");
        }
    }
    let output = child.wait_with_output().expect("node");
    assert!(
        output.status.success(),
        "node: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).expect("utf8");
    let mut out = Vec::with_capacity(docs.len());
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix('S') {
            let value: String = serde_json::from_str(rest).expect("string json");
            if value.is_empty() {
                out.push(Oracle::NotAName);
            } else {
                out.push(Oracle::NonEmpty(value));
            }
        } else if line == "N" {
            out.push(Oracle::NotAName);
        } else if let Some(rest) = line.strip_prefix('E') {
            out.push(Oracle::Bad(rest.to_owned()));
        } else {
            out.push(Oracle::Bad(format!("linea rara: {line}")));
        }
    }
    assert_eq!(out.len(), docs.len(), "node devolvió otra cantidad");
    out
}

fn scan_show(bytes: &[u8], chunk: usize) -> Result<Header, String> {
    match read_chunks(bytes, chunk, DocKind::Show) {
        Ok(HeaderRead::Parsed(header)) => Ok(header),
        Ok(HeaderRead::LeadingBom) => Err("LeadingBom".to_owned()),
        Err(error) => Err(error.to_string()),
    }
}

fn headers_match(left: &Header, right: &Header) -> bool {
    left.id == right.id && left.name == right.name && left.name_rejected == right.name_rejected
}

fn expect_header(header: &Header, id: &str, oracle: &Oracle) -> Result<(), String> {
    if header.id.as_deref() != Some(id) {
        return Err(format!("id {:?} != {id}", header.id));
    }
    if header.name_rejected {
        return Err("name_rejected en JSON válido".to_owned());
    }
    match oracle {
        Oracle::NonEmpty(name) => {
            if header.name.as_deref() != Some(name.as_str()) {
                return Err(format!("name {:?} != {name:?}", header.name));
            }
        }
        Oracle::NotAName => {
            if header.name.is_some() {
                return Err(format!("sobraba name {:?}", header.name));
            }
        }
        Oracle::Bad(message) => return Err(format!("JSON.parse rechazó: {message}")),
    }
    Ok(())
}

#[test]
#[ignore = "corre al menos tres minutos: cargo test -p ih-store --lib qa_fuzz_names -- --ignored --nocapture"]
fn qa_fuzz_names_duplicados_y_anidados() {
    let secs = std::env::var("QA_FUZZ_SECS")
        .ok()
        .and_then(|text| text.parse::<u64>().ok())
        .unwrap_or(180);
    let mut rng = XorShift(0xC0FFEE_u64);
    let started = Instant::now();
    let limit = Duration::from_secs(secs);
    let mut cases: u64 = 0;
    let mut panics: u64 = 0;
    let mut mismatches: u64 = 0;
    let mut samples: Vec<String> = Vec::new();
    let mut batch: Vec<(String, String)> = Vec::new();

    let flush = |batch: &mut Vec<(String, String)>,
                 cases: &mut u64,
                 panics: &mut u64,
                 mismatches: &mut u64,
                 samples: &mut Vec<String>| {
        if batch.is_empty() {
            return;
        }
        let docs: Vec<String> = batch.iter().map(|(_, json)| json.clone()).collect();
        let oracle = node_batch(&docs);
        let chunks = [1usize, 3, 64, 8192];
        for ((id, json), oracle) in batch.drain(..).zip(oracle) {
            *cases += 1;
            let bytes = json.as_bytes();
            let mut first: Option<Header> = None;
            for chunk in chunks {
                let parsed = catch_unwind(AssertUnwindSafe(|| scan_show(bytes, chunk)));
                let header = match parsed {
                    Ok(Ok(header)) => header,
                    Ok(Err(error)) => {
                        *mismatches += 1;
                        if samples.len() < 8 {
                            samples.push(format!("scan chunk {chunk}: {error}\n{json}"));
                        }
                        continue;
                    }
                    Err(_) => {
                        *panics += 1;
                        if samples.len() < 8 {
                            samples.push(format!("panic chunk {chunk}\n{json}"));
                        }
                        continue;
                    }
                };
                if let Some(previous) = &first {
                    if !headers_match(previous, &header) {
                        *mismatches += 1;
                        if samples.len() < 8 {
                            samples.push(format!(
                                "chunk {chunk} distinto de chunk 1: {:?} vs {:?}\n{json}",
                                header.name, previous.name
                            ));
                        }
                    }
                } else {
                    first = Some(header.clone());
                }
                if let Err(error) = expect_header(&header, &id, &oracle) {
                    *mismatches += 1;
                    if samples.len() < 8 {
                        samples.push(format!("chunk {chunk}: {error}\n{json}"));
                    }
                }
            }
        }
    };

    while started.elapsed() < limit {
        batch.push(generate(&mut rng));
        if batch.len() == 80 {
            flush(
                &mut batch,
                &mut cases,
                &mut panics,
                &mut mismatches,
                &mut samples,
            );
        }
    }
    flush(
        &mut batch,
        &mut cases,
        &mut panics,
        &mut mismatches,
        &mut samples,
    );

    let elapsed = started.elapsed().as_secs_f64();
    eprintln!(
        "qa_fuzz casos={cases} panics={panics} desajustes={mismatches} segundos={elapsed:.1} semilla=0xC0FFEE"
    );
    assert!(
        panics == 0 && mismatches == 0,
        "panics={panics} desajustes={mismatches} casos={cases}\n{}",
        samples.join("\n---\n")
    );
}
