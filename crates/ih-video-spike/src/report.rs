//! El JSON que se sube como artifact y el renglón que va al log.

use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::metrics::percentile;

pub const GPUI_REV: &str = "69e2130295c2649963eb639fc70b4f2ee8ea1624";

/// Dónde está el hueco del pin, para que el JSON no dependa de la memoria.
pub const DRAW_SURFACES_NOTE: &str = "En Windows, DirectXRenderer::draw_surfaces (crates/gpui/src/platform/windows/directx_renderer.rs:572-577 del pin 69e2130) vuelve Ok(()) sin dibujar, haya o no superficies. paint_surface está detrás de cfg(target_os = \"macos\") en crates/gpui/src/window.rs. El camino que sí sube bytes es Window::paint_image, que copia el BGRA al atlas D3D11.";

#[derive(Debug, Serialize)]
pub struct SpikeReport {
    pub modo: String,
    pub pin_gpui: String,
    pub decoder: String,
    pub licencia_decoder: String,
    pub ancho: u32,
    pub alto: u32,
    pub subida_ancho: u32,
    pub subida_alto: u32,
    pub fps_pedido: u32,
    pub segundos_pedidos: u64,
    pub segundos: f64,
    pub factor_de_subida: u32,
    pub errores_de_decode: u64,
    pub decodificados: u64,
    pub publicados: u64,
    pub descartados: u64,
    pub tomados: u64,
    pub presentados: u64,
    pub fps: Option<f64>,
    pub upload_p50_us: Option<u64>,
    pub upload_p95_us: Option<u64>,
    pub prepare_p50_us: Option<u64>,
    pub prepare_p95_us: Option<u64>,
    pub muestras_upload: u64,
    pub errores_de_subida: u64,
    pub primer_error_de_subida: Option<String>,
    pub imagenes_liberadas: u64,
    pub errores_de_drop: u64,
    /// RSS del proceso justo antes y justo después del primer `drop_image`.
    pub primer_drop: Option<DropRam>,
    /// Lo mismo, del último `drop_image` antes de cerrar el JSON.
    pub ultimo_drop: Option<DropRam>,
    pub ram_inicio_bytes: Option<u64>,
    pub ram_primer_frame_bytes: Option<u64>,
    pub ram_fin_bytes: Option<u64>,
    pub encode_ms: u64,
    pub clip_bytes: u64,
    pub clip_frames: u32,
    pub con_pace: bool,
    pub ruta: String,
    pub error_decoder: Option<String>,
    pub notas: Vec<String>,
    /// RSS desde el primer frame presentado, una muestra por segundo, más el cierre.
    pub ram_por_segundo: Vec<RamSample>,
    pub resumen: String,
}

/// Un punto de la curva de RSS. `t_s` es segundos desde el primer frame presentado.
#[derive(Debug, Clone, Serialize)]
pub struct RamSample {
    pub t_s: f64,
    pub bytes: u64,
}

/// RSS alrededor de una llamada a `drop_image`.
#[derive(Debug, Clone, Serialize)]
pub struct DropRam {
    pub antes: u64,
    pub despues: u64,
}

impl SpikeReport {
    pub fn fill_percentiles(&mut self, upload_us: &mut [u64], prepare_us: &mut [u64]) {
        self.muestras_upload = u64::try_from(upload_us.len()).unwrap_or(u64::MAX);
        self.upload_p50_us = percentile(upload_us, 0.50);
        self.upload_p95_us = percentile(upload_us, 0.95);
        self.prepare_p50_us = percentile(prepare_us, 0.50);
        self.prepare_p95_us = percentile(prepare_us, 0.95);
    }

    pub fn write_resumen(&mut self) {
        let fps = self
            .fps
            .map(|value| format!("{value:.2}"))
            .unwrap_or_else(|| "s/d".to_string());
        let p50 = self
            .upload_p50_us
            .map(|value| value.to_string())
            .unwrap_or_else(|| "s/d".to_string());
        let p95 = self
            .upload_p95_us
            .map(|value| value.to_string())
            .unwrap_or_else(|| "s/d".to_string());
        let ram_ini = fmt_bytes(self.ram_inicio_bytes);
        let ram_fin = fmt_bytes(self.ram_fin_bytes);
        self.resumen = format!(
            "decodificados {} · presentados {} · descartados {} · fps {fps} · upload p50 {p50} µs · p95 {p95} µs · RAM {ram_ini} → {ram_fin} · subida {}x{}",
            self.decodificados,
            self.presentados,
            self.descartados,
            self.subida_ancho,
            self.subida_alto,
        );
    }
}

fn fmt_bytes(bytes: Option<u64>) -> String {
    match bytes {
        Some(bytes) => format!("{} MiB", bytes / (1024 * 1024)),
        None => "s/d".to_string(),
    }
}

pub fn write_json(path: &Path, report: &SpikeReport) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|error| format!("no pude crear {}: {error}", parent.display()))?;
    }
    let body = serde_json::to_string_pretty(report)
        .map_err(|error| format!("no pude armar el JSON: {error}"))?;
    fs::write(path, body + "\n")
        .map_err(|error| format!("no pude escribir {}: {error}", path.display()))?;
    Ok(())
}
