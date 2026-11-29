//! Errores de parseo. Ningún camino de esta variante hace `unwrap` ni `expect`.

use thiserror::Error;

/// Marca interna para distinguir «esto no es una tupla [id, show]» de otros
/// errores de datos. No es texto para la UI.
pub(crate) const NOT_TUPLE_MARK: &str = "ih-model-not-tuple";

/// Fallo al leer un `.show`. El archivo en disco no se toca: estas funciones
/// no escriben.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// Bytes vacíos o solo espacios. No se borra el archivo (Electron sí borra
    /// un `settings.json` ilegible).
    #[error("el archivo está vacío")]
    Empty { path: Option<String> },

    /// JSON truncado o inválido. El modo estricto no corta en `}}]`.
    #[error("JSON inválido: {message}")]
    Syntax {
        message: String,
        line: Option<usize>,
        column: Option<usize>,
        path: Option<String>,
    },

    /// UTF-16, UTF-8 inválido o un surrogate suelto. No se adivina el encoding.
    #[error("encoding no soportado: {message}")]
    Encoding {
        message: String,
        path: Option<String>,
    },

    /// El valor es JSON, pero no es la tupla `[id, show]`. Un objeto suelto
    /// entra acá, igual que `parseShow`.
    #[error("un .show tiene que ser la tupla [id, show]")]
    NotTuple { path: Option<String> },

    /// JSON bien formado con un tipo que este modelo no acepta (un slide que
    /// es un string, un `pos` que es un objeto).
    #[error("el .show no tiene la forma esperada: {message}")]
    Shape {
        message: String,
        line: Option<usize>,
        column: Option<usize>,
        path: Option<String>,
    },
}

impl ParseError {
    pub(crate) fn empty() -> Self {
        Self::Empty { path: None }
    }

    pub(crate) fn encoding(message: impl Into<String>) -> Self {
        Self::Encoding {
            message: message.into(),
            path: None,
        }
    }

    pub(crate) fn not_tuple() -> Self {
        Self::NotTuple { path: None }
    }
}
