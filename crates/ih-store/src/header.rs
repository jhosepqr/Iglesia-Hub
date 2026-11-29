//! Id y `name` sin armar el árbol del show o de la biblia.
//!
//! El id está adentro del JSON, así que hay que leer el archivo. Se corta
//! en el primer `name` string no vacío del objeto de arriba (el show, o
//! el cuerpo de la biblia). Un `name` adentro de `slides`, `books` u otro
//! valor no cuenta: ese valor se saltea entero. No se construyen slides ni
//! books. Si `name` viene después de un valor grande, esos bytes se
//! saltean igual: el costo
//! es lineal en lo leído y la memoria extra es el id y el nombre.
//!
//! La lectura es de a 8 KiB y se frena cuando el encabezado cierra. Una
//! biblia con `name` antes de `books` no entra entera al índice.
//!
//! Un `name` `""` no corta: `JSON.parse` se queda con la última clave, así
//! que se sigue hasta un `name` no vacío. Si no aparece, queda el tallo.
//! Dos `name` no vacíos: acá gana el primero y FreeShow el último (M24).
//! [`crate::DataRoot::load_show`] y [`crate::DataRoot::load_bible`] usan el
//! parser completo, donde la última clave gana.

use crate::error::FileFailure;
use crate::paths::{self, MAX_DOCUMENT_BYTES};
use camino::Utf8Path;
use ih_model::ParseError;
use std::io::Read;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DocKind {
    Show,
    Bible,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Header {
    pub id: Option<String>,
    pub name: Option<String>,
    /// El `name` de la raíz no se pudo leer. `name` queda vacío y el índice
    /// usa el tallo. El id, si ya se leyó, se conserva.
    pub name_rejected: bool,
}

const CHUNK: usize = 8 * 1024;

pub(crate) fn read_header(path: &Utf8Path, kind: DocKind) -> Result<Header, FileFailure> {
    match paths::metadata(path) {
        Ok(meta) => {
            let len = meta.len();
            if len > MAX_DOCUMENT_BYTES {
                return Err(FileFailure::TooLarge {
                    len,
                    limit: MAX_DOCUMENT_BYTES,
                });
            }
        }
        Err(error) => return Err(FileFailure::io(&error)),
    }
    let file = paths::open_shared(path).map_err(|error| FileFailure::io(&error))?;
    let mut limited = file.take(MAX_DOCUMENT_BYTES + 1);
    let mut buf = Vec::new();
    let mut scan = Scan::new(kind);
    let mut chunk = [0u8; CHUNK];
    loop {
        let read = limited
            .read(&mut chunk)
            .map_err(|error| FileFailure::io(&error))?;
        if read == 0 {
            return scan.finish(&buf).map_err(FileFailure::Parse);
        }
        buf.extend_from_slice(&chunk[..read]);
        if buf.len() as u64 > MAX_DOCUMENT_BYTES {
            let len = paths::metadata(path)
                .map(|meta| meta.len())
                .unwrap_or(buf.len() as u64);
            return Err(FileFailure::TooLarge {
                len,
                limit: MAX_DOCUMENT_BYTES,
            });
        }
        if let Some(header) = scan.poll(&buf).map_err(FileFailure::Parse)? {
            return Ok(header);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Start,
    First,
    String(Dest),
    AfterId,
    AfterComma,
    Object,
    Colon(bool),
    AfterColon(bool),
    Skip,
    AfterValue,
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dest {
    Id,
    Key,
    Name,
}

struct Scan {
    i: usize,
    kind: DocKind,
    phase: Phase,
    id: Option<String>,
    name: Option<String>,
    raw: Vec<u8>,
    escape: bool,
    hex_left: u8,
    hex_acc: u16,
    key_is_name: bool,
    /// High surrogate (`\uD800`–`\uDBFF`) esperando el low.
    pending_high: Option<u16>,
    name_rejected: bool,
    skip_depth: u32,
    skip_string: bool,
    skip_escape: bool,
    /// A dónde vuelve el salto cuando el valor termina.
    skip_next: Phase,
    bom_done: bool,
}

enum Step {
    Continue,
    NeedMore,
    Done,
}

impl Scan {
    fn new(kind: DocKind) -> Self {
        Self {
            i: 0,
            kind,
            phase: Phase::Start,
            id: None,
            name: None,
            raw: Vec::new(),
            escape: false,
            hex_left: 0,
            hex_acc: 0,
            key_is_name: false,
            pending_high: None,
            name_rejected: false,
            skip_depth: 0,
            skip_string: false,
            skip_escape: false,
            skip_next: Phase::AfterValue,
            bom_done: false,
        }
    }

    fn header(&self) -> Header {
        Header {
            id: self.id.clone(),
            name: self.name.clone(),
            name_rejected: self.name_rejected,
        }
    }

    fn poll(&mut self, bytes: &[u8]) -> Result<Option<Header>, ParseError> {
        self.drive(bytes, false)
    }

    fn finish(&mut self, bytes: &[u8]) -> Result<Header, ParseError> {
        match self.drive(bytes, true)? {
            Some(header) => Ok(header),
            None => Err(syntax("JSON truncado")),
        }
    }

    fn drive(&mut self, bytes: &[u8], at_end: bool) -> Result<Option<Header>, ParseError> {
        loop {
            if self.phase == Phase::Done {
                return Ok(Some(self.header()));
            }
            let before_i = self.i;
            let before_phase = self.phase;
            match self.once(bytes, at_end)? {
                Step::Done => return Ok(Some(self.header())),
                Step::NeedMore => return Ok(None),
                Step::Continue => {}
            }
            if self.i == before_i && self.phase == before_phase {
                return Err(syntax("el lector no avanza"));
            }
        }
    }

    fn once(&mut self, bytes: &[u8], at_end: bool) -> Result<Step, ParseError> {
        if !self.bom_done {
            let step = self.skip_bom(bytes, at_end)?;
            if !self.bom_done {
                return Ok(step);
            }
        }
        match self.phase {
            Phase::Start => self.start(bytes, at_end),
            Phase::First => self.first_value(bytes, at_end),
            Phase::String(_) => self.eat_string(bytes, at_end),
            Phase::AfterId => self.after_id(bytes, at_end),
            Phase::AfterComma => self.after_comma(bytes, at_end),
            Phase::Object => self.object_key(bytes, at_end),
            Phase::Colon(is_name) => self.colon(bytes, at_end, is_name),
            Phase::AfterColon(is_name) => self.after_colon(bytes, at_end, is_name),
            Phase::Skip => self.skip(bytes, at_end),
            Phase::AfterValue => self.after_value(bytes, at_end),
            Phase::Done => Ok(Step::Done),
        }
    }

    fn skip_bom(&mut self, bytes: &[u8], at_end: bool) -> Result<Step, ParseError> {
        if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
            self.i = 3;
            self.bom_done = true;
            return Ok(Step::Continue);
        }
        if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
            return Err(ParseError::Encoding {
                message: "UTF-16 no se lee".to_owned(),
                path: None,
            });
        }
        if !at_end && bytes.len() < 3 && matches!(bytes.first(), Some(0xEF | 0xFF | 0xFE)) {
            return Ok(Step::NeedMore);
        }
        self.bom_done = true;
        Ok(Step::Continue)
    }

    fn start(&mut self, bytes: &[u8], at_end: bool) -> Result<Step, ParseError> {
        if !self.skip_ws(bytes) {
            return self.end_or_more(at_end, empty_or_truncated(bytes));
        }
        match bytes[self.i] {
            b'[' => {
                self.i += 1;
                self.phase = Phase::First;
                Ok(Step::Continue)
            }
            b'{' if self.kind == DocKind::Bible => {
                self.i += 1;
                self.phase = Phase::Object;
                Ok(Step::Continue)
            }
            b'{' => Err(ParseError::NotTuple { path: None }),
            _ => Err(syntax("se esperaba un objeto o una tupla")),
        }
    }

    fn first_value(&mut self, bytes: &[u8], at_end: bool) -> Result<Step, ParseError> {
        if !self.skip_ws(bytes) {
            return self.end_or_more(at_end, syntax("JSON truncado"));
        }
        if bytes[self.i] == b'"' {
            self.begin_string(Dest::Id);
            return Ok(Step::Continue);
        }
        if self.kind == DocKind::Show {
            return Err(ParseError::NotTuple { path: None });
        }
        self.enter_skip(Phase::AfterId);
        Ok(Step::Continue)
    }

    fn after_id(&mut self, bytes: &[u8], at_end: bool) -> Result<Step, ParseError> {
        if !self.skip_ws(bytes) {
            return self.end_or_more(at_end, syntax("JSON truncado"));
        }
        if bytes[self.i] != b',' {
            return Err(syntax("se esperaba una coma después del id"));
        }
        self.i += 1;
        self.phase = Phase::AfterComma;
        Ok(Step::Continue)
    }

    fn after_comma(&mut self, bytes: &[u8], at_end: bool) -> Result<Step, ParseError> {
        if !self.skip_ws(bytes) {
            return self.end_or_more(at_end, syntax("JSON truncado"));
        }
        if bytes[self.i] != b'{' {
            return Err(syntax("se esperaba el objeto"));
        }
        self.i += 1;
        self.phase = Phase::Object;
        Ok(Step::Continue)
    }

    fn object_key(&mut self, bytes: &[u8], at_end: bool) -> Result<Step, ParseError> {
        if !self.skip_ws(bytes) {
            return self.end_or_more(at_end, syntax("JSON truncado"));
        }
        match bytes[self.i] {
            b'}' => {
                self.phase = Phase::Done;
                Ok(Step::Done)
            }
            b'"' => {
                self.begin_string(Dest::Key);
                Ok(Step::Continue)
            }
            _ => Err(syntax("se esperaba una clave")),
        }
    }

    fn colon(&mut self, bytes: &[u8], at_end: bool, is_name: bool) -> Result<Step, ParseError> {
        if !self.skip_ws(bytes) {
            return self.end_or_more(at_end, syntax("JSON truncado"));
        }
        if bytes[self.i] != b':' {
            return Err(syntax("se esperaba ':'"));
        }
        self.i += 1;
        self.phase = Phase::AfterColon(is_name);
        Ok(Step::Continue)
    }

    fn after_colon(
        &mut self,
        bytes: &[u8],
        at_end: bool,
        is_name: bool,
    ) -> Result<Step, ParseError> {
        if !self.skip_ws(bytes) {
            return self.end_or_more(at_end, syntax("JSON truncado"));
        }
        if is_name && bytes[self.i] == b'"' {
            self.begin_string(Dest::Name);
            return Ok(Step::Continue);
        }
        self.enter_skip(Phase::AfterValue);
        Ok(Step::Continue)
    }

    fn enter_skip(&mut self, next: Phase) {
        self.phase = Phase::Skip;
        self.skip_depth = 0;
        self.skip_string = false;
        self.skip_escape = false;
        self.skip_next = next;
    }

    fn after_value(&mut self, bytes: &[u8], at_end: bool) -> Result<Step, ParseError> {
        if !self.skip_ws(bytes) {
            return self.end_or_more(at_end, syntax("JSON truncado"));
        }
        match bytes[self.i] {
            b',' => {
                self.i += 1;
                self.phase = Phase::Object;
                Ok(Step::Continue)
            }
            b'}' => {
                self.phase = Phase::Done;
                Ok(Step::Done)
            }
            _ => Err(syntax("se esperaba ',' o '}'")),
        }
    }

    fn begin_string(&mut self, dest: Dest) {
        self.i += 1;
        self.raw.clear();
        self.escape = false;
        self.hex_left = 0;
        self.hex_acc = 0;
        self.pending_high = None;
        self.phase = Phase::String(dest);
    }

    fn eat_string(&mut self, bytes: &[u8], at_end: bool) -> Result<Step, ParseError> {
        match self.eat_string_bytes(bytes, at_end) {
            Err(error) => self.fail_string(error),
            other => other,
        }
    }

    /// Un error en el `name` de la raíz no tira el id. El resto sí: un id
    /// inválido tampoco lo devuelve el parser completo.
    fn fail_string(&mut self, error: ParseError) -> Result<Step, ParseError> {
        let Phase::String(dest) = self.phase else {
            return Err(error);
        };
        if dest == Dest::Name {
            self.name_rejected = true;
            self.name = None;
            self.pending_high = None;
            self.raw.clear();
            self.phase = Phase::Done;
            return Ok(Step::Done);
        }
        Err(error)
    }

    fn eat_string_bytes(&mut self, bytes: &[u8], at_end: bool) -> Result<Step, ParseError> {
        while self.i < bytes.len() {
            let byte = bytes[self.i];
            self.i += 1;
            if self.hex_left > 0 {
                let Some(digit) = hex_value(byte) else {
                    return Err(syntax("\\u incompleto"));
                };
                self.hex_acc = (self.hex_acc << 4) | u16::from(digit);
                self.hex_left -= 1;
                if self.hex_left == 0 {
                    self.push_unit(self.hex_acc)?;
                }
                continue;
            }
            if self.escape {
                self.escape = false;
                match byte {
                    b'"' | b'\\' | b'/' => self.push_byte(byte)?,
                    b'b' => self.push_char('\u{0008}')?,
                    b'f' => self.push_char('\u{000c}')?,
                    b'n' => self.push_char('\n')?,
                    b'r' => self.push_char('\r')?,
                    b't' => self.push_char('\t')?,
                    b'u' => self.hex_left = 4,
                    _ => return Err(syntax("escape inválido")),
                }
                continue;
            }
            match byte {
                b'\\' => self.escape = true,
                b'"' => return self.finish_string(),
                byte if byte < 0x20 => return Err(syntax("control en un string")),
                byte => self.push_byte(byte)?,
            }
        }
        if at_end {
            Err(syntax("string sin cerrar"))
        } else {
            Ok(Step::NeedMore)
        }
    }

    fn push_unit(&mut self, unit: u16) -> Result<(), ParseError> {
        if let Some(high) = self.pending_high.take() {
            if (0xDC00..=0xDFFF).contains(&unit) {
                let point =
                    0x1_0000 + ((u32::from(high) - 0xD800) << 10) + (u32::from(unit) - 0xDC00);
                return self.push_scalar(point);
            }
            return Err(lone_surrogate());
        }
        if (0xD800..=0xDBFF).contains(&unit) {
            self.pending_high = Some(unit);
            return Ok(());
        }
        if (0xDC00..=0xDFFF).contains(&unit) {
            return Err(lone_surrogate());
        }
        self.push_scalar(u32::from(unit))
    }

    fn push_scalar(&mut self, point: u32) -> Result<(), ParseError> {
        let Some(character) = char::from_u32(point) else {
            return Err(ParseError::Encoding {
                message: "código unicode inválido".to_owned(),
                path: None,
            });
        };
        self.push_char(character)
    }

    /// Un high surrogate tiene que ir seguido de `\u` low. Otra cosa es un
    /// surrogate suelto, igual que serde_json.
    fn reject_pending_surrogate(&mut self) -> Result<(), ParseError> {
        if self.pending_high.take().is_some() {
            return Err(lone_surrogate());
        }
        Ok(())
    }

    fn push_byte(&mut self, byte: u8) -> Result<(), ParseError> {
        self.reject_pending_surrogate()?;
        self.raw.push(byte);
        Ok(())
    }

    fn push_char(&mut self, character: char) -> Result<(), ParseError> {
        self.reject_pending_surrogate()?;
        let mut encoded = [0u8; 4];
        self.raw
            .extend_from_slice(character.encode_utf8(&mut encoded).as_bytes());
        Ok(())
    }

    fn finish_string(&mut self) -> Result<Step, ParseError> {
        self.reject_pending_surrogate()?;
        let raw = std::mem::take(&mut self.raw);
        let text = std::str::from_utf8(&raw)
            .map_err(|_| ParseError::Encoding {
                message: "el texto no es UTF-8".to_owned(),
                path: None,
            })?
            .to_owned();
        let Phase::String(dest) = self.phase else {
            return Err(syntax("string fuera de lugar"));
        };
        match dest {
            Dest::Id => {
                self.id = if text.is_empty() { None } else { Some(text) };
                self.phase = Phase::AfterId;
                Ok(Step::Continue)
            }
            Dest::Key => {
                self.key_is_name = text == "name";
                self.phase = Phase::Colon(self.key_is_name);
                Ok(Step::Continue)
            }
            Dest::Name => {
                // `""` no es el nombre que muestra FreeShow si después hay
                // otro `name`. `JSON.parse` (`files.ts:1377`) se queda con
                // el último. Se sigue; el corte es el primer string no vacío.
                if text.is_empty() {
                    self.phase = Phase::AfterValue;
                    return Ok(Step::Continue);
                }
                self.name = Some(text);
                self.phase = Phase::Done;
                Ok(Step::Done)
            }
        }
    }

    fn skip(&mut self, bytes: &[u8], at_end: bool) -> Result<Step, ParseError> {
        if self.skip_depth == 0 && !self.skip_string {
            if !self.skip_ws(bytes) {
                return self.end_or_more(at_end, syntax("JSON truncado"));
            }
            match bytes[self.i] {
                b'"' => {
                    self.i += 1;
                    self.skip_string = true;
                    self.skip_escape = false;
                    return Ok(Step::Continue);
                }
                b'{' | b'[' => {
                    self.skip_depth = 1;
                    self.i += 1;
                    return Ok(Step::Continue);
                }
                b't' => return self.take_lit(bytes, at_end, b"true"),
                b'f' => return self.take_lit(bytes, at_end, b"false"),
                b'n' => return self.take_lit(bytes, at_end, b"null"),
                b'-' | b'0'..=b'9' => return self.take_number(bytes, at_end),
                _ => return Err(syntax("valor inválido")),
            }
        }
        while self.i < bytes.len() {
            let byte = bytes[self.i];
            self.i += 1;
            if self.skip_string {
                if self.skip_escape {
                    self.skip_escape = false;
                    continue;
                }
                match byte {
                    b'\\' => self.skip_escape = true,
                    b'"' => {
                        self.skip_string = false;
                        if self.skip_depth == 0 {
                            self.phase = self.skip_next;
                            return Ok(Step::Continue);
                        }
                    }
                    _ => {}
                }
                continue;
            }
            match byte {
                b'"' => self.skip_string = true,
                b'{' | b'[' => self.skip_depth += 1,
                b'}' | b']' => {
                    self.skip_depth -= 1;
                    if self.skip_depth == 0 {
                        self.phase = self.skip_next;
                        return Ok(Step::Continue);
                    }
                }
                _ => {}
            }
        }
        if at_end {
            Err(syntax("JSON truncado"))
        } else {
            Ok(Step::NeedMore)
        }
    }

    fn take_lit(&mut self, bytes: &[u8], at_end: bool, literal: &[u8]) -> Result<Step, ParseError> {
        let rest = &bytes[self.i..];
        if rest.starts_with(literal) {
            self.i += literal.len();
            self.phase = self.skip_next;
            return Ok(Step::Continue);
        }
        if !at_end && rest.len() < literal.len() {
            return Ok(Step::NeedMore);
        }
        Err(syntax("literal inválido"))
    }

    fn take_number(&mut self, bytes: &[u8], at_end: bool) -> Result<Step, ParseError> {
        let rest = &bytes[self.i..];
        let mut end = 0;
        while end < rest.len() && is_number_byte(rest[end]) {
            end += 1;
        }
        if end == rest.len() && !at_end {
            return Ok(Step::NeedMore);
        }
        if end == 0 || !number_ok(&rest[..end]) {
            return Err(syntax("número inválido"));
        }
        self.i += end;
        self.phase = self.skip_next;
        Ok(Step::Continue)
    }

    fn skip_ws(&mut self, bytes: &[u8]) -> bool {
        while self.i < bytes.len() && is_ws(bytes[self.i]) {
            self.i += 1;
        }
        self.i < bytes.len()
    }

    fn end_or_more(&self, at_end: bool, error: ParseError) -> Result<Step, ParseError> {
        if at_end {
            Err(error)
        } else {
            Ok(Step::NeedMore)
        }
    }
}

fn empty_or_truncated(bytes: &[u8]) -> ParseError {
    let text = std::str::from_utf8(bytes).unwrap_or("");
    if text.trim().is_empty() {
        ParseError::Empty { path: None }
    } else {
        syntax("JSON truncado")
    }
}

fn lone_surrogate() -> ParseError {
    ParseError::Encoding {
        message: "surrogate suelto".to_owned(),
        path: None,
    }
}

fn syntax(message: &str) -> ParseError {
    ParseError::Syntax {
        message: message.to_owned(),
        line: None,
        column: None,
        path: None,
    }
}

fn is_ws(byte: u8) -> bool {
    matches!(byte, b' ' | b'\n' | b'\r' | b'\t')
}

fn is_number_byte(byte: u8) -> bool {
    matches!(byte, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
}

fn number_ok(bytes: &[u8]) -> bool {
    let text = std::str::from_utf8(bytes).unwrap_or("");
    let mut chars = text.chars();
    if chars.as_str().starts_with('-') {
        chars.next();
    }
    match chars.next() {
        Some('0') => {}
        Some(character) if character.is_ascii_digit() => {
            while chars
                .as_str()
                .starts_with(|item: char| item.is_ascii_digit())
            {
                chars.next();
            }
        }
        Some(_) | None => return false,
    }
    if chars.as_str().starts_with('.') {
        chars.next();
        if !chars
            .as_str()
            .starts_with(|item: char| item.is_ascii_digit())
        {
            return false;
        }
        while chars
            .as_str()
            .starts_with(|item: char| item.is_ascii_digit())
        {
            chars.next();
        }
    }
    if chars.as_str().starts_with(['e', 'E']) {
        chars.next();
        if chars.as_str().starts_with(['+', '-']) {
            chars.next();
        }
        if !chars
            .as_str()
            .starts_with(|item: char| item.is_ascii_digit())
        {
            return false;
        }
        while chars
            .as_str()
            .starts_with(|item: char| item.is_ascii_digit())
        {
            chars.next();
        }
    }
    chars.next().is_none()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{DocKind, Header, Scan};
    use proptest::prelude::*;

    fn de_a_un_byte(bytes: &[u8], kind: DocKind) -> Header {
        let mut scan = Scan::new(kind);
        for end in 0..=bytes.len() {
            if let Some(header) = scan.poll(&bytes[..end]).expect("scan") {
                return header;
            }
        }
        scan.finish(bytes).expect("fin")
    }

    #[test]
    fn el_show_corta_en_el_nombre() {
        let bytes = r#"["uni-1",{"name":"Ñandú","slides":{"a":[1,2,3]}"#.as_bytes();
        let header = de_a_un_byte(bytes, DocKind::Show);
        assert_eq!(header.id.as_deref(), Some("uni-1"));
        assert_eq!(header.name.as_deref(), Some("Ñandú"));
    }

    #[test]
    fn la_biblia_suelta_no_tiene_id() {
        let bytes = br#"{"copyright":"x","name":"Texto","books":["#;
        let header = de_a_un_byte(bytes, DocKind::Bible);
        assert!(header.id.is_none());
        assert_eq!(header.name.as_deref(), Some("Texto"));
    }

    #[test]
    fn el_nombre_despues_de_otro_campo() {
        let bytes = br#"["b1",{"metadata":{"language":"es"},"name":"Uno","books":[]}]"#;
        let header = de_a_un_byte(bytes, DocKind::Bible);
        assert_eq!(header.id.as_deref(), Some("b1"));
        assert_eq!(header.name.as_deref(), Some("Uno"));
    }

    #[test]
    fn un_escape_unicode() {
        let header = de_a_un_byte(
            r#"["id",{"name":"\u00d1and\u00fa"}]"#.as_bytes(),
            DocKind::Show,
        );
        assert_eq!(header.name.as_deref(), Some("Ñandú"));
    }

    #[test]
    fn un_show_que_es_objeto_no_es_tupla() {
        let mut scan = Scan::new(DocKind::Show);
        let error = scan.finish(br#"{"name":"X"}"#).expect_err("tupla");
        assert!(matches!(error, ih_model::ParseError::NotTuple { .. }));
    }

    #[test]
    fn un_name_vacio_no_corta_y_sigue_el_real() {
        let bytes = r#"["id",{"name":"","slides":{"a":{"name":"anidado"}},"name":"Real"}]"#;
        let header = de_a_un_byte(bytes.as_bytes(), DocKind::Show);
        assert_eq!(header.id.as_deref(), Some("id"));
        assert_eq!(header.name.as_deref(), Some("Real"));
        assert!(!header.name_rejected);
        let solo = de_a_un_byte(br#"["id",{"name":""}]"#, DocKind::Show);
        assert_eq!(solo.id.as_deref(), Some("id"));
        assert!(solo.name.is_none());
    }

    #[test]
    fn el_name_anidado_no_es_el_de_la_raiz() {
        let bytes = r#"["id",{"slides":{"a":{"name":"anidado","items":[{"name":"otro"}]}},"meta":{"name":"tampoco"},"name":"Raíz"}]"#;
        let header = de_a_un_byte(bytes.as_bytes(), DocKind::Show);
        assert_eq!(header.id.as_deref(), Some("id"));
        assert_eq!(header.name.as_deref(), Some("Raíz"));
        assert!(!header.name_rejected);
    }

    #[test]
    fn un_par_surrogate_en_el_id_y_en_el_name_coincide_con_el_parse() {
        let bytes = r#"["\ud83d\ude4c",{"slides":{"a":{"name":"anidado"}},"name":"Alabanza \ud83d\ude4c"}]"#;
        let header = de_a_un_byte(bytes.as_bytes(), DocKind::Show);
        let file = ih_model::parse_show(bytes.as_bytes()).expect("parse");
        assert_eq!(header.id.as_deref(), Some(file.id.as_str()));
        assert_eq!(
            header.name.as_deref(),
            file.show.name.typed().map(String::as_str)
        );
        assert_eq!(header.id.as_deref(), Some("\u{1F64C}"));
        assert_eq!(header.name.as_deref(), Some("Alabanza \u{1F64C}"));
    }

    #[test]
    fn un_surrogate_suelto_en_el_name_no_tira_el_id() {
        let bytes = br#"["queda",{"name":"Alabanza \uD800","slides":{}}]"#;
        let header = de_a_un_byte(bytes, DocKind::Show);
        assert_eq!(header.id.as_deref(), Some("queda"));
        assert!(header.name.is_none());
        assert!(header.name_rejected);
        assert!(ih_model::parse_show(bytes).is_err());
    }

    #[test]
    fn un_surrogate_suelto_en_el_id_no_es_id() {
        let bytes = br#"["\uD800",{"name":"X"}]"#;
        let mut scan = Scan::new(DocKind::Show);
        let error = scan.finish(bytes).expect_err("id");
        assert!(matches!(error, ih_model::ParseError::Encoding { .. }));
        assert!(ih_model::parse_show(bytes).is_err());
    }

    proptest! {
        #[test]
        fn el_encabezado_coincide_con_el_parse_completo(
            id in texto_json(),
            name in texto_json(),
            escapado in any::<bool>(),
        ) {
            let id_json = json_atom(&id, escapado);
            let name_json = json_atom(&name, escapado);
            let bytes = format!(
                r#"[{id_json},{{"slides":{{"s":{{"name":"anidado","items":[{{"name":"otro"}}]}}}},"name":{name_json}}}]"#
            );
            let header = de_a_un_byte(bytes.as_bytes(), DocKind::Show);
            let file = ih_model::parse_show(bytes.as_bytes()).expect("parse");
            prop_assert_eq!(header.id.as_deref(), Some(file.id.as_str()));
            prop_assert_eq!(
                header.name.as_deref(),
                file.show.name.typed().map(String::as_str)
            );
            prop_assert!(!header.name_rejected);
            prop_assert_eq!(header.name.as_deref(), Some(name.as_str()));
        }
    }

    fn texto_json() -> impl Strategy<Value = String> {
        proptest::collection::vec(any::<char>(), 1..=8)
            .prop_map(|chars| chars.into_iter().collect())
    }

    fn json_atom(text: &str, escaped: bool) -> String {
        if !escaped {
            return serde_json::to_string(text).expect("json");
        }
        let mut out = String::from("\"");
        for character in text.chars() {
            let point = u32::from(character);
            match character {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\u{0008}' => out.push_str("\\b"),
                '\u{000c}' => out.push_str("\\f"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                _ if point > 0xFFFF => {
                    let value = point - 0x1_0000;
                    let high = 0xD800 + (value >> 10);
                    let low = 0xDC00 + (value & 0x3FF);
                    out.push_str(&format!("\\u{high:04x}\\u{low:04x}"));
                }
                _ if !(0x20..0x7F).contains(&point) => {
                    out.push_str(&format!("\\u{point:04x}"));
                }
                _ => out.push(character),
            }
        }
        out.push('"');
        out
    }
}
