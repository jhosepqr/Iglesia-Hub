//! Grafía de `JSON.stringify` / `Number.prototype.toString`.
//!
//! `ryu-js` implementa ese algoritmo. Un cero con signo sale `0`. Un
//! `f64` no finito no es JSON: sale `null`, que es lo que FreeShow
//! escribe si el valor ya era Infinity.

use serde_json::Number;
use serde_json::ser::Formatter;
use std::io;

pub(crate) struct JsFormatter;

impl Formatter for JsFormatter {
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

/// Entero exacto en `f64` con todos sus dígitos. Si no entra exacto, la
/// grafía es la del `f64` (lo que hace `JSON.stringify`).
pub(crate) fn js_number_token(number: &Number) -> String {
    if let Some(value) = number.as_u64() {
        if u64_exact_in_f64(value) {
            return value.to_string();
        }
        return format_f64(value as f64);
    }
    if let Some(value) = number.as_i64() {
        if i64_exact_in_f64(value) {
            return value.to_string();
        }
        return format_f64(value as f64);
    }
    match number.as_f64() {
        Some(value) => format_f64(value),
        None => number.to_string(),
    }
}

fn u64_exact_in_f64(value: u64) -> bool {
    let as_float = value as f64;
    as_float.is_finite() && as_float as u64 == value
}

fn i64_exact_in_f64(value: i64) -> bool {
    let as_float = value as f64;
    as_float.is_finite() && as_float as i64 == value
}
