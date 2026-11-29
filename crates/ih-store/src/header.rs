//! Id y `name` sin armar el árbol del show o de la biblia.
//!
//! El id está adentro del JSON, así que hay que leer el archivo. Del
//! objeto de arriba (el show, o el cuerpo de la biblia) se recorren las
//! claves y se saltean los valores. Gana el último `name` string de esa
//! raíz, como `JSON.parse` (`files.ts:1377`, `parseJSON` en
//! `files.ts:1373-1390`). Un `name` adentro de `slides`, `books` u otro
//! valor no cuenta: ese valor se saltea entero. No se construyen slides ni
//! books. El costo es lineal en lo leído. Los bytes ya consumidos se
//! sueltan, así que la memoria extra es el id y el nombre.
//!
//! Un `.fsb` no lee el valor de `books`. Decisión aprobada: el listado usa
//! el último `name` string de la raíz que aparece antes de esa clave.
//! `readBiblesFolder` (`responsesMain.ts:338-345`) lista por el archivo
//! (`name.replace(/\.fsb$/i, "")`, línea 343) y no parsea. El JSON se lee
//! cuando `loadScripture` (`responsesMain.ts:311-319`) llama a `loadFile`
//! (`files.ts:447-459`) y de ahí a `parseJSON` (`files.ts:1373-1390`).
//! Un `name` posterior a `books` lo ve [`crate::DataRoot::load_bible`],
//! que se queda con el último. En esta máquina, leer las 5 biblias del
//! bench enteras (5 426 815 bytes cada una) pasaba `open_root` de 14,8 ms
//! de mediana a 49,3 ms; el RSS pico seguía en 5 680 KiB. Con el corte,
//! 13,1 ms de mediana, 13,9 ms de p95 y 5 688 KiB.
//!
//! La lectura es de a 8 KiB, con una sola apertura. Lo ya consumido se
//! suelta y la capacidad del buffer vuelve al bloque: no se guarda el
//! prefijo hasta el `name`. El BOM UTF-8 se mira en ese primer bloque: si
//! está, no se parsea. Una lectura que devuelve menos de 3 bytes no
//! decide; se sigue hasta tener 3 o hasta EOF. El tope cuenta los bytes
//! leídos (`total`), no `buf.len()`: con el `drain` ese largo no llega a
//! [`crate::MAX_DOCUMENT_BYTES`], y un archivo que crece mientras se lee
//! lo cortaría `take` sin devolver [`crate::FileFailure::TooLarge`].
//!
//! Un `name` `""` gana si es el último, como `JSON.parse`. El índice no
//! lo muestra: usa el tallo. FreeShow, al abrir (`loadShow`,
//! `responsesMain.ts:348-353` → `parseJSON`), se queda con el vacío. Es
//! divergencia de presentación. Si después hay otro con texto, gana ese.
//! Un `name` que no es string también pisa al anterior. Si el archivo se
//! corta después de un valor de la raíz, el encabezado igual cierra con
//! lo leído (M28).
//! [`crate::DataRoot::load_show`] y [`crate::DataRoot::load_bible`] usan el
//! parser completo, que también se queda con la última clave.

use crate::error::FileFailure;
use crate::paths::{self, MAX_DOCUMENT_BYTES};
use camino::Utf8Path;
use ih_model::ParseError;
use std::io::Read;

#[cfg(test)]
use std::cell::Cell;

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
const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

pub(crate) enum HeaderRead {
    Parsed(Header),
    /// `EF BB BF` adelante. FreeShow no abre el archivo: el índice no saca id.
    LeadingBom,
}

pub(crate) fn read_header(path: &Utf8Path, kind: DocKind) -> Result<HeaderRead, FileFailure> {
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
    read_header_from(&mut limited, kind, || {
        paths::metadata(path).map(|meta| meta.len()).unwrap_or(0)
    })
}

/// Una sola pasada sobre `reader`. El BOM se decide con los primeros bytes
/// de esta lectura, no con otra apertura. Si `read` devuelve menos de 3
/// bytes y el archivo sigue, no se toma esa tanda como «no hay BOM».
pub(crate) fn read_header_from(
    reader: &mut impl Read,
    kind: DocKind,
    len_now: impl Fn() -> u64,
) -> Result<HeaderRead, FileFailure> {
    read_header_limited(reader, kind, len_now, MAX_DOCUMENT_BYTES)
}

/// `limit` es [`MAX_DOCUMENT_BYTES`] en la lectura real. Los tests lo bajan
/// para disparar [`FileFailure::TooLarge`] sin un archivo de 256 MiB.
fn read_header_limited(
    reader: &mut impl Read,
    kind: DocKind,
    len_now: impl Fn() -> u64,
    limit: u64,
) -> Result<HeaderRead, FileFailure> {
    let mut buf = Vec::with_capacity(CHUNK);
    let mut scan = Scan::new(kind);
    let mut chunk = [0u8; CHUNK];
    let mut bom_checked = false;
    let mut total = 0u64;
    loop {
        let read = reader
            .read(&mut chunk)
            .map_err(|error| FileFailure::io(&error))?;
        if read == 0 {
            if !bom_checked && buf.starts_with(&UTF8_BOM) {
                return Ok(HeaderRead::LeadingBom);
            }
            return scan
                .finish(&buf)
                .map(HeaderRead::Parsed)
                .map_err(FileFailure::Parse);
        }
        // `drain` deja `buf.len()` en el resto del bloque. El tope mira
        // todo lo leído: si el archivo crece, `take(limit + 1)` corta y,
        // sin este total, `finish` devolvería el encabezado parcial (M28).
        total += read as u64;
        if total > limit {
            return Err(FileFailure::TooLarge {
                len: len_now().max(total),
                limit,
            });
        }
        if buf.len() + read > buf.capacity() {
            buf.reserve_exact(read);
        }
        buf.extend_from_slice(&chunk[..read]);
        #[cfg(test)]
        note_header_buf(buf.capacity());
        if !bom_checked {
            if buf.len() < 3 {
                continue;
            }
            bom_checked = true;
            if buf.starts_with(&UTF8_BOM) {
                return Ok(HeaderRead::LeadingBom);
            }
        }
        if let Some(header) = scan.poll(&buf).map_err(FileFailure::Parse)? {
            return Ok(HeaderRead::Parsed(header));
        }
        if scan.i > 0 {
            buf.drain(..scan.i);
            scan.i = 0;
            if buf.capacity() > CHUNK {
                buf.shrink_to(CHUNK);
            }
        }
    }
}

#[cfg(test)]
thread_local! {
    static HEADER_BUF_PEAK: Cell<usize> = const { Cell::new(0) };
}

#[cfg(test)]
fn note_header_buf(capacity: usize) {
    HEADER_BUF_PEAK.with(|peak| {
        if capacity > peak.get() {
            peak.set(capacity);
        }
    });
}

#[cfg(test)]
fn reset_header_buf_peak() {
    HEADER_BUF_PEAK.with(|peak| peak.set(0));
}

#[cfg(test)]
fn header_buf_peak() -> usize {
    HEADER_BUF_PEAK.with(|peak| peak.get())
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
    key_is_books: bool,
    /// High surrogate (`\uD800`–`\uDBFF`) esperando el low.
    pending_high: Option<u16>,
    name_rejected: bool,
    skip_depth: u32,
    skip_string: bool,
    skip_escape: bool,
    /// A dónde vuelve el salto cuando el valor termina.
    skip_next: Phase,
    /// El valor que se está salteando es un `name` que no es string.
    /// Al terminar, pisa el `name` anterior: `JSON.parse` se queda con
    /// la última clave.
    skip_clears_name: bool,
    /// Ya cerró un valor de la raíz. Un corte después no tira el id (M28).
    root_value: bool,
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
            key_is_books: false,
            pending_high: None,
            name_rejected: false,
            skip_depth: 0,
            skip_string: false,
            skip_escape: false,
            skip_next: Phase::AfterValue,
            skip_clears_name: false,
            root_value: false,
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
            match self.once(bytes, at_end) {
                Ok(Step::Done) => return Ok(Some(self.header())),
                Ok(Step::NeedMore) => return Ok(None),
                Ok(Step::Continue) => {}
                // Después de un valor de la raíz, un corte o un resto inválido
                // no tira el id. `load_*` es el que falla (M28).
                Err(_) if self.name.is_some() || self.name_rejected || self.root_value => {
                    return Ok(Some(self.header()));
                }
                Err(error) => return Err(error),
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
        self.enter_skip(Phase::AfterId, false);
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
        // Decisión aprobada: el índice no lee `books`. `readBiblesFolder`
        // (responsesMain.ts:338-345) lista por el archivo. El último `name`
        // de todo el JSON lo ve `load_bible`.
        if self.kind == DocKind::Bible && self.key_is_books {
            self.phase = Phase::Done;
            return Ok(Step::Done);
        }
        self.enter_skip(Phase::AfterValue, is_name);
        Ok(Step::Continue)
    }

    fn enter_skip(&mut self, next: Phase, clear_name: bool) {
        self.phase = Phase::Skip;
        self.skip_depth = 0;
        self.skip_string = false;
        self.skip_escape = false;
        self.skip_next = next;
        self.skip_clears_name = clear_name;
    }

    fn leave_skip(&mut self) -> Step {
        if self.skip_clears_name {
            self.name = None;
            self.skip_clears_name = false;
        }
        if self.skip_next == Phase::AfterValue {
            self.root_value = true;
        }
        self.phase = self.skip_next;
        Step::Continue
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
                self.key_is_books = text == "books";
                self.phase = Phase::Colon(self.key_is_name);
                Ok(Step::Continue)
            }
            Dest::Name => {
                // `JSON.parse` (`files.ts:1377`) se queda con la última
                // clave. `""` no es un nombre: el índice usa el tallo.
                if text.is_empty() {
                    self.name = None;
                } else {
                    self.name = Some(text);
                    self.name_rejected = false;
                }
                self.root_value = true;
                self.phase = Phase::AfterValue;
                Ok(Step::Continue)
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
                            return Ok(self.leave_skip());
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
                        return Ok(self.leave_skip());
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
            return Ok(self.leave_skip());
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
        Ok(self.leave_skip())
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
    use super::{
        CHUNK, DocKind, FileFailure, Header, HeaderRead, Scan, header_buf_peak, read_header_from,
        read_header_limited, reset_header_buf_peak,
    };
    use proptest::prelude::*;
    use std::io::Read;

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
    fn el_ultimo_name_de_la_raiz_gana() {
        let bytes = r#"["id",{"name":"Primero","slides":{"a":{"name":"anidado","items":[{"name":"otro"}]}},"name":"Segundo"}]"#;
        let header = de_a_un_byte(bytes.as_bytes(), DocKind::Show);
        assert_eq!(header.id.as_deref(), Some("id"));
        assert_eq!(header.name.as_deref(), Some("Segundo"));
        assert!(!header.name_rejected);
        // `parse_show` estricto rechaza la clave repetida. `load_show` usa
        // `parse_show_compat`, que se queda con la última (`files.ts:1377`).
        let compat = ih_model::parse_show_compat(bytes.as_bytes()).expect("parse");
        let ih_model::CompatShow::Recovered { file, warning } = compat else {
            panic!("se esperaba el rescate de la clave repetida");
        };
        assert_eq!(warning, ih_model::CompatWarning::DuplicateKeys);
        assert_eq!(
            header.name.as_deref(),
            file.show.name.typed().map(String::as_str)
        );
    }

    #[test]
    fn el_ultimo_name_vacio_no_deja_el_anterior() {
        let bytes = br#"["id",{"name":"Primero","slides":{"a":{"name":"anidado"}},"name":""}]"#;
        let header = de_a_un_byte(bytes, DocKind::Show);
        assert_eq!(header.id.as_deref(), Some("id"));
        assert!(header.name.is_none());
        assert!(!header.name_rejected);
    }

    #[test]
    fn un_name_que_no_es_string_pisa_al_anterior() {
        let bytes = br#"["id",{"name":"Primero","name":1,"slides":{}}]"#;
        let header = de_a_un_byte(bytes, DocKind::Show);
        assert_eq!(header.id.as_deref(), Some("id"));
        assert!(header.name.is_none());
        assert!(!header.name_rejected);
    }

    #[test]
    fn la_biblia_se_queda_con_el_ultimo_name_antes_de_books() {
        let bytes = br#"["b1",{"name":"Uno","name":"Dos","books":[{"name":"Genesis"}]}]"#;
        let header = de_a_un_byte(bytes, DocKind::Bible);
        assert_eq!(header.id.as_deref(), Some("b1"));
        assert_eq!(header.name.as_deref(), Some("Dos"));
        assert!(!header.name_rejected);
    }

    #[test]
    fn un_name_despues_de_books_no_entra_si_ya_habia_uno() {
        let bytes = br#"["b1",{"name":"Uno","books":[{"name":"Genesis"}],"name":"Dos"}]"#;
        let header = de_a_un_byte(bytes, DocKind::Bible);
        assert_eq!(header.id.as_deref(), Some("b1"));
        assert_eq!(header.name.as_deref(), Some("Uno"));
    }

    #[test]
    fn sin_name_antes_de_books_no_se_lee_el_de_despues() {
        let bytes = br#"["b1",{"copyright":"x","books":[{"name":"Genesis"}],"name":"Tardia"}]"#;
        let header = de_a_un_byte(bytes, DocKind::Bible);
        assert_eq!(header.id.as_deref(), Some("b1"));
        assert!(header.name.is_none());
    }

    #[test]
    fn un_corte_entre_dos_name_se_queda_con_el_primero() {
        let bytes = br#"["id",{"name":"Primero","name":"#;
        let header = de_a_un_byte(bytes, DocKind::Show);
        assert_eq!(header.id.as_deref(), Some("id"));
        assert_eq!(header.name.as_deref(), Some("Primero"));
        assert!(!header.name_rejected);
    }

    /// `read` de a un byte: menos de 3 no es EOF. El BOM igual se ve.
    struct DeAUnByte<'a> {
        rest: &'a [u8],
    }

    impl Read for DeAUnByte<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.rest.is_empty() || buf.is_empty() {
                return Ok(0);
            }
            buf[0] = self.rest[0];
            self.rest = &self.rest[1..];
            Ok(1)
        }
    }

    #[test]
    fn un_read_de_a_un_byte_no_se_saltea_el_bom() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(br#"["bom",{"name":"Canto","name":"Otro"}]"#);
        let mut reader = DeAUnByte { rest: &bytes };
        let got = read_header_from(&mut reader, DocKind::Show, || 0).expect("lectura");
        assert!(matches!(got, HeaderRead::LeadingBom));
    }

    #[test]
    fn un_read_de_a_un_byte_lee_el_ultimo_name() {
        let bytes =
            br#"["id",{"name":"Primero","slides":{"a":{"name":"anidado"}},"name":"Segundo"}]"#;
        let mut reader = DeAUnByte { rest: bytes };
        let got = read_header_from(&mut reader, DocKind::Show, || 0).expect("lectura");
        let HeaderRead::Parsed(header) = got else {
            panic!("se esperaba el encabezado, llegó BOM");
        };
        assert_eq!(header.id.as_deref(), Some("id"));
        assert_eq!(header.name.as_deref(), Some("Segundo"));
        assert!(!header.name_rejected);
    }

    /// `read` de a un byte y no hay EOF. El `drain` deja `buf.len()` chico:
    /// el tope tiene que mirar el total, no el buffer.
    struct NoTermina;

    impl Read for NoTermina {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if buf.is_empty() {
                return Ok(0);
            }
            buf[0] = b' ';
            Ok(1)
        }
    }

    #[test]
    fn un_reader_que_no_termina_dispara_too_large() {
        let mut reader = NoTermina;
        let Err(error) = read_header_limited(&mut reader, DocKind::Show, || 0, 32) else {
            panic!("se esperaba TooLarge");
        };
        let FileFailure::TooLarge { len, limit } = error else {
            panic!("se esperaba TooLarge");
        };
        assert_eq!(limit, 32);
        assert!(len > limit, "{len}");
        assert!(len < 1024, "no tiene que leer de más: {len}");
    }

    #[test]
    fn el_buffer_no_guarda_el_prefijo_hasta_el_name() {
        reset_header_buf_peak();
        let mut json = String::from(r#"["id",{"slides":""#);
        json.push_str(&"a".repeat(CHUNK * 4));
        json.push_str(r#"","name":"Tarde"}]"#);
        let bytes = json.into_bytes();
        let mut reader = std::io::Cursor::new(bytes);
        let got = read_header_from(&mut reader, DocKind::Show, || 0).expect("lectura");
        let HeaderRead::Parsed(header) = got else {
            panic!("se esperaba el encabezado, llegó BOM");
        };
        assert_eq!(header.name.as_deref(), Some("Tarde"));
        let peak = header_buf_peak();
        assert!(
            (CHUNK..=CHUNK * 2).contains(&peak),
            "el buffer se quedó con el prefijo: pico {peak}, bloque {CHUNK}"
        );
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
