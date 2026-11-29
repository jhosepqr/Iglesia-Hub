//! Buzón de un solo lugar. Gana el frame más nuevo.
//!
//! El productor publica y sigue. El consumidor llama [`FrameMailbox::latest`]
//! y vuelve enseguida: no hay canal, ni lock que se espere, ni `.await`.
//! Cuando Backend publique el slot de `EngineHandle`, se reemplaza este
//! módulo. La forma que hay que conservar es la del trait.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

use arc_swap::ArcSwapOption;

use crate::frame::VideoFrame;

const FRESH: u8 = 0;
const TAKEN: u8 = 1;
const DROPPED: u8 = 2;

/// Lo que la ventana necesita del buzón, y nada más.
pub trait FrameMailbox: Send + Sync {
    /// Pisa el frame anterior. Si nadie lo había tomado, suma un descarte.
    fn publish(&self, frame: VideoFrame);

    /// El frame más nuevo, o `None` si todavía no llegó ninguno.
    /// No bloquea.
    fn latest(&self) -> Option<Arc<VideoFrame>>;

    fn dropped(&self) -> u64;
    fn published(&self) -> u64;
}

/// Cuánto publicó, cuánto se pisó, cuánto tomó el consumidor y cuánto sigue sin ver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MailboxAccounting {
    pub published: u64,
    pub dropped: u64,
    pub claimed: u64,
    pub fresh: u64,
}

struct Stored {
    frame: Arc<VideoFrame>,
    /// `FRESH`, `TAKEN` o `DROPPED`. Lo gana uno solo, con compare-exchange.
    claim: AtomicU8,
}

/// Un lugar, implementado con [`ArcSwapOption`].
pub struct ArcSwapMailbox {
    slot: ArcSwapOption<Stored>,
    published: AtomicU64,
    dropped: AtomicU64,
    claimed: AtomicU64,
}

impl ArcSwapMailbox {
    pub fn new() -> Self {
        Self {
            slot: ArcSwapOption::empty(),
            published: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
            claimed: AtomicU64::new(0),
        }
    }

    pub fn accounting(&self) -> MailboxAccounting {
        MailboxAccounting {
            published: self.published(),
            dropped: self.dropped(),
            claimed: self.claimed.load(Ordering::Acquire),
            fresh: self.fresh(),
        }
    }

    fn fresh(&self) -> u64 {
        let Some(stored) = self.slot.load_full() else {
            return 0;
        };
        u64::from(stored.claim.load(Ordering::Acquire) == FRESH)
    }

    fn claim_latest(&self) -> Option<Arc<VideoFrame>> {
        // Dos intentos, sin espera. Si el productor nos ganó el frame que
        // acabamos de leer, el segundo intento ve el que quedó en el lugar.
        for _ in 0..2 {
            let stored = self.slot.load_full()?;
            match stored
                .claim
                .compare_exchange(FRESH, TAKEN, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => {
                    self.claimed.fetch_add(1, Ordering::Relaxed);
                    return Some(Arc::clone(&stored.frame));
                }
                Err(TAKEN) => return Some(Arc::clone(&stored.frame)),
                Err(DROPPED) => continue,
                Err(_) => return Some(Arc::clone(&stored.frame)),
            }
        }
        self.slot
            .load_full()
            .map(|stored| Arc::clone(&stored.frame))
    }
}

impl Default for ArcSwapMailbox {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameMailbox for ArcSwapMailbox {
    fn publish(&self, frame: VideoFrame) {
        let stored = Arc::new(Stored {
            frame: Arc::new(frame),
            claim: AtomicU8::new(FRESH),
        });
        let previous = self.slot.swap(Some(stored));
        self.published.fetch_add(1, Ordering::Release);
        if let Some(previous) = previous
            && previous
                .claim
                .compare_exchange(FRESH, DROPPED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn latest(&self) -> Option<Arc<VideoFrame>> {
        self.claim_latest()
    }

    fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Acquire)
    }

    fn published(&self) -> u64 {
        self.published.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use super::{ArcSwapMailbox, FrameMailbox};
    use crate::frame::VideoFrame;

    fn frame(generation: u64) -> VideoFrame {
        VideoFrame {
            generation,
            pts_us: generation * 33_333,
            width: 2,
            height: 2,
            bgra: Arc::from([]),
        }
    }

    #[test]
    fn gana_el_ultimo_y_cuenta_los_pisados() {
        let mailbox = ArcSwapMailbox::new();
        for generation in 1..=3 {
            mailbox.publish(frame(generation));
        }
        let account = mailbox.accounting();
        assert_eq!(account.published, 3);
        assert_eq!(account.dropped, 2);
        assert_eq!(account.fresh, 1);
        assert_eq!(account.claimed, 0);

        let latest = mailbox.latest().expect("hay un frame");
        assert_eq!(latest.generation, 3);
        let account = mailbox.accounting();
        assert_eq!(account.dropped, 2);
        assert_eq!(account.claimed, 1);
        assert_eq!(account.fresh, 0);
        assert_eq!(
            account.dropped + account.claimed + account.fresh,
            account.published
        );
    }

    #[test]
    fn tomar_el_frame_no_lo_cuenta_como_descarte() {
        let mailbox = ArcSwapMailbox::new();
        mailbox.publish(frame(1));
        assert_eq!(mailbox.latest().expect("frame 1").generation, 1);
        mailbox.publish(frame(2));
        assert_eq!(mailbox.dropped(), 0, "el 1 ya se tomó");
        assert_eq!(mailbox.latest().expect("frame 2").generation, 2);
        mailbox.publish(frame(3));
        assert_eq!(mailbox.dropped(), 0);
        assert_eq!(mailbox.latest().expect("frame 3").generation, 3);
    }

    #[test]
    fn pisar_sin_tomar_descarta_solo_ese() {
        let mailbox = ArcSwapMailbox::new();
        mailbox.publish(frame(1));
        let _ = mailbox.latest();
        mailbox.publish(frame(2));
        mailbox.publish(frame(3));
        assert_eq!(mailbox.dropped(), 1);
        assert_eq!(mailbox.latest().expect("frame 3").generation, 3);
    }

    #[test]
    fn leer_dos_veces_no_suma_otro_tomado() {
        let mailbox = ArcSwapMailbox::new();
        mailbox.publish(frame(1));
        assert!(mailbox.latest().is_some());
        assert!(mailbox.latest().is_some());
        assert_eq!(mailbox.accounting().claimed, 1);
    }

    #[test]
    fn latest_vacio_no_bloquea() {
        let mailbox = ArcSwapMailbox::new();
        let started = Instant::now();
        for _ in 0..20_000 {
            assert!(mailbox.latest().is_none());
        }
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_millis(500),
            "20 mil lecturas tardaron {elapsed:?}"
        );
    }

    #[test]
    fn latest_no_espera_al_productor() {
        let mailbox = Arc::new(ArcSwapMailbox::new());
        let stop = Arc::new(AtomicBool::new(false));
        let producer = {
            let mailbox = Arc::clone(&mailbox);
            let stop = Arc::clone(&stop);
            thread::spawn(move || {
                let mut generation = 1u64;
                while !stop.load(Ordering::Acquire) {
                    mailbox.publish(frame(generation));
                    generation = generation.wrapping_add(1);
                }
            })
        };

        let started = Instant::now();
        for _ in 0..1_000 {
            let _ = mailbox.latest();
        }
        let elapsed = started.elapsed();
        stop.store(true, Ordering::Release);
        producer.join().expect("el productor termina");
        assert!(
            elapsed < Duration::from_millis(500),
            "mil lecturas con un productor en carrera tardaron {elapsed:?}"
        );
    }

    #[test]
    fn bajo_concurrencia_el_conteo_cierra() {
        let mailbox = Arc::new(ArcSwapMailbox::new());
        let stop = Arc::new(AtomicBool::new(false));
        let consumer = {
            let mailbox = Arc::clone(&mailbox);
            let stop = Arc::clone(&stop);
            thread::spawn(move || {
                let mut reads = 0u64;
                while !stop.load(Ordering::Acquire) {
                    let _ = mailbox.latest();
                    reads += 1;
                }
                let _ = mailbox.latest();
                reads
            })
        };

        let producers: Vec<_> = (0..2)
            .map(|worker| {
                let mailbox = Arc::clone(&mailbox);
                thread::spawn(move || {
                    for step in 0..5_000u64 {
                        mailbox.publish(frame(worker * 5_000 + step + 1));
                    }
                })
            })
            .collect();
        for producer in producers {
            producer.join().expect("el productor termina");
        }
        stop.store(true, Ordering::Release);
        let reads = consumer.join().expect("el consumidor termina");
        assert!(reads > 0, "el consumidor no llegó a leer");

        let _ = mailbox.latest();
        let account = mailbox.accounting();
        assert_eq!(account.published, 10_000);
        assert_eq!(
            account.dropped + account.claimed + account.fresh,
            account.published,
            "publicado = descartado + tomado + fresco, quedó {account:?}"
        );
        assert!(mailbox.latest().is_some());
    }
}
