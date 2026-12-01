use crate::rtf::{self, SLIDE_SEPARATOR};
use ih_model::{ShowFile, parse_show};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::{Map, json};
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum EasyWorshipError {
    #[error("el id de la presentación está vacío")]
    EmptyId,
    #[error("no se encontró la canción {0} en la tabla word")]
    MissingSong(i64),
    #[error("la letra está vacía o supera 8 MiB")]
    InvalidLength,
    #[error("no se encontró letra compatible en el RTF de EasyWorship")]
    InvalidText,
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Model(#[from] ih_model::ParseError),
}

/// Lee una letra por `song_id` desde SongsWords.db o SongWords.db.
pub fn easyworship_song(
    id: &str,
    title: &str,
    database: &Path,
    song_id: i64,
) -> Result<ShowFile, EasyWorshipError> {
    if id.trim().is_empty() {
        return Err(EasyWorshipError::EmptyId);
    }
    let connection = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    connection.pragma_update(None, "trusted_schema", false)?;
    let rtf = connection
        .query_row(
            "SELECT CASE WHEN length(CAST(words AS BLOB)) <= 8388608 THEN words END
             FROM word WHERE song_id = ?1 ORDER BY rowid DESC LIMIT 1",
            [song_id],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()?
        .ok_or(EasyWorshipError::MissingSong(song_id))?
        .ok_or(EasyWorshipError::InvalidLength)?;
    let text = rtf::read(&rtf, true).ok_or(EasyWorshipError::InvalidText)?;
    let mut slides = Map::new();
    let mut layout = Vec::new();
    for segment in text.split(SLIDE_SEPARATOR) {
        let lines: Vec<_> = segment
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| json!({"text": [{"value": line}]}))
            .collect();
        if lines.is_empty() {
            continue;
        }
        let id = format!("slide-{}", layout.len() + 1);
        layout.push(json!({"id": id}));
        slides.insert(id, json!({"items": [{"lines": lines}]}));
    }
    if layout.is_empty() {
        return Err(EasyWorshipError::InvalidText);
    }
    let show = json!([id, {
        "name": title, "origin": "easyworship",
        "settings": {"activeLayout": "default"}, "slides": slides,
        "layouts": {"default": {"name": "Default", "slides": layout}}
    }]);
    Ok(parse_show(&serde_json::to_vec(&show)?)?)
}
