use ih_net::{Action, Osc};
use std::{
    net::UdpSocket,
    time::{Duration, Instant},
};

#[test]
fn recibe_comandos_osc_locales_y_descarta_paquetes_invalidos() {
    let (osc, mut actions) = Osc::start(0).unwrap();
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket.connect(("127.0.0.1", osc.port())).unwrap();
    socket.send(b"/iglesia-hub/preview/next").unwrap();
    let mut message = b"/iglesia-hub/program/take".to_vec();
    message.resize((message.len() + 4) & !3, 0);
    message.extend_from_slice(b",\0\0\0");
    socket.send(&message).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Ok(action) = actions.try_recv() {
            assert_eq!(action, Action::Take);
            break;
        }
        assert!(Instant::now() < deadline, "no llegó el comando OSC");
        std::thread::sleep(Duration::from_millis(5));
    }
}
