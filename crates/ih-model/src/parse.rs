//! Lectura y escritura del sobre `[id, show]`. Sin I/O de disco.

use crate::diag::{CollectDiagnostics, DiagnosticKind, Parsed};
use crate::error::{NOT_TUPLE_MARK, ParseError};
use crate::js_format::JsFormatter;
use crate::json_value::JsonValue;
use crate::lenient::read_show_object;
use crate::show::Show;
use serde::de::{self, Deserialize, DeserializeOwned, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{Serialize, SerializeSeq, Serializer};
use serde_json::Value;
use serde_json::error::Category;
use serde_json::value::RawValue;
use std::fmt;

/// Sobre de un `.show`: lo que `JSON.stringify([id, show])` escribe en
/// `saveShow`. Los elementos después del segundo se conservan y se reescriben.
#[derive(Debug, Clone, PartialEq)]
pub struct ShowFile {
    pub id: String,
    /// El objeto show. `null`, un array o un string en ese lugar son
    /// [`ParseError::Shape`]: el `Lenient` aplica adentro, no a la raíz.
    pub show: Show,
    pub extra_elements: Vec<JsonValue>,
    /// Claves repetidas en el objeto show. No se serializan. `show` ya
    /// tiene el valor que ganó.
    pub root_duplicate_keys: Vec<String>,
}

impl ShowFile {
    /// Avisos de esta lectura, en orden de recorrido del árbol.
    ///
    /// Un show sin tipos raros ni claves repetidas devuelve un vec vacío.
    /// No reescribe nada.
    #[must_use]
    pub fn diagnostics(&self) -> Vec<crate::Diagnostic> {
        let mut out = Vec::new();
        if !self.root_duplicate_keys.is_empty() {
            out.push(crate::Diagnostic {
                path: String::new(),
                kind: DiagnosticKind::DuplicateKey,
                message: crate::diag::duplicate_message(&self.root_duplicate_keys),
            });
        }
        crate::CollectDiagnostics::collect_diagnostics(&self.show, "", &mut out);
        out
    }

    fn has_duplicate_key(&self) -> bool {
        self.diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.kind == DiagnosticKind::DuplicateKey)
    }
}

/// Resultado de [`parse_show_compat`].
#[derive(Debug, Clone, PartialEq)]
pub enum CompatShow {
    /// El JSON estricto alcanzó. No hace falta rescatar nada.
    Exact(ShowFile),
    /// El estricto falló y el corte en el primer `}}]` parseó.
    Recovered {
        file: ShowFile,
        warning: CompatWarning,
    },
}

/// Aviso del rescate compatible con `parseJSON` de `files.ts` y con
/// `JSON.parse`. El parser no escribe: un save automático no debería pisar
/// el original con este resultado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompatWarning {
    /// Se cortó en el primer `}}]` (+3).
    Truncated,
    /// Había una clave repetida. `JSON.parse` se queda con la última.
    DuplicateKeys,
}

/// `.fsb` leído sin el modelo de `Bible` (ese entra en `rust/1-model-library`).
///
/// `importFSB` hace `bible[1] || bible`: un objeto suelto se acepta. Un
/// `.show` que es objeto se rechaza.
#[derive(Debug, Clone, PartialEq)]
pub struct FsbFile {
    pub id: Option<String>,
    pub body: Value,
}

/// Parseo estricto. No corta en `}}]`. No escribe el archivo.
///
/// Una clave conocida repetida es `ParseError` (el mensaje contiene
/// `duplicate field`). El show con tipos raros sí abre: el subárbol queda
/// en `Lenient::Raw` y [`ShowFile::diagnostics`] lo cuenta.
pub fn parse_show(bytes: &[u8]) -> Result<ShowFile, ParseError> {
    let parsed = parse_show_parsed(bytes)?;
    if let Some(diagnostic) = parsed
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.kind == DiagnosticKind::DuplicateKey)
    {
        return Err(ParseError::Shape {
            message: format!("duplicate field {}", diagnostic.message),
            line: None,
            column: None,
            path: Some(diagnostic.path.clone()),
        });
    }
    Ok(parsed.value)
}

/// Igual que [`parse_show`], pero devuelve el show junto con los
/// diagnósticos. Una clave repetida no falla: queda el último valor y el
/// aviso es [`DiagnosticKind::DuplicateKey`].
pub fn parse_show_parsed(bytes: &[u8]) -> Result<Parsed<ShowFile>, ParseError> {
    let prepared = prepare(bytes)?;
    let value: ShowFile = serde_json::from_slice(prepared).map_err(map_json_error)?;
    let diagnostics = value.diagnostics();
    Ok(Parsed { value, diagnostics })
}

/// Igual que [`parse_show`], y si el estricto falla:
///
/// - una clave conocida repetida se resuelve en ese objeto (gana la
///   última, sin pasar el documento por `Value`) y el aviso es
///   [`CompatWarning::DuplicateKeys`];
/// - si no, se aplica el corte de `files.ts`: el primer `}}]` + 3.
///
/// Si ninguna de las dos recupera, devuelve el error estricto. El modo
/// estricto ([`parse_show`]) sigue fallando con la clave repetida.
pub fn parse_show_compat(bytes: &[u8]) -> Result<CompatShow, ParseError> {
    let prepared = prepare(bytes)?;
    match serde_json::from_slice::<ShowFile>(prepared) {
        Ok(file) if file.has_duplicate_key() => Ok(CompatShow::Recovered {
            file,
            warning: CompatWarning::DuplicateKeys,
        }),
        Ok(file) => Ok(CompatShow::Exact(file)),
        Err(error) => recover(prepared, map_json_error(error)),
    }
}

/// Lee un JSON de la biblioteca (`.fsb`, `projects.json`, ajustes, …).
///
/// Misma preparación que el `.show`: BOM, UTF-16 y vacío. Los diagnósticos
/// salen de recorrer el árbol, no de un estado global.
pub(crate) fn read_bytes<T>(bytes: &[u8]) -> Result<Parsed<T>, ParseError>
where
    T: DeserializeOwned + CollectDiagnostics,
{
    let prepared = prepare(bytes)?;
    let value: T = serde_json::from_slice(prepared).map_err(map_json_error)?;
    let mut diagnostics = Vec::new();
    value.collect_diagnostics("", &mut diagnostics);
    Ok(Parsed { value, diagnostics })
}

/// JSON compacto, sin BOM. Los enteros salen con `to_string` y los `f64`
/// como `JSON.stringify`, igual que [`write_show`].
pub(crate) fn write_bytes<T: Serialize>(value: &T) -> Result<Vec<u8>, ParseError> {
    let mut buf = Vec::new();
    let mut serializer = serde_json::Serializer::with_formatter(&mut buf, JsFormatter);
    value
        .serialize(&mut serializer)
        .map_err(|error| ParseError::Syntax {
            message: error.to_string(),
            line: None,
            column: None,
            path: None,
        })?;
    Ok(buf)
}

/// Formato de guardado de FreeShow. Mantiene el orden original de las claves
/// que siguen presentes y pone primero los índices de array de objetos JS.
/// `indented` aplica tabs a los stores de Electron, sin salto final.
pub fn format_freeshow_edit(
    original: &[u8],
    edited: &[u8],
    indented: bool,
) -> Result<Vec<u8>, ParseError> {
    let original: JsonValue = serde_json::from_slice(prepare(original)?).map_err(map_json_error)?;
    let mut edited: JsonValue = serde_json::from_slice(edited).map_err(map_json_error)?;
    order_object_keys(Some(&original), &mut edited);
    if !indented {
        return write_bytes(&edited);
    }
    let mut output = Vec::new();
    let tabs = serde_json::ser::PrettyFormatter::with_indent(b"\t");
    edited
        .serialize(&mut serde_json::Serializer::with_formatter(
            &mut output,
            tabs,
        ))
        .map_err(map_json_error)?;
    Ok(output)
}

fn order_object_keys(original: Option<&JsonValue>, edited: &mut JsonValue) {
    match edited {
        JsonValue::Object(object) => {
            let original_positions = match original {
                Some(JsonValue::Object(keys)) => Some(keys),
                _ => None,
            };
            object.sort_by_cached_key(|key, _| {
                let index = key
                    .parse::<u32>()
                    .ok()
                    .filter(|&index| index != u32::MAX && index.to_string() == *key)
                    .unwrap_or(u32::MAX);
                let position = original_positions
                    .and_then(|keys| keys.get_index_of(key))
                    .unwrap_or(usize::MAX);
                (index, position)
            });
            for (key, value) in object.iter_mut() {
                order_object_keys(original.and_then(|source| source.get(key)), value);
            }
        }
        JsonValue::Array(values) => {
            let previous = match original {
                Some(JsonValue::Array(values)) => values.as_slice(),
                _ => &[],
            };
            for (index, value) in values.iter_mut().enumerate() {
                order_object_keys(previous.get(index), value);
            }
        }
        JsonValue::Value(_) | JsonValue::Raw(_) => {}
    }
}

/// Serializa el sobre en JSON compacto, sin BOM y sin newline final.
/// Los números salen como `JSON.stringify`. Un token fuera de rango que
/// quedó en crudo se reescribe byte a byte.
pub fn write_show(file: &ShowFile) -> Result<Vec<u8>, ParseError> {
    let mut buf = Vec::new();
    let mut serializer = serde_json::Serializer::with_formatter(&mut buf, JsFormatter);
    file.serialize(&mut serializer)
        .map_err(|error| ParseError::Syntax {
            message: error.to_string(),
            line: None,
            column: None,
            path: None,
        })?;
    Ok(buf)
}

/// Acepta un objeto suelto o una tupla `[id, biblia]`, como `importFSB`.
pub fn parse_fsb(bytes: &[u8]) -> Result<FsbFile, ParseError> {
    let prepared = prepare(bytes)?;
    let value: Value = serde_json::from_slice(prepared).map_err(map_json_error)?;
    match value {
        Value::Object(_) => Ok(FsbFile {
            id: None,
            body: value,
        }),
        Value::Array(items) => fsb_from_array(items),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
            Err(ParseError::not_tuple())
        }
    }
}

fn fsb_from_array(items: Vec<Value>) -> Result<FsbFile, ParseError> {
    if items.is_empty() {
        return Err(ParseError::not_tuple());
    }
    let mut items = items;
    let id = match items.first() {
        Some(Value::String(id)) => Some(id.clone()),
        Some(_) | None => None,
    };
    // `bible[1] || bible`: si no hay segundo elemento, el cuerpo es el array.
    if items.len() >= 2 {
        let body = items.swap_remove(1);
        Ok(FsbFile { id, body })
    } else {
        Ok(FsbFile {
            id,
            body: Value::Array(items),
        })
    }
}

fn recover(bytes: &[u8], strict: ParseError) -> Result<CompatShow, ParseError> {
    if matches!(
        strict,
        ParseError::Encoding { .. } | ParseError::Empty { .. }
    ) {
        return Err(strict);
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Err(strict);
    };
    let Some(index) = text.find("}}]") else {
        return Err(strict);
    };
    let cut = &text[..index + "}}]".len()];
    match serde_json::from_str::<ShowFile>(cut) {
        Ok(file) => Ok(CompatShow::Recovered {
            file,
            warning: CompatWarning::Truncated,
        }),
        Err(_) => Err(strict),
    }
}

fn prepare(bytes: &[u8]) -> Result<&[u8], ParseError> {
    let bytes = strip_bom(bytes);
    if starts_with_utf16_bom(bytes) {
        return Err(ParseError::encoding(
            "UTF-16 no se lee: FreeShow abre el .show como UTF-8",
        ));
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Err(ParseError::encoding("el archivo no es UTF-8"));
    };
    if text.chars().all(char::is_whitespace) {
        return Err(ParseError::empty());
    }
    Ok(bytes)
}

fn strip_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)
}

fn starts_with_utf16_bom(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF])
}

fn map_json_error(error: serde_json::Error) -> ParseError {
    let message = error.to_string();
    if message.contains(NOT_TUPLE_MARK) {
        return ParseError::not_tuple();
    }
    if is_lone_surrogate(&message) {
        return ParseError::encoding(message);
    }
    // `1e400` llega como error de datos cuando el campo es `Lenient<f64>`
    // (RawValue lo captura y el reparseo dice `number out of range`). Sigue
    // siendo sintaxis: JSON no tiene ese número. No se lee como Infinity.
    if message.contains("number out of range") {
        return ParseError::Syntax {
            message,
            line: Some(error.line()),
            column: Some(error.column()),
            path: None,
        };
    }
    let line = Some(error.line());
    let column = Some(error.column());
    match error.classify() {
        Category::Data => ParseError::Shape {
            message,
            line,
            column,
            path: None,
        },
        Category::Io | Category::Syntax | Category::Eof => ParseError::Syntax {
            message,
            line,
            column,
            path: None,
        },
    }
}

/// `\uD800` suelto. serde_json dice `lone leading surrogate` o, si el par no
/// llega a abrirse, `unexpected end of hex escape`. `\u12` es `invalid escape`
/// y sigue siendo sintaxis, no encoding.
fn is_lone_surrogate(message: &str) -> bool {
    message.contains("surrogate") || message.contains("unexpected end of hex escape")
}

impl Serialize for ShowFile {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let len = 2 + self.extra_elements.len();
        let mut sequence = serializer.serialize_seq(Some(len))?;
        sequence.serialize_element(&self.id)?;
        sequence.serialize_element(&self.show)?;
        for element in &self.extra_elements {
            sequence.serialize_element(element)?;
        }
        sequence.end()
    }
}

impl<'de> Deserialize<'de> for ShowFile {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_any(ShowFileVisitor)
    }
}

struct ShowFileVisitor;

impl ShowFileVisitor {
    fn reject<E: de::Error>() -> Result<ShowFile, E> {
        Err(E::custom(NOT_TUPLE_MARK))
    }
}

impl<'de> Visitor<'de> for ShowFileVisitor {
    type Value = ShowFile;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("una tupla [id, show]")
    }

    fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let id = match seq.next_element::<Value>()? {
            Some(Value::String(id)) => id,
            Some(
                Value::Null
                | Value::Bool(_)
                | Value::Number(_)
                | Value::Array(_)
                | Value::Object(_),
            )
            | None => return ShowFileVisitor::reject(),
        };
        let raw = match seq.next_element::<Box<RawValue>>()? {
            Some(raw) => raw,
            None => return ShowFileVisitor::reject(),
        };
        let (show, root_duplicate_keys) = read_show_object(raw)?;
        let mut extra_elements = Vec::new();
        while let Some(element) = seq.next_element::<JsonValue>()? {
            extra_elements.push(element);
        }
        Ok(ShowFile {
            id,
            show,
            extra_elements,
            root_duplicate_keys,
        })
    }

    fn visit_bool<E: de::Error>(self, _value: bool) -> Result<Self::Value, E> {
        ShowFileVisitor::reject()
    }

    fn visit_i64<E: de::Error>(self, _value: i64) -> Result<Self::Value, E> {
        ShowFileVisitor::reject()
    }

    fn visit_u64<E: de::Error>(self, _value: u64) -> Result<Self::Value, E> {
        ShowFileVisitor::reject()
    }

    fn visit_f64<E: de::Error>(self, _value: f64) -> Result<Self::Value, E> {
        ShowFileVisitor::reject()
    }

    fn visit_str<E: de::Error>(self, _value: &str) -> Result<Self::Value, E> {
        ShowFileVisitor::reject()
    }

    fn visit_string<E: de::Error>(self, _value: String) -> Result<Self::Value, E> {
        ShowFileVisitor::reject()
    }

    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        ShowFileVisitor::reject()
    }

    fn visit_map<A>(self, _map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        ShowFileVisitor::reject()
    }
}
