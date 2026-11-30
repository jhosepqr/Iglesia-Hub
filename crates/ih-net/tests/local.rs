use ih_net::{Action, Remote, Stage};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

fn request(port: u16, request: &str) -> String {
    let mut connection = TcpStream::connect(("127.0.0.1", port)).unwrap();
    connection
        .set_read_timeout(Some(Duration::from_secs(4)))
        .unwrap();
    connection.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    connection.read_to_string(&mut response).unwrap();
    response
}

#[test]
fn presenta_el_estado_y_envia_comandos_al_operador_local() {
    let (remote, mut actions) = Remote::start(0).unwrap();
    let port = remote.port();
    remote.update(Stage {
        preview: "Primera diapositiva".to_owned(),
        program: "Negro".to_owned(),
    });
    let get = format!("GET /stage HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    assert!(request(port, &get).contains("Primera diapositiva"));

    let post = format!(
        "POST /action HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: 6\r\nConnection: close\r\n\r\n\"take\""
    );
    let foreign = post.replace(
        "Connection:",
        "Origin: https://externo.example\r\nConnection:",
    );
    assert!(request(port, &foreign).starts_with("HTTP/1.1 403"));
    assert!(actions.try_recv().is_err());
    assert!(request(port, &post).starts_with("HTTP/1.1 202"));
    assert_eq!(actions.try_recv().unwrap(), Action::Take);
}
