use crate::Action;
use std::{
    io,
    net::{Ipv4Addr, UdpSocket},
};
use tokio::{
    runtime::{Builder, Runtime},
    sync::mpsc,
};

/// Receives single OSC messages from automation running on the same computer.
pub struct Osc {
    _runtime: Runtime,
    port: u16,
}

impl Osc {
    pub fn start(port: u16) -> io::Result<(Self, mpsc::Receiver<Action>)> {
        let listener = UdpSocket::bind((Ipv4Addr::LOCALHOST, port))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let runtime = Builder::new_multi_thread()
            .worker_threads(1)
            .enable_io()
            .build()?;
        let socket = {
            let _guard = runtime.enter();
            tokio::net::UdpSocket::from_std(listener)?
        };
        let (actions, commands) = mpsc::channel(32);
        runtime.spawn(async move {
            let mut buffer = vec![0u8; 65536];
            while let Ok(size) = socket.recv(&mut buffer).await {
                if let Some(action) = decode(&buffer[..size])
                    && actions.try_send(action).is_err()
                    && actions.is_closed()
                {
                    break;
                }
            }
        });
        Ok((
            Self {
                _runtime: runtime,
                port,
            },
            commands,
        ))
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

fn decode(packet: &[u8]) -> Option<Action> {
    let end = packet.iter().position(|&byte| byte == 0)?;
    let padded = (end + 4) & !3;
    if packet.get(end..padded)?.iter().any(|&byte| byte != 0) || packet.get(padded..)? != b",\0\0\0"
    {
        return None;
    }
    match &packet[..end] {
        b"/iglesia-hub/preview/previous" => Some(Action::Previous),
        b"/iglesia-hub/preview/next" => Some(Action::Next),
        b"/iglesia-hub/program/take" => Some(Action::Take),
        b"/iglesia-hub/program/black" => Some(Action::Black),
        _ => None,
    }
}
