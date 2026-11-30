use ih_model::{ShowFile, parse_show, utf16_len};
use roxmltree::{Document, Node};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::{Map, Value, json};
use std::{collections::HashMap, path::Path};

const MAX_XML_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum OpenLyricsError {
    #[error("el id de la presentación está vacío")]
    EmptyId,
    #[error("el XML excede 8 MiB")]
    TooLarge,
    #[error("el documento no contiene una canción con letra")]
    MissingLyrics,
    #[error("no se encontró una canción de OpenLP con id {0}")]
    MissingSong(i64),
    #[error("la canción repite la etiqueta de verso {0}")]
    DuplicateVerse(String),
    #[error(transparent)]
    Xml(#[from] roxmltree::Error),
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Model(#[from] ih_model::ParseError),
}

/// Importa un XML OpenLyrics con su título, letra, acordes y orden de versos.
pub fn openlyrics(id: &str, xml: &str) -> Result<ShowFile, OpenLyricsError> {
    convert(id, xml, Defaults::default())
}

/// Lee una canción de la tabla `songs` de OpenLP sin escribir en la base.
pub fn openlp_song(id: &str, database: &Path, song_id: i64) -> Result<ShowFile, OpenLyricsError> {
    let db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.pragma_update(None, "trusted_schema", false)?;
    let (xml, title, order) = db
        .query_row(
            "SELECT CASE WHEN length(CAST(lyrics AS BLOB)) <= ?2 THEN lyrics END,
                coalesce(nullif(alternate_title, ''), title), verse_order
         FROM songs WHERE id = ?1",
            (song_id, MAX_XML_BYTES as i64),
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            },
        )
        .optional()?
        .ok_or(OpenLyricsError::MissingSong(song_id))?;
    convert(
        id,
        &xml.ok_or(OpenLyricsError::TooLarge)?,
        Defaults {
            title: title.as_deref(),
            order: order.as_deref(),
        },
    )
}

#[derive(Default)]
struct Defaults<'a> {
    title: Option<&'a str>,
    order: Option<&'a str>,
}

fn convert(id: &str, xml: &str, defaults: Defaults<'_>) -> Result<ShowFile, OpenLyricsError> {
    if id.trim().is_empty() {
        return Err(OpenLyricsError::EmptyId);
    }
    if xml.len() > MAX_XML_BYTES {
        return Err(OpenLyricsError::TooLarge);
    }
    let doc = Document::parse(xml.trim_start_matches('\u{feff}'))?;
    let root = doc.root_element();
    let lyrics = child(root, "lyrics")
        .filter(|_| root.has_tag_name("song"))
        .ok_or(OpenLyricsError::MissingLyrics)?;
    let properties = child(root, "properties");
    let property = |name| {
        properties
            .and_then(|node| child(node, name))
            .and_then(|node| node.text())
    };
    let xml_title = properties
        .and_then(|node| child(node, "titles"))
        .and_then(|node| child(node, "title"))
        .and_then(|node| node.text());
    let title = defaults.title.or(xml_title).unwrap_or(id);
    let mut slides = Map::new();
    let mut ids = HashMap::new();
    let mut sequence = Vec::new();
    for verse in lyrics.children().filter(|node| node.has_tag_name("verse")) {
        let lines = verse_lines(verse);
        if lines.is_empty() {
            continue;
        }
        let slide = format!("slide-{}", sequence.len() + 1);
        let label = verse
            .attribute("name")
            .map(str::to_owned)
            .unwrap_or_else(|| {
                format!(
                    "{}{}",
                    verse.attribute("type").unwrap_or("v"),
                    verse.attribute("label").unwrap_or("1")
                )
            });
        if ids.insert(label.to_lowercase(), slide.clone()).is_some() {
            return Err(OpenLyricsError::DuplicateVerse(label));
        }
        sequence.push(slide.clone());
        slides.insert(slide, json!({"group": label, "items": [{"lines": lines}]}));
    }
    if sequence.is_empty() {
        return Err(OpenLyricsError::MissingLyrics);
    }
    let requested: Vec<_> = defaults
        .order
        .filter(|text| !text.trim().is_empty())
        .or_else(|| property("verseOrder"))
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|key| {
            let key = key.to_lowercase();
            ids.get(&key)
                .or_else(|| ids.get(&format!("{key}1")))
                .cloned()
        })
        .collect();
    let layout: Vec<_> = if requested.is_empty() {
        sequence
    } else {
        requested
    }
    .into_iter()
    .map(|id| json!({"id": id}))
    .collect();
    let mut meta = Map::new();
    if let Some(authors) = properties.and_then(|node| child(node, "authors")) {
        for author in authors
            .children()
            .filter(|node| node.has_tag_name("author"))
        {
            if let Some(text) = author.text() {
                let field = if author.attribute("type") == Some("music") {
                    "artist"
                } else {
                    "author"
                };
                meta.entry(field).or_insert_with(|| json!(text));
            }
        }
    }
    for (property_name, field) in [("copyright", "copyright"), ("ccliNo", "CCLI")] {
        if let Some(value) = property(property_name) {
            meta.insert(field.to_owned(), json!(value));
        }
    }
    let show = json!([id, {"name": title, "origin": "openlyrics", "meta": meta,
        "settings": {"activeLayout": "default"}, "slides": slides,
        "layouts": {"default": {"name": "Default", "slides": layout}}
    }]);
    Ok(parse_show(&serde_json::to_vec(&show)?)?)
}

fn child<'a, 'input>(node: Node<'a, 'input>, tag: &str) -> Option<Node<'a, 'input>> {
    node.children().find(|node| node.has_tag_name(tag))
}

fn verse_lines(verse: Node<'_, '_>) -> Vec<Value> {
    let mut lines = Vec::new();
    let mut text = String::new();
    let mut chords = Vec::new();
    for node in verse.descendants().skip(1) {
        if node.has_tag_name("br") {
            push_line(&mut lines, &mut text, &mut chords);
        } else if node.has_tag_name("chord") {
            if let Some(key) = node.attribute("name") {
                chords.push(json!({"id": format!("chord-{}", chords.len()+1), "key": key, "pos": utf16_len(&text)}));
            }
        } else if node.is_text()
            && let Some(value) = node.text()
        {
            for (index, part) in value.split('\n').enumerate() {
                if index > 0 {
                    push_line(&mut lines, &mut text, &mut chords);
                }
                text.push_str(part);
            }
        }
    }
    push_line(&mut lines, &mut text, &mut chords);
    lines
}

fn push_line(lines: &mut Vec<Value>, text: &mut String, chords: &mut Vec<Value>) {
    let trimmed = text.trim();
    if !trimmed.is_empty() || !chords.is_empty() {
        let leading = utf16_len(&text[..text.len() - text.trim_start().len()]) as u64;
        let length = utf16_len(trimmed) as u64;
        for chord in chords.iter_mut() {
            if let Some(pos) = chord["pos"].as_u64() {
                chord["pos"] = json!(pos.saturating_sub(leading).min(length));
            }
        }
        lines.push(json!({"text": [{"value": trimmed}], "chords": std::mem::take(chords)}));
    }
    text.clear();
}
