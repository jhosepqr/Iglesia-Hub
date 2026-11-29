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

/// Qué ventana abrir. El tamaño es el mismo en los cuatro casos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowMode {
    /// Consola con la señal de mentira del medidor.
    Console,
    /// Consola con los tres canales muteados. El medidor no pide ticks.
    Muted,
    /// Ventana vacía, sin consola y sin pedir cuadros.
    Empty,
    /// Ventana vacía que se avisa a la frecuencia del medidor.
    Pulse,
}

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

/// `--data PATH` o `IH_UI_DATA`. El argumento gana. Vacío no es una carpeta.
pub fn resolve_data_arg<I, S>(args: I, env: Option<&str>) -> Result<Option<String>, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut from_args = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let arg = arg.as_ref();
        if let Some(value) = arg.strip_prefix("--data=") {
            if value.is_empty() {
                return Err("falta el valor de --data (una carpeta)".to_string());
            }
            from_args = Some(value.to_owned());
        } else if arg == "--data" {
            let Some(value) = args.next() else {
                return Err("falta el valor de --data (una carpeta)".to_string());
            };
            let value = value.as_ref();
            if value.is_empty() {
                return Err("falta el valor de --data (una carpeta)".to_string());
            }
            from_args = Some(value.to_owned());
        }
    }
    if from_args.is_some() {
        return Ok(from_args);
    }
    match env {
        Some(value) if !value.is_empty() => Ok(Some(value.to_owned())),
        Some(_) | None => Ok(None),
    }
}

/// `--empty`, `--muted` o `--pulse`. Sin ninguno, la consola de siempre.
/// Dos distintos juntos son un error. El resto de los argumentos no importa.
pub fn resolve_window_mode<I, S>(args: I) -> Result<WindowMode, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut mode = WindowMode::Console;
    for arg in args {
        let next = match arg.as_ref() {
            "--empty" => WindowMode::Empty,
            "--muted" => WindowMode::Muted,
            "--pulse" => WindowMode::Pulse,
            _ => continue,
        };
        if mode != WindowMode::Console && mode != next {
            return Err("no se puede combinar --empty, --muted y --pulse".to_string());
        }
        mode = next;
    }
    Ok(mode)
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
    use super::{
        DEFAULT_WINDOW, WindowMode, resolve_data_arg, resolve_window_mode, resolve_window_size,
    };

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

    #[test]
    fn empty_y_muted_eligen_la_ventana() {
        assert_eq!(
            resolve_window_mode(std::iter::empty::<&str>()).unwrap(),
            WindowMode::Console
        );
        assert_eq!(
            resolve_window_mode(["--size", "1280x720", "--empty"]).unwrap(),
            WindowMode::Empty
        );
        assert_eq!(resolve_window_mode(["--muted"]).unwrap(), WindowMode::Muted);
        assert_eq!(resolve_window_mode(["--pulse"]).unwrap(), WindowMode::Pulse);
        assert_eq!(
            resolve_window_mode(["--pulse", "--pulse"]).unwrap(),
            WindowMode::Pulse
        );
        assert!(resolve_window_mode(["--empty", "--muted"]).is_err());
        assert!(resolve_window_mode(["--muted", "--empty"]).is_err());
        assert!(resolve_window_mode(["--empty", "--pulse"]).is_err());
        assert!(resolve_window_mode(["--pulse", "--muted"]).is_err());
        assert!(resolve_window_mode(["--muted", "--pulse"]).is_err());
    }

    #[test]
    fn el_argumento_de_datos_pisa_la_variable() {
        let data = resolve_data_arg(["--data", "Shows"], Some("otro")).unwrap();
        assert_eq!(data.as_deref(), Some("Shows"));
        let data = resolve_data_arg(["--data=/tmp/iglesia"], Some("otro")).unwrap();
        assert_eq!(data.as_deref(), Some("/tmp/iglesia"));
    }

    #[test]
    fn sin_datos_usa_la_variable_o_nada() {
        assert_eq!(
            resolve_data_arg(std::iter::empty::<&str>(), None).unwrap(),
            None
        );
        assert_eq!(
            resolve_data_arg(std::iter::empty::<&str>(), Some("")).unwrap(),
            None
        );
        assert_eq!(
            resolve_data_arg(std::iter::empty::<&str>(), Some("raiz"))
                .unwrap()
                .as_deref(),
            Some("raiz")
        );
    }

    #[test]
    fn un_data_sin_valor_falla() {
        assert!(resolve_data_arg(["--data"], None::<&str>).is_err());
        assert!(resolve_data_arg(["--data="], None::<&str>).is_err());
    }
}
