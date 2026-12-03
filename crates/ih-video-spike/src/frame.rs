//! Un frame ya decodificado, listo para pintar.
//!
//! El buzón guarda uno solo. El que llega pisa al anterior.
//! Los bytes viven en un `Vec` compartido para que la ventana se los lleve
//! al `ImageBuffer` sin copiar los 8 MiB del 1080p.

use std::sync::{Arc, Mutex};

/// Frame BGRA. `generation` lo pone el productor y no se recicla.
///
/// No implementa `Clone`. El buffer es uno solo: el buzón lo comparte
/// como `Arc<VideoFrame>`, y [`Self::take_bytes`] lo vacía para todos
/// los que tengan ese `Arc`.
#[derive(Debug)]
pub struct VideoFrame {
    pub generation: u64,
    /// Tiempo de presentación, en microsegundos desde el inicio del clip.
    pub pts_us: u64,
    pub width: u32,
    pub height: u32,
    /// Bytes B, G, R, A. Vacío solo en los tests del buzón, o después de [`Self::take_bytes`].
    pixels: Arc<Mutex<Vec<u8>>>,
}

impl VideoFrame {
    pub fn new(generation: u64, pts_us: u64, width: u32, height: u32, bgra: Vec<u8>) -> Self {
        Self {
            generation,
            pts_us,
            width,
            height,
            pixels: Arc::new(Mutex::new(bgra)),
        }
    }

    pub fn bytes_match(&self) -> bool {
        let expected = self.width as usize * self.height as usize * 4;
        self.with_bytes(|bgra| bgra.is_empty() || bgra.len() == expected)
    }

    pub fn with_bytes<R>(&self, read: impl FnOnce(&[u8]) -> R) -> R {
        let guard = self
            .pixels
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        read(&guard)
    }

    /// Se lleva el buffer. El `ImageBuffer` lo recibe por move.
    /// Si ya se lo llevaron, vuelve vacío.
    pub fn take_bytes(&self) -> Vec<u8> {
        let mut guard = self
            .pixels
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        std::mem::take(&mut *guard)
    }
}
