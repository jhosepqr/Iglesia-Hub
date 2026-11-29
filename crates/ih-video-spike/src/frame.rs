//! Un frame ya decodificado, listo para pintar.
//!
//! El buzón guarda uno solo. El que llega pisa al anterior.

use std::sync::Arc;

/// Frame BGRA. `generation` lo pone el productor y no se recicla.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoFrame {
    pub generation: u64,
    /// Tiempo de presentación, en microsegundos desde el inicio del clip.
    pub pts_us: u64,
    pub width: u32,
    pub height: u32,
    /// Bytes B, G, R, A. Vacío solo en los tests del buzón.
    pub bgra: Arc<[u8]>,
}

impl VideoFrame {
    pub fn bytes_match(&self) -> bool {
        let expected = self.width as usize * self.height as usize * 4;
        self.bgra.is_empty() || self.bgra.len() == expected
    }
}
