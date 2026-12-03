//! Argumentos y variables. El argumento pisa a la variable.

use std::env;
use std::path::PathBuf;

pub const DEFAULT_SECONDS: u64 = 10;
pub const DEFAULT_HOLD: u64 = 2;
pub const DEFAULT_WINDOW_WIDTH: u32 = 960;
pub const DEFAULT_WINDOW_HEIGHT: u32 = 540;
pub const DEFAULT_VIDEO_WIDTH: u32 = 1920;
pub const DEFAULT_VIDEO_HEIGHT: u32 = 1080;
pub const DEFAULT_FPS: u32 = 30;
pub const DEFAULT_CLIP_FRAMES: u32 = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub seconds: u64,
    pub hold_secs: u64,
    pub window_width: u32,
    pub window_height: u32,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub clip_frames: u32,
    pub pace: bool,
    pub report: PathBuf,
    pub self_test: bool,
}

impl Options {
    pub fn from_env() -> Result<Self, String> {
        let env: Vec<(String, String)> = env::vars().collect();
        Self::parse(env::args().skip(1), &env)
    }

    pub fn parse<I, S>(args: I, env: &[(String, String)]) -> Result<Self, String>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut options = Self {
            seconds: env_u64(env, "IH_VIDEO_SECONDS", DEFAULT_SECONDS, 1, 120)?,
            hold_secs: env_u64(env, "IH_VIDEO_HOLD", DEFAULT_HOLD, 0, 120)?,
            window_width: DEFAULT_WINDOW_WIDTH,
            window_height: DEFAULT_WINDOW_HEIGHT,
            width: env_u32(env, "IH_VIDEO_WIDTH", DEFAULT_VIDEO_WIDTH, 16, 3840)?,
            height: env_u32(env, "IH_VIDEO_HEIGHT", DEFAULT_VIDEO_HEIGHT, 16, 2160)?,
            fps: env_u32(env, "IH_VIDEO_FPS", DEFAULT_FPS, 1, 60)?,
            clip_frames: env_u32(env, "IH_VIDEO_CLIP_FRAMES", DEFAULT_CLIP_FRAMES, 1, 300)?,
            pace: env_pace(env),
            report: env
                .iter()
                .find(|(key, _)| key == "IH_VIDEO_REPORT")
                .map(|(_, value)| PathBuf::from(value))
                .filter(|path| !path.as_os_str().is_empty())
                .unwrap_or_else(|| PathBuf::from("target/ih-video-spike.json")),
            self_test: false,
        };
        if let Some(spec) = env_value(env, "IH_VIDEO_SIZE") {
            let (width, height) = parse_size(spec)?;
            options.window_width = width;
            options.window_height = height;
        }

        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let arg = arg.as_ref();
            match arg {
                "--self-test" => options.self_test = true,
                "--no-pace" => options.pace = false,
                "--pace" => options.pace = true,
                "--seconds" | "--duration" => {
                    let flag = if arg == "--duration" {
                        "--duration"
                    } else {
                        "--seconds"
                    };
                    options.seconds = parse_u64(&required(&mut args, flag)?, 1, 120)?;
                }
                "--hold" => {
                    options.hold_secs = parse_u64(&required(&mut args, "--hold")?, 0, 120)?;
                }
                "--width" => {
                    options.width = parse_u32(&required(&mut args, "--width")?, 16, 3840)?;
                }
                "--height" => {
                    options.height = parse_u32(&required(&mut args, "--height")?, 16, 2160)?;
                }
                "--fps" => options.fps = parse_u32(&required(&mut args, "--fps")?, 1, 60)?,
                "--clip-frames" => {
                    options.clip_frames =
                        parse_u32(&required(&mut args, "--clip-frames")?, 1, 300)?;
                }
                "--report" => options.report = PathBuf::from(required(&mut args, "--report")?),
                "--size" => {
                    let (width, height) = parse_size(&required(&mut args, "--size")?)?;
                    options.window_width = width;
                    options.window_height = height;
                }
                other if other.starts_with("--size=") => {
                    let (width, height) = parse_size(other.trim_start_matches("--size="))?;
                    options.window_width = width;
                    options.window_height = height;
                }
                other => return Err(format!("argumento desconocido: {other}")),
            }
        }
        Ok(options)
    }
}

fn env_value<'a>(env: &'a [(String, String)], key: &str) -> Option<&'a str> {
    env.iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
        .filter(|value| !value.is_empty())
}

fn env_u64(
    env: &[(String, String)],
    key: &str,
    default: u64,
    min: u64,
    max: u64,
) -> Result<u64, String> {
    match env_value(env, key) {
        Some(value) => parse_u64(value, min, max).map_err(|error| format!("{key}: {error}")),
        None => Ok(default),
    }
}

fn env_u32(
    env: &[(String, String)],
    key: &str,
    default: u32,
    min: u32,
    max: u32,
) -> Result<u32, String> {
    match env_value(env, key) {
        Some(value) => parse_u32(value, min, max).map_err(|error| format!("{key}: {error}")),
        None => Ok(default),
    }
}

fn env_pace(env: &[(String, String)]) -> bool {
    !matches!(env_value(env, "IH_VIDEO_PACE"), Some("0" | "false" | "no"))
}

fn required<I, S>(args: &mut I, flag: &str) -> Result<String, String>
where
    I: Iterator<Item = S>,
    S: AsRef<str>,
{
    args.next()
        .map(|value| value.as_ref().to_string())
        .ok_or_else(|| format!("falta el valor de {flag}"))
}

fn parse_u64(value: &str, min: u64, max: u64) -> Result<u64, String> {
    let parsed: u64 = value
        .trim()
        .parse()
        .map_err(|_| format!("número inválido: {value}"))?;
    if !(min..=max).contains(&parsed) {
        return Err(format!("{parsed} fuera de rango ({min}–{max})"));
    }
    Ok(parsed)
}

fn parse_u32(value: &str, min: u32, max: u32) -> Result<u32, String> {
    let parsed = u32::try_from(parse_u64(value, u64::from(min), u64::from(max))?)
        .map_err(|_| format!("número inválido: {value}"))?;
    Ok(parsed)
}

fn parse_size(spec: &str) -> Result<(u32, u32), String> {
    let Some((width, height)) = spec.split_once(['x', 'X']) else {
        return Err(format!(
            "tamaño '{spec}': usá anchoxalto, por ejemplo 960x540"
        ));
    };
    let width = parse_u32(width, 320, 3840)?;
    let height = parse_u32(height, 240, 2160)?;
    Ok((width, height))
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_SECONDS, DEFAULT_VIDEO_HEIGHT, DEFAULT_VIDEO_WIDTH, Options};

    #[test]
    fn el_argumento_pisa_la_variable() {
        let env = [("IH_VIDEO_SECONDS".to_string(), "4".to_string())];
        let options = Options::parse(["--seconds", "10"], &env).unwrap();
        assert_eq!(options.seconds, DEFAULT_SECONDS);
        let options = Options::parse(std::iter::empty::<&str>(), &env).unwrap();
        assert_eq!(options.seconds, 4);
    }

    #[test]
    fn el_default_es_1080p30_diez_segundos() {
        let options = Options::parse(std::iter::empty::<&str>(), &[]).unwrap();
        assert_eq!(options.width, DEFAULT_VIDEO_WIDTH);
        assert_eq!(options.height, DEFAULT_VIDEO_HEIGHT);
        assert_eq!(options.fps, 30);
        assert_eq!(options.seconds, 10);
        assert!(options.pace);
        assert!(!options.self_test);
    }

    #[test]
    fn duration_es_la_ventana_de_medicion() {
        let options = Options::parse(["--duration", "60"], &[]).unwrap();
        assert_eq!(options.seconds, 60);
    }

    #[test]
    fn size_y_no_pace() {
        let options = Options::parse(["--size=800x600", "--no-pace", "--self-test"], &[]).unwrap();
        assert_eq!((options.window_width, options.window_height), (800, 600));
        assert!(!options.pace);
        assert!(options.self_test);
    }
}
