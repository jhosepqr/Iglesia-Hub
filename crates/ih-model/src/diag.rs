//! Diagnósticos de una lectura tolerante.
//!
//! Se arman recorriendo el árbol ya tipado. El `Deserialize` no guarda
//! estado global: el motivo queda en [`Lenient`]. El orden es el del
//! struct, después las claves del mapa y los índices del array. No cambia
//! el round-trip.

use crate::lenient::Lenient;
use crate::presence::Presence;
use indexmap::IndexMap;
use serde_json::{Map, Value};
use std::fmt;

/// Un aviso de lectura. El archivo no se toca y el valor igual se devuelve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Ruta JSON desde el show. `slides.s.items[0]`. El show mismo es `""`.
    pub path: String,
    pub kind: DiagnosticKind,
    /// Texto corto, en español.
    pub message: String,
}

/// Por qué un nodo no quedó como un `Valid` liso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DiagnosticKind {
    /// Llegó otro tipo JSON (array donde iba un objeto, número donde iba un string).
    TypeMismatch,
    /// Clave conocida repetida. Quedó el último valor.
    DuplicateKey,
    /// El token no entra en el campo (un `1.50` donde va un `u64`). Se conserva.
    RawFallback,
    /// El número no entra en `f64` (`34000e0040000`). El token se conserva.
    /// FreeShow lo leería como Infinity y al guardar escribiría `null`.
    NumberOutOfRange,
    /// Dos archivos de la carpeta comparten la clave NFC + minúsculas.
    ///
    /// Es un aviso de Iglesia Hub. FreeShow no lo tiene: `normalizeFileNameForMatch`
    /// (`src/electron/utils/files.ts:822`, `main`) solo se usa en `fileNamesMatch`
    /// (`files.ts:819`), y eso solo en la búsqueda de medios perdidos
    /// (`files.ts:923`), no al cargar shows. En Linux `A.show` y `a.show` son
    /// dos shows válidos: los dos se listan, `read_show` los encuentra por id
    /// y `load_show` parsea cada uno. La UI usa el id, nunca el nombre, así
    /// que ninguno queda
    /// inaccesible. `AmbiguousName` solo aplica a la búsqueda por nombre.
    /// Lo escribe `ih-store` sobre el registro. El parser de un JSON no lo emite.
    NameCollision,
    /// El archivo está en la lista de biblias, pero `loadScripture`
    /// (`src/electron/IPC/responsesMain.ts:311-319`, `main`) abre
    /// `<tallo>.fsb` con la extensión en minúsculas. En este sistema de
    /// archivos ese path no es este archivo. `readBiblesFolder`
    /// (`responsesMain.ts:338-345`) igual lo lista. Lo escribe `ih-store`.
    /// El parser de un JSON no lo emite.
    ScriptureCase,
    /// El archivo está en la lista de shows, pero `loadShowsCache`
    /// (`src/electron/utils/files.ts:1209-1229`, `main`) y `loadShowsAsync`
    /// (`files.ts:1269-1311`) reabren `<tallo>.show` con la extensión en
    /// minúsculas (`files.ts:1229` y `:1311`). En este sistema de archivos
    /// ese path no es este archivo. `loadShows` (`files.ts:1078-1087`) sí
    /// lee el `fileName` original: es la excepción, y no es el camino de
    /// carga normal. Lo escribe `ih-store`. El parser de un JSON no lo emite.
    ShowCase,
    /// El `name` del objeto de arriba no se pudo leer (un surrogate suelto
    /// u otro escape inválido). El índice conserva el id y usa el tallo del
    /// archivo. El parser completo rechaza el archivo
    /// ([`crate::ParseError::Encoding`] o un error de sintaxis). Lo escribe
    /// `ih-store`.
    NameFallback,
    /// El archivo empieza con BOM UTF-8 (`EF BB BF`). `readFile`
    /// (`src/electron/utils/files.ts:49-58`, `main`) y `safeBufferToString`
    /// (`files.ts:107-122`) hacen `buffer.toString("utf8")` y dejan
    /// `\uFEFF` adelante. `parseJSON` (`files.ts:1373-1390`) llama
    /// `JSON.parse` en `files.ts:1377`, que lo rechaza, y el rescate
    /// `slice(0, indexOf("}}]") + 3)` no lo saca. FreeShow no abre el
    /// archivo. `loadFile` (`files.ts:447-459`) usa ese `parseJSON`, y
    /// `loadScripture` abre el `.fsb` por `loadFile`. Lo escribe
    /// `ih-store`. El parser de `ih-model` sí quita el BOM; el store no
    /// usa ese atajo para shows ni biblias.
    LeadingBom,
}

/// Resultado de leer: el valor y los avisos, en ese orden de recorrido.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed<T> {
    pub value: T,
    pub diagnostics: Vec<Diagnostic>,
}

/// Junta [`Diagnostic`] caminando un valor ya parseado.
pub trait CollectDiagnostics {
    fn collect_diagnostics(&self, path: &str, out: &mut Vec<Diagnostic>);
}

pub(crate) fn join(parent: &str, segment: &str) -> String {
    if parent.is_empty() {
        segment.to_owned()
    } else if segment.starts_with('[') {
        format!("{parent}{segment}")
    } else {
        format!("{parent}.{segment}")
    }
}

pub(crate) fn key_segment(key: &str) -> String {
    if is_plain_key(key) {
        key.to_owned()
    } else {
        let quoted = serde_json::to_string(key).unwrap_or_else(|_| "\"\"".to_owned());
        format!("[{quoted}]")
    }
}

fn is_plain_key(key: &str) -> bool {
    let mut chars = key.chars();
    match chars.next() {
        Some(character) if character == '_' || character.is_ascii_alphabetic() => {}
        Some(_) | None => return false,
    }
    chars.all(|character| character == '_' || character.is_ascii_alphanumeric())
}

fn raw_message(kind: DiagnosticKind) -> &'static str {
    match kind {
        DiagnosticKind::TypeMismatch => "el tipo JSON no coincide; se conserva el token",
        DiagnosticKind::RawFallback => "el token no entra en el campo; se conserva",
        DiagnosticKind::DuplicateKey => "clave duplicada; queda la última",
        DiagnosticKind::NumberOutOfRange => "el número no entra en f64; se conserva el token",
        DiagnosticKind::NameCollision => "el nombre del archivo colisiona con otro",
        DiagnosticKind::ScriptureCase => {
            "loadScripture abre <tallo>.fsb en minúsculas y este archivo no es ese path"
        }
        DiagnosticKind::ShowCase => {
            "loadShowsCache y loadShowsAsync reabren <tallo>.show en minúsculas y este archivo no es ese path"
        }
        DiagnosticKind::NameFallback => {
            "el name no se pudo leer; el índice usa el tallo del archivo"
        }
        DiagnosticKind::LeadingBom => {
            "parseJSON (files.ts:1377) rechaza el BOM UTF-8 y FreeShow no abre el archivo"
        }
    }
}

pub(crate) fn duplicate_message(keys: &[String]) -> String {
    let listed = keys
        .iter()
        .map(|key| format!("`{key}`"))
        .collect::<Vec<_>>()
        .join(", ");
    if keys.len() == 1 {
        format!("clave duplicada {listed}; queda la última")
    } else {
        format!("claves duplicadas {listed}; queda la última")
    }
}

impl<T: CollectDiagnostics> CollectDiagnostics for Lenient<T> {
    fn collect_diagnostics(&self, path: &str, out: &mut Vec<Diagnostic>) {
        match self {
            Self::Valid(value) => value.collect_diagnostics(path, out),
            Self::Raw { reason, .. } => out.push(Diagnostic {
                path: path.to_owned(),
                kind: *reason,
                message: raw_message(*reason).to_owned(),
            }),
            Self::Duplicate { value, keys } => {
                out.push(Diagnostic {
                    path: path.to_owned(),
                    kind: DiagnosticKind::DuplicateKey,
                    message: duplicate_message(keys),
                });
                value.collect_diagnostics(path, out);
            }
        }
    }
}

impl<T: CollectDiagnostics> CollectDiagnostics for Presence<T> {
    fn collect_diagnostics(&self, path: &str, out: &mut Vec<Diagnostic>) {
        if let Self::Value(value) = self {
            value.collect_diagnostics(path, out);
        }
    }
}

impl<T: CollectDiagnostics> CollectDiagnostics for Vec<T> {
    fn collect_diagnostics(&self, path: &str, out: &mut Vec<Diagnostic>) {
        for (index, value) in self.iter().enumerate() {
            value.collect_diagnostics(&join(path, &format!("[{index}]")), out);
        }
    }
}

impl<V: CollectDiagnostics> CollectDiagnostics for IndexMap<String, V> {
    fn collect_diagnostics(&self, path: &str, out: &mut Vec<Diagnostic>) {
        for (key, value) in self {
            value.collect_diagnostics(&join(path, &key_segment(key)), out);
        }
    }
}

impl CollectDiagnostics for u64 {
    fn collect_diagnostics(&self, _path: &str, _out: &mut Vec<Diagnostic>) {}
}

impl CollectDiagnostics for i64 {
    fn collect_diagnostics(&self, _path: &str, _out: &mut Vec<Diagnostic>) {}
}

impl CollectDiagnostics for f64 {
    fn collect_diagnostics(&self, _path: &str, _out: &mut Vec<Diagnostic>) {}
}

impl CollectDiagnostics for bool {
    fn collect_diagnostics(&self, _path: &str, _out: &mut Vec<Diagnostic>) {}
}

impl CollectDiagnostics for String {
    fn collect_diagnostics(&self, _path: &str, _out: &mut Vec<Diagnostic>) {}
}

impl CollectDiagnostics for Value {
    fn collect_diagnostics(&self, _path: &str, _out: &mut Vec<Diagnostic>) {}
}

impl CollectDiagnostics for Map<String, Value> {
    fn collect_diagnostics(&self, _path: &str, _out: &mut Vec<Diagnostic>) {}
}

impl fmt::Display for DiagnosticKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(raw_message(*self))
    }
}
