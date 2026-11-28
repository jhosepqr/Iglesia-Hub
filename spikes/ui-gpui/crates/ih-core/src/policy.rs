//! Qué hace la UI cuando `try_send` no puede encolar.
#![forbid(unsafe_code)]

use crate::SendFail;

/// Cómo se comporta el comando si la cola está llena.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandClass {
    /// Corte, fundido, slide, tarjeta. No se finge que se aplicó.
    Discrete,
    /// Fader o mute. Queda el último valor y se reintenta en el próximo cuadro.
    Coalesced,
    /// Pedido de snapshot. El puente reintenta; la consola muestra que reconecta.
    Resync,
}

/// Aviso para el operador. `Queued` no significa que el motor ya terminó.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueNotice {
    /// El comando quedó en la cola. La UI sigue el evento o el `oneshot`.
    Queued,
    /// Cola llena. El texto es lo que hay que mostrar.
    Busy(&'static str),
    /// El actor ya no escucha. Hay que deshabilitar las acciones.
    Closed(&'static str),
}

pub fn queue_notice(result: &Result<(), SendFail>, class: CommandClass) -> QueueNotice {
    match (result, class) {
        (Ok(()), _) => QueueNotice::Queued,
        (Err(SendFail::Closed), _) => QueueNotice::Closed("El motor no responde"),
        (Err(SendFail::Busy), CommandClass::Discrete) => {
            QueueNotice::Busy("Motor ocupado. No se aplicó. Tocá de nuevo.")
        }
        (Err(SendFail::Busy), CommandClass::Coalesced) => QueueNotice::Busy("sincronizando"),
        (Err(SendFail::Busy), CommandClass::Resync) => QueueNotice::Busy("Reconectando…"),
    }
}

#[cfg(test)]
mod tests {
    use super::{queue_notice, CommandClass, QueueNotice};
    use crate::SendFail;

    #[test]
    fn a_full_queue_does_not_pretend_a_take_landed() {
        let notice = queue_notice(&Err(SendFail::Busy), CommandClass::Discrete);
        assert_eq!(
            notice,
            QueueNotice::Busy("Motor ocupado. No se aplicó. Tocá de nuevo.")
        );
    }

    #[test]
    fn a_fader_keeps_retrying_without_blocking() {
        let notice = queue_notice(&Err(SendFail::Busy), CommandClass::Coalesced);
        assert_eq!(notice, QueueNotice::Busy("sincronizando"));
    }

    #[test]
    fn a_closed_engine_is_the_same_for_every_class() {
        for class in [
            CommandClass::Discrete,
            CommandClass::Coalesced,
            CommandClass::Resync,
        ] {
            assert_eq!(
                queue_notice(&Err(SendFail::Closed), class),
                QueueNotice::Closed("El motor no responde")
            );
        }
    }
}
