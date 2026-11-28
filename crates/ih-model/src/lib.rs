//! Modelo de datos de Iglesia Hub.
//!
//! Los tipos de archivo de `FreeShow` entran en PRs posteriores. Este crate
//! solo deja el paquete en el workspace.

#![forbid(unsafe_code)]

/// Marca de que el crate de modelo está en el workspace.
///
/// No es un archivo de `FreeShow`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModelMarker;

#[cfg(test)]
mod tests {
    use super::ModelMarker;

    #[test]
    fn la_marca_se_copia_igual() {
        let marca = ModelMarker;
        let copia = marca;
        assert_eq!(marca, copia);
    }
}
