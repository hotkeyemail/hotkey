use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn connect(address: &str) -> TcpStream {
    let stream = TcpStream::connect(address).expect("connect to the local relay");
    stream
        .set_read_timeout(Some(Duration::from_secs(8)))
        .expect("set socket read timeout");
    stream
}

fn read_headers(socket: &mut BufReader<TcpStream>, status: &str) {
    let mut line = String::new();
    socket
        .read_line(&mut line)
        .expect("read HTTP response line");
    assert!(line.starts_with(status), "{line}");
    while line != "\r\n" {
        line.clear();
        assert_ne!(
            socket
                .read_line(&mut line)
                .expect("read HTTP response line"),
            0
        );
    }
}

fn frame(socket: &mut BufReader<TcpStream>, opcode: u8, payload: &[u8]) {
    let mut header = [0; 2];
    socket
        .read_exact(&mut header)
        .expect("read WebSocket frame header");
    assert_eq!(
        header,
        [
            0x80 | opcode,
            u8::try_from(payload.len()).expect("fixture frame fits in one byte")
        ]
    );
    let mut actual = vec![0; payload.len()];
    socket
        .read_exact(&mut actual)
        .expect("read WebSocket frame payload");
    assert_eq!(actual, payload);
}

fn upgrade(address: &str, path: &str, headers: &str, status: &str) -> BufReader<TcpStream> {
    let mut socket = BufReader::new(connect(address));
    write!(
        socket.get_mut(),
        "GET {path} HTTP/1.1\r\nHost: {address}\r\n\
         Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n{headers}\r\n"
    )
    .expect("send HTTP request");
    read_headers(&mut socket, status);
    socket
}

fn subscribe(address: &str, fixture: &str) -> BufReader<TcpStream> {
    let mut socket = upgrade(
        address,
        &format!("/sessions/{fixture}"),
        "",
        "HTTP/1.1 101 ",
    );
    frame(&mut socket, 1, b"ready");
    socket
}

fn publish(address: &str, fixture: &str) {
    let mut socket = BufReader::new(connect(address));
    write!(
        socket.get_mut(),
        "POST /hints/{fixture} HTTP/1.1\r\nHost: {address}\r\nContent-Length: 0\r\n\r\n"
    )
    .expect("send HTTP request");
    read_headers(&mut socket, "HTTP/1.1 204 ");
}

fn start(client_id: Option<&str>) -> (Server, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_hotkey-relay"));
    command
        .arg("0")
        .env_remove("HOTKEY_RELAY_PUBSUB_SUBSCRIPTION")
        .env_remove("HOTKEY_RELAY_PUBSUB_TOKEN_FILE")
        .stdout(Stdio::piped());
    match client_id {
        Some(id) => command.env("HOTKEY_RELAY_GOOGLE_CLIENT_ID", id),
        None => command.env_remove("HOTKEY_RELAY_GOOGLE_CLIENT_ID"),
    };
    let mut server = Server(command.spawn().expect("start the relay binary"));
    let mut startup = String::new();
    BufReader::new(server.0.stdout.take().expect("relay stdout is piped"))
        .read_line(&mut startup)
        .expect("read relay startup message");
    let address = startup
        .trim()
        .strip_prefix("relay prototype listening on ")
        .expect("relay reported its listen address")
        .to_owned();
    (server, address)
}

#[test]
fn routes_websocket_hints_and_reaps_an_unresponsive_connection() {
    let (_server, address) = start(None);
    let address = address.as_str();

    let mut first = subscribe(address, "alice");
    let mut second = subscribe(address, "alice");
    let mut unrelated = subscribe(address, "bob");

    publish(address, "alice");
    frame(&mut first, 1, b"changed");
    frame(&mut second, 1, b"changed");
    publish(address, "bob");
    frame(&mut unrelated, 1, b"changed");

    drop(first);
    let mut reconnected = subscribe(address, "alice");
    publish(address, "alice");
    frame(&mut reconnected, 1, b"changed");
    frame(&mut second, 1, b"changed");

    frame(&mut unrelated, 9, b"relay");
    frame(&mut unrelated, 8, b"");
}

#[test]
fn google_mode_requires_a_bearer_token_and_disables_fixture_routes() {
    let (_server, address) = start(Some("desktop-client"));
    upgrade(&address, "/sessions", "", "HTTP/1.1 401 ");
    upgrade(
        &address,
        "/sessions",
        "Authorization: Bearer malformed\r\n",
        "HTTP/1.1 401 ",
    );
    upgrade(&address, "/sessions/alice", "", "HTTP/1.1 404 ");

    let mut socket = BufReader::new(connect(&address));
    write!(
        socket.get_mut(),
        "POST /hints/alice HTTP/1.1\r\nHost: {address}\r\nContent-Length: 0\r\n\r\n"
    )
    .expect("send fixture hint");
    read_headers(&mut socket, "HTTP/1.1 404 ");
}
