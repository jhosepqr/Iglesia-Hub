//! Grafía al guardar.
//!
//! Un entero que serde_json guardó como `u64` o `i64` sale con
//! `to_string()`, con todos los dígitos. No se mira si entra exacto en
//! `f64`: ese chequeo satura (`u64::MAX as f64 as u64` vuelve a ser
//! `u64::MAX`) y además no es la grafía de JS. `ryu-js` queda solo para
//! los `f64`. Un cero con signo sale `0`. Un `f64` no finito no es JSON:
//! sale `null`, que es lo que FreeShow escribe si el valor ya era Infinity.

use serde_json::Number;
use serde_json::ser::Formatter;
use std::io;

pub(crate) struct JsFormatter;

impl Formatter for JsFormatter {
    fn write_i64<W>(&mut self, writer: &mut W, value: i64) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(value.to_string().as_bytes())
    }

    fn write_u64<W>(&mut self, writer: &mut W, value: u64) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(value.to_string().as_bytes())
    }

    fn write_f32<W>(&mut self, writer: &mut W, value: f32) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.write_f64(writer, f64::from(value))
    }

    fn write_f64<W>(&mut self, writer: &mut W, value: f64) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(format_f64(value).as_bytes())
    }
}

pub(crate) fn format_f64(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    if !value.is_finite() {
        return "null".to_owned();
    }
    let mut buffer = ryu_js::Buffer::new();
    buffer.format_finite(value).to_owned()
}

/// Entero (`u64`/`i64`) con `to_string()`. Un `f64` con `JSON.stringify`.
///
/// `as_u64` / `as_i64` solo responden si el número quedó guardado como
/// entero. `18446744073709552000` no entra en `u64`, queda en `f64` y
/// sigue por `ryu-js`.
pub(crate) fn js_number_token(number: &Number) -> String {
    if let Some(value) = number.as_u64() {
        return value.to_string();
    }
    if let Some(value) = number.as_i64() {
        return value.to_string();
    }
    match number.as_f64() {
        Some(value) => format_f64(value),
        None => number.to_string(),
    }
}
