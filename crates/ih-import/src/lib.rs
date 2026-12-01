use ih_model::{ShowFile, parse_show};
use serde_json::{Map, Value, json};

#[derive(Debug, thiserror::Error)]
pub enum TextImportError {
    #[error("el id de la presentación está vacío")]
    EmptyId,
    #[error("el archivo no contiene letra")]
    EmptyText,
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Model(#[from] ih_model::ParseError),
}

/// Importa letra UTF-8. Cada bloque separado por una línea vacía es una
/// diapositiva. Una cabecera `[Grupo]` etiqueta las diapositivas siguientes.
pub fn plain_text(id: &str, title: &str, text: &str) -> Result<ShowFile, TextImportError> {
    lyrics_show(id, title, text, false)
}

/// Importa letra con acordes en línea y las secciones básicas de ChordPro.
pub fn chordpro(id: &str, title: &str, text: &str) -> Result<ShowFile, TextImportError> {
    lyrics_show(id, title, text, true)
}

fn lyrics_show(
    id: &str,
    title: &str,
    text: &str,
    chordpro: bool,
) -> Result<ShowFile, TextImportError> {
    if id.trim().is_empty() {
        return Err(TextImportError::EmptyId);
    }
    let mut slides = Map::new();
    let mut layout = Vec::new();
    let mut lines = Vec::new();
    let mut group = "";
    let mut flush = |lines: &mut Vec<_>, group| {
        if !lines.is_empty() {
            let slide_id = format!("slide-{}", layout.len() + 1);
            let content = std::mem::take(lines);
            slides.insert(
                slide_id.clone(),
                json!({"group": group, "items": [{"lines": content}]}),
            );
            layout.push(json!({"id": slide_id}));
        }
    };
    let mut name = title;
    for line in text.trim_start_matches('\u{feff}').lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            flush(&mut lines, group);
        } else if chordpro {
            if trimmed.starts_with('#') {
                continue;
            }
            if let Some(directive) = trimmed.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                let (key, value) = directive.split_once(':').unwrap_or((directive, ""));
                match key.trim() {
                    "title" | "t" if name.is_empty() => name = value.trim(),
                    "start_of_verse" | "sov" => {
                        flush(&mut lines, group);
                        group = "Verso";
                    }
                    "start_of_chorus" | "soc" => {
                        flush(&mut lines, group);
                        group = "Coro";
                    }
                    "start_of_bridge" | "sob" => {
                        flush(&mut lines, group);
                        group = "Puente";
                    }
                    "end_of_verse" | "eov" | "end_of_chorus" | "eoc" | "end_of_bridge" | "eob" => {
                        flush(&mut lines, group);
                        group = "";
                    }
                    _ => {}
                }
            } else {
                lines.push(chord_line(line));
            }
        } else if let Some(label) = trimmed
            .strip_prefix('[')
            .and_then(|label| label.strip_suffix(']'))
        {
            flush(&mut lines, group);
            group = label.trim();
        } else {
            lines.push(json!({"text": [{"value": line}]}));
        }
    }
    flush(&mut lines, group);
    if layout.is_empty() {
        return Err(TextImportError::EmptyText);
    }
    let show = json!([id, {
        "name": name, "settings": {"activeLayout": "default"}, "slides": slides,
        "layouts": {"default": {"name": "Default", "slides": layout}}
    }]);
    Ok(parse_show(&serde_json::to_vec(&show)?)?)
}

fn chord_line(mut input: &str) -> Value {
    let mut lyrics = String::new();
    let mut chords = Vec::new();
    let mut position = 0;
    while let Some((prefix, rest)) = input.split_once('[') {
        let Some((chord, suffix)) = rest.split_once(']') else {
            break;
        };
        lyrics.push_str(prefix);
        position += ih_model::utf16_len(prefix);
        match chord {
            "|" => {}
            "/" => {
                lyrics.push(' ');
                position += 1;
            }
            _ => chords.push(
                json!({"id": format!("chord-{}", chords.len() + 1), "key": chord, "pos": position}),
            ),
        }
        input = suffix;
    }
    lyrics.push_str(input);
    json!({"text": [{"value": lyrics}], "chords": chords})
}

mod openlyrics;
pub use openlyrics::{OpenLyricsError, openlp_song, openlyrics};

#[derive(Debug, thiserror::Error)]
pub enum WriteImportError {
    #[error("la salida debe terminar en .show")]
    Extension,
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Model(#[from] ih_model::ParseError),
}

/// Publica un show nuevo sin reemplazar un archivo que ya existe.
pub fn write_import(show: &ShowFile, output: &std::path::Path) -> Result<(), WriteImportError> {
    use std::{io::Write, path::Path};
    if output.extension().and_then(|ext| ext.to_str()) != Some("show") {
        return Err(WriteImportError::Extension);
    }
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(&ih_model::write_show(show)?)?;
    file.as_file().sync_all()?;
    file.persist_noclobber(output)
        .map_err(|error| error.error)?;
    Ok(())
}

mod propresenter;
pub use propresenter::{ProPresenterError, propresenter, propresenter as propresenter4};

mod easyworship;
mod rtf;
pub use easyworship::{
    EasyWorshipError, easyworship_catalog, easyworship_song, easyworship_song_with_metadata,
};
