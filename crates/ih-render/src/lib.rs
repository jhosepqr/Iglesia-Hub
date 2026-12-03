//! Document rendering shared by the preview and projection surfaces.
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    sync::Arc,
};

use hayro::{
    PixmapSettings, RenderCache, RenderSettings, hayro_interpret::InterpreterSettings,
    hayro_syntax::Pdf, vello_cpu::color::palette::css::WHITE,
};

mod powerpoint;

const MAX_BYTES: u64 = 128 * 1024 * 1024;
const MAX_DIMENSION: f32 = 1920.0;

#[derive(Debug, thiserror::Error)]
pub enum DocumentError {
    #[error("No se pudo leer el documento: {0}")]
    Io(#[from] io::Error),
    #[error(
        "El PDF no se puede abrir. Comprueba que sea válido y que se pueda abrir sin contraseña."
    )]
    Pdf,
    #[error("El documento supera 128 MiB.")]
    TooLarge,
    #[error("El documento no contiene páginas.")]
    Empty,
    #[error("La página tiene un tamaño inválido.")]
    Page,
    #[error(
        "LibreOffice no está disponible. Instálalo o configura IH_SOFFICE para proyectar PowerPoint."
    )]
    ConverterMissing,
    #[error("LibreOffice superó el tiempo de espera al convertir PowerPoint.")]
    ConverterTimeout,
    #[error("LibreOffice no pudo convertir el archivo de PowerPoint.")]
    Conversion,
}

#[derive(Clone)]
pub struct DocumentPage {
    pdf: Arc<Pdf>,
    index: usize,
}

pub struct RasterPage {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl DocumentPage {
    pub fn open(path: &Path) -> Result<Self, DocumentError> {
        let source = dunce::canonicalize(path)?;
        if source.metadata()?.len() > MAX_BYTES {
            return Err(DocumentError::TooLarge);
        }
        let pdf = match source.extension().and_then(|ext| ext.to_str()) {
            Some(ext) if ext.eq_ignore_ascii_case("pptx") || ext.eq_ignore_ascii_case("ppt") => {
                powerpoint::convert(&source)?
            }
            _ => read_pdf(&source)?,
        };
        if pdf.pages().is_empty() {
            return Err(DocumentError::Empty);
        }
        Ok(Self {
            pdf: Arc::new(pdf),
            index: 0,
        })
    }

    pub fn count(&self) -> usize {
        self.pdf.pages().len()
    }

    pub fn step(&self, offset: isize) -> Option<Self> {
        let index = self.index.checked_add_signed(offset)?;
        (index < self.count()).then(|| Self {
            pdf: self.pdf.clone(),
            index,
        })
    }

    pub fn rasterize(&self) -> Result<RasterPage, DocumentError> {
        let page = &self.pdf.pages()[self.index];
        let (width, height) = page.render_dimensions();
        if !(width.is_finite() && height.is_finite() && width > 0. && height > 0.) {
            return Err(DocumentError::Page);
        }
        let scale = MAX_DIMENSION / width.max(height);
        if width * scale < 1. || height * scale < 1. {
            return Err(DocumentError::Page);
        }
        let pixmap = hayro::render(
            page,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            },
        );
        let width = u32::from(pixmap.width());
        let height = u32::from(pixmap.height());
        let bgra = pixmap
            .data()
            .iter()
            .flat_map(|pixel| [pixel.b, pixel.g, pixel.r, pixel.a])
            .collect();
        Ok(RasterPage {
            width,
            height,
            bgra,
        })
    }
}

fn read_pdf(path: &Path) -> Result<Pdf, DocumentError> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(DocumentError::TooLarge);
    }
    Pdf::new(bytes).map_err(|_| DocumentError::Pdf)
}
