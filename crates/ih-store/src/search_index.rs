use crate::document::SHOWS_FOLDER;
use crate::{StoreError, open_root};
use camino::{Utf8Path, Utf8PathBuf};
use ih_model::Show;
use rusqlite::{Connection, TransactionBehavior, params};
use std::io::ErrorKind;

const APPLICATION_ID: i32 = 0x4948_5349;
const SCHEMA_VERSION: i32 = 1;

/// Caché local de búsqueda. Usa un archivo SQLite por carpeta de FreeShow.
pub struct SearchIndex {
    db: Connection,
    skipped_shows: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub struct SearchHit {
    pub id: String,
    pub name: String,
}

#[derive(Debug, thiserror::Error)]
pub enum SearchIndexError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error("no se pudo listar {path}: {message}")]
    ShowsUnreadable { path: Utf8PathBuf, message: String },
    #[error("el archivo SQLite no pertenece al índice de Iglesia Hub")]
    ForeignDatabase,
    #[error("versión de índice SQLite no compatible: {0}")]
    UnsupportedVersion(i32),
}

impl SearchIndex {
    /// Abre o crea la caché y la reconstruye en una transacción. Pon la base
    /// en una carpeta local de caché. Los archivos de FreeShow se leen sin modificarlos.
    /// Los shows sin id, ambiguos o que fallan al cargar quedan fuera.
    pub fn open(data_path: &Utf8Path, database_path: &Utf8Path) -> Result<Self, SearchIndexError> {
        Self::rebuild(data_path, Connection::open(database_path)?)
    }

    /// Reconstruye un índice temporal para la sesión, sin escribir una base en disco.
    pub fn in_memory(data_path: &Utf8Path) -> Result<Self, SearchIndexError> {
        Self::rebuild(data_path, Connection::open_in_memory()?)
    }

    fn rebuild(data_path: &Utf8Path, mut db: Connection) -> Result<Self, SearchIndexError> {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;

        let application_id: i32 = tx.query_row("PRAGMA application_id", [], |row| row.get(0))?;
        let version: i32 = tx.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        match (application_id, version) {
            (0, 0) => {
                let empty: bool = tx.query_row(
                    "SELECT NOT EXISTS (SELECT 1 FROM sqlite_schema)",
                    [],
                    |row| row.get(0),
                )?;
                if !empty {
                    return Err(SearchIndexError::ForeignDatabase);
                }
                tx.execute_batch(
                    "CREATE VIRTUAL TABLE shows USING fts5(id UNINDEXED, name, lyrics);",
                )?;
                tx.pragma_update(None, "application_id", APPLICATION_ID)?;
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            (APPLICATION_ID, SCHEMA_VERSION) => {}
            (APPLICATION_ID, version) => return Err(SearchIndexError::UnsupportedVersion(version)),
            _ => return Err(SearchIndexError::ForeignDatabase),
        }

        let root = open_root(data_path)?;
        let shows_path = root.path().join(SHOWS_FOLDER);
        if let Some(diagnostic) = root.diagnostics().iter().find(|diagnostic| {
            (diagnostic.path == shows_path || diagnostic.path == root.path())
                && diagnostic.failure.kind != ErrorKind::NotFound
        }) {
            return Err(SearchIndexError::ShowsUnreadable {
                path: diagnostic.path.clone(),
                message: diagnostic.failure.message.clone(),
            });
        }

        tx.execute("DELETE FROM shows", [])?;
        let mut skipped_shows = 0;
        {
            let mut insert =
                tx.prepare("INSERT INTO shows(id, name, lyrics) VALUES (?1, ?2, ?3)")?;
            for record in root.list_shows() {
                let Some(id) = &record.id else {
                    skipped_shows += 1;
                    continue;
                };
                let Ok(loaded) = root.load_show(id) else {
                    skipped_shows += 1;
                    continue;
                };
                let show = &loaded.file.show;
                let name = show
                    .name
                    .typed()
                    .filter(|name| !name.is_empty())
                    .map(String::as_str)
                    .or(record.name.as_deref())
                    .unwrap_or(&record.file_name);
                insert.execute(params![id.as_str(), name, lyrics(show)])?;
            }
        }
        tx.commit()?;
        Ok(Self { db, skipped_shows })
    }

    /// Número de archivos del listado que quedaron fuera en la última reconstrucción.
    pub fn skipped_shows(&self) -> usize {
        self.skipped_shows
    }

    /// Busca una frase en el nombre o en la letra. FTS5 compara palabras sin
    /// distinguir mayúsculas ni tildes latinas. Una consulta vacía no tiene resultados.
    pub fn search(&self, phrase: &str) -> Result<Vec<SearchHit>, SearchIndexError> {
        let phrase = phrase.trim();
        if phrase.is_empty() {
            return Ok(Vec::new());
        }
        // Las comillas encierran la frase y las dobles comillas escapan su contenido.
        let query = format!("\"{}\"", phrase.replace('"', "\"\""));
        let mut statement = self
            .db
            .prepare("SELECT id, name FROM shows WHERE shows MATCH ?1 ORDER BY rank, rowid")?;
        let hits = statement.query_map([query], |row| {
            Ok(SearchHit {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })?;
        Ok(hits.collect::<Result<_, _>>()?)
    }
}

fn lyrics(show: &Show) -> String {
    let lines = show
        .slides
        .typed()
        .into_iter()
        .flat_map(|slides| slides.values())
        .filter_map(|slide| slide.as_valid()?.items.typed())
        .flatten()
        .filter_map(|item| item.as_valid()?.lines.typed())
        .flatten();
    let mut lyrics = String::new();
    for line in lines {
        let Some(runs) = line.as_valid().and_then(|line| line.text.typed()) else {
            continue;
        };
        for value in runs.iter().filter_map(|run| run.as_valid()?.value.typed()) {
            lyrics.push_str(value);
        }
        lyrics.push('\n');
    }
    lyrics
}
