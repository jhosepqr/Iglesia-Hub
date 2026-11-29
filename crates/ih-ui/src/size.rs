//! Tamaño de la ventana.
//!
//! `--size 1600x900` gana sobre la variable `IH_UI_SIZE`. Si no hay ninguno
//! de los dos, queda el tamaño de la consola.

/// Tamaño en píxeles lógicos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowSize {
    pub width: u32,
    pub height: u32,
}

/// 1440×900, el tamaño con el que se abre la consola si nadie pide otro.
pub const DEFAULT_WINDOW: WindowSize = WindowSize {
    width: 1440,
    height: 900,
};

const MIN_WIDTH: u32 = 640;
const MIN_HEIGHT: u32 = 360;
const MAX_WIDTH: u32 = 3840;
const MAX_HEIGHT: u32 = 2160;

/// Resuelve el tamaño. Un valor mal formado es un error, no el default.
pub fn resolve_window_size<I, S>(args: I, env: Option<&str>) -> Result<WindowSize, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut from_args = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let arg = arg.as_ref();
        if let Some(spec) = arg.strip_prefix("--size=") {
            from_args = Some(parse_size(spec)?);
        } else if arg == "--size" {
            let Some(spec) = args.next() else {
                return Err("falta el valor de --size (ancho x alto)".to_string());
            };
            from_args = Some(parse_size(spec.as_ref())?);
        }
    }
    if let Some(size) = from_args {
        return Ok(size);
    }
    if let Some(spec) = env.filter(|spec| !spec.is_empty()) {
        return parse_size(spec);
    }
    Ok(DEFAULT_WINDOW)
}

fn parse_size(spec: &str) -> Result<WindowSize, String> {
    let Some((width, height)) = spec.split_once(['x', 'X']) else {
        return Err(format!(
            "tamaño '{spec}': usá anchoxalto, por ejemplo 1600x900"
        ));
    };
    let width: u32 = width
        .trim()
        .parse()
        .map_err(|_| format!("ancho inválido en '{spec}'"))?;
    let height: u32 = height
        .trim()
        .parse()
        .map_err(|_| format!("alto inválido en '{spec}'"))?;
    if !(MIN_WIDTH..=MAX_WIDTH).contains(&width) || !(MIN_HEIGHT..=MAX_HEIGHT).contains(&height) {
        return Err(format!(
            "tamaño {width}x{height} fuera de rango ({MIN_WIDTH}–{MAX_WIDTH} × {MIN_HEIGHT}–{MAX_HEIGHT})"
        ));
    }
    Ok(WindowSize { width, height })
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_WINDOW, resolve_window_size};

    #[test]
    fn sin_nada_usa_el_default() {
        assert_eq!(
            resolve_window_size(std::iter::empty::<&str>(), None).unwrap(),
            DEFAULT_WINDOW
        );
        assert_eq!(
            resolve_window_size(std::iter::empty::<&str>(), Some("")).unwrap(),
            DEFAULT_WINDOW
        );
    }

    #[test]
    fn la_variable_pide_1600x900() {
        let size = resolve_window_size(std::iter::empty::<&str>(), Some("1600x900")).unwrap();
        assert_eq!((size.width, size.height), (1600, 900));
    }

    #[test]
    fn el_argumento_pisa_la_variable() {
        let size = resolve_window_size(["--size", "1280x720"], Some("1600x900")).unwrap();
        assert_eq!((size.width, size.height), (1280, 720));
        let size = resolve_window_size(["--size=1920x1080"], Some("1600x900")).unwrap();
        assert_eq!((size.width, size.height), (1920, 1080));
    }

    #[test]
    fn un_tamaño_mal_formado_falla() {
        let error = resolve_window_size(std::iter::empty::<&str>(), Some("grande")).unwrap_err();
        assert!(error.contains("1600x900"), "{error}");
        assert!(
            resolve_window_size(["--size"], None::<&str>).is_err(),
            "falta el valor"
        );
        assert!(resolve_window_size(std::iter::empty::<&str>(), Some("10x10")).is_err());
    }
}
