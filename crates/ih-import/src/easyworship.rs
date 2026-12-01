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

/// Lista los IDs con letra en la tabla `word` y, si se indica Songs.db, sus títulos.
pub fn easyworship_catalog(
    database: &Path,
    songs_database: Option<&Path>,
) -> Result<Vec<(i64, Option<String>)>, EasyWorshipError> {
    let words = open_read_only(database)?;
    let songs = songs_database.map(open_read_only).transpose()?;
    let mut titles = songs
        .as_ref()
        .map(|db| db.prepare("SELECT title FROM song WHERE rowid = ?1"))
        .transpose()?;
    let mut ids = words.prepare(
        "SELECT word.song_id
         FROM word
         JOIN (SELECT MAX(rowid) AS latest FROM word
               WHERE song_id IS NOT NULL GROUP BY song_id) AS current
           ON word.rowid = current.latest
         WHERE length(word.words) != 0
         ORDER BY word.song_id",
    )?;
    let ids = ids.query_map([], |row| row.get::<_, i64>(0))?;
    ids.map(|id| {
        let id = id?;
        let title = match &mut titles {
            Some(titles) => titles
                .query_row([id], |row| row.get::<_, Option<String>>(0))
                .optional()?
                .flatten(),
            None => None,
        };
        Ok((id, title))
    })
    .collect()
}

/// Lee una letra por `song_id` desde SongsWords.db o SongWords.db.
pub fn easyworship_song(
    id: &str,
    title: &str,
    database: &Path,
    song_id: i64,
) -> Result<ShowFile, EasyWorshipError> {
    convert(id, title, database, song_id, SongMetadata::default())
}

/// Lee la letra y cruza los metadatos con la tabla `song` de Songs.db.
pub fn easyworship_song_with_metadata(
    id: &str,
    fallback_title: &str,
    database: &Path,
    song_id: i64,
    songs_database: &Path,
) -> Result<ShowFile, EasyWorshipError> {
    let metadata = open_read_only(songs_database)?
        .query_row(
            "SELECT title, author, copyright, CAST(reference_number AS TEXT), description
             FROM song WHERE rowid = ?1",
            [song_id],
            |row| {
                Ok(SongMetadata {
                    title: row.get(0)?,
                    author: row.get(1)?,
                    copyright: row.get(2)?,
                    ccli: row.get(3)?,
                    description: row.get(4)?,
                })
            },
        )
        .optional()?
        .unwrap_or_default();
    convert(id, fallback_title, database, song_id, metadata)
}

#[derive(Default)]
struct SongMetadata {
    title: Option<String>,
    author: Option<String>,
    copyright: Option<String>,
    ccli: Option<String>,
    description: Option<String>,
}

fn open_read_only(path: &Path) -> rusqlite::Result<Connection> {
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    connection.pragma_update(None, "trusted_schema", false)?;
    Ok(connection)
}

fn convert(
    id: &str,
    title: &str,
    database: &Path,
    song_id: i64,
    metadata: SongMetadata,
) -> Result<ShowFile, EasyWorshipError> {
    if id.trim().is_empty() {
        return Err(EasyWorshipError::EmptyId);
    }
    let connection = open_read_only(database)?;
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
    let title = metadata
        .title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
        .unwrap_or(title);
    let meta: Map<_, _> = [
        ("title", Some(title)),
        ("author", metadata.author.as_deref()),
        ("copyright", metadata.copyright.as_deref()),
        ("CCLI", metadata.ccli.as_deref()),
    ]
    .into_iter()
    .filter_map(|(key, value)| {
        let value = value.filter(|value| !value.trim().is_empty())?;
        Some((key.to_owned(), json!(value)))
    })
    .collect();
    let show = json!([id, {
        "name": title, "origin": "easyworship", "meta": meta,
        "settings": {"activeLayout": "default"}, "slides": slides,
        "layouts": {"default": {"name": "Default", "slides": layout, "notes": metadata.description.unwrap_or_default()}}
    }]);
    Ok(parse_show(&serde_json::to_vec(&show)?)?)
}
