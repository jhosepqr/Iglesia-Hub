//! Spike de video en GPUI.
//!
//! Iglesia Hub es una copia de FreeShow (ChurchApps), GPL-3.0-only.
//! GPUI es Apache-2.0, Zed Industries, pin `69e2130295c2649963eb639fc70b4f2ee8ea1624`.
//! OpenH264 es BSD-2-Clause, Cisco. El wrapper `openh264` es BSD-2-Clause, Ralf Biedert.
//!
//! El buzón vive en [`mailbox`] para poder cambiarlo por el slot de Backend
//! (`EngineHandle` / `Command` / `Event`) cuando exista.

#![forbid(unsafe_code)]

// El `=` del workspace no fija la versión si ningún crate nombra la caja.
// GPUI arrastra estas dos; acá se nombran para que el lock no se mueva.
#[allow(unused_imports)]
use libc as _;
#[allow(unused_imports)]
use mio as _;

mod clip;
mod frame;
mod mailbox;
mod metrics;
mod options;
mod ram;
mod report;

#[cfg(feature = "window")]
mod view;

use std::time::Instant;

use clip::{ClipSpec, OPENH264_VERSION, decode_clip, encode_clip, more_than_one_color};
use options::Options;
use ram::rss_bytes;
use report::{GPUI_REV, SpikeReport, write_json};

/// Entra por el binario. `--self-test` no abre ventana.
pub fn run() -> Result<(), String> {
    let options = Options::from_env()?;
    if options.self_test {
        return self_test(&options);
    }
    #[cfg(feature = "window")]
    {
        view::run(options)
    }
    #[cfg(not(feature = "window"))]
    {
        let _ = options;
        Err("esta build no incluye la ventana GPUI (feature `window`)".to_string())
    }
}

fn self_test(options: &Options) -> Result<(), String> {
    let ram_start = rss_bytes();
    let clip = encode_clip(&ClipSpec {
        width: options.width,
        height: options.height,
        frames: options.clip_frames,
        fps: options.fps,
    })?;
    let started = Instant::now();
    let frames = decode_clip(&clip)?;
    let decode_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let distinct = frames
        .first()
        .is_some_and(|frame| frame.bytes_match() && frame.with_bytes(more_than_one_color));
    let mut notas = vec![
        "self-test: no abre ventana y no mide la subida al atlas.".to_string(),
        format!("decode de {} frames en {decode_ms} ms.", frames.len()),
    ];
    if frames.len() != clip.frames as usize {
        notas.push(format!(
            "se esperaban {} frames y llegaron {}.",
            clip.frames,
            frames.len()
        ));
    }
    let mut report = SpikeReport {
        modo: "self-test".to_string(),
        pin_gpui: GPUI_REV.to_string(),
        decoder: format!("openh264 {OPENH264_VERSION}, feature source"),
        licencia_decoder: "BSD-2-Clause (Cisco el núcleo, Ralf Biedert el wrapper)".to_string(),
        ancho: clip.width,
        alto: clip.height,
        subida_ancho: 0,
        subida_alto: 0,
        fps_pedido: clip.fps,
        segundos_pedidos: options.seconds,
        segundos: 0.0,
        factor_de_subida: 1,
        errores_de_decode: 0,
        decodificados: u64::try_from(frames.len()).unwrap_or(u64::MAX),
        publicados: 0,
        descartados: 0,
        tomados: 0,
        presentados: 0,
        fps: None,
        upload_p50_us: None,
        upload_p95_us: None,
        prepare_p50_us: None,
        prepare_p95_us: None,
        muestras_upload: 0,
        errores_de_subida: 0,
        primer_error_de_subida: None,
        imagenes_liberadas: 0,
        errores_de_drop: 0,
        primer_drop: None,
        ultimo_drop: None,
        ram_inicio_bytes: ram_start,
        ram_primer_frame_bytes: None,
        ram_fin_bytes: rss_bytes(),
        encode_ms: clip.encode_ms,
        clip_bytes: u64::try_from(clip.annex_b.len()).unwrap_or(u64::MAX),
        clip_frames: clip.frames,
        con_pace: options.pace,
        ruta: "sin ventana".to_string(),
        error_decoder: None,
        notas,
        ram_por_segundo: Vec::new(),
        resumen: String::new(),
    };
    report.write_resumen();
    println!("{}", report.resumen);
    write_json(&options.report, &report)?;
    if frames.len() != clip.frames as usize || !distinct {
        return Err(report.resumen);
    }
    Ok(())
}
