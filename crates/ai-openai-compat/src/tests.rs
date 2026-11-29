#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use hotkey_ai::UnavailableReason;
use hotkey_ai::{Ai, AiError, Availability, Backend, BackendFailure, GenerateRequest, Task};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{ApiKey, Config, Constraint, Endpoint, OpenAiCompatBackend};

struct Canned {
    gate: Option<std::sync::mpsc::Receiver<()>>,
    status: u16,
    location: Option<String>,
    body: String,
}

impl Canned {
    fn ok(content: &str) -> Self {
        let body = json!({"choices": [{"message": {"role": "assistant", "content": content}}]});
        Self {
            gate: None,
            status: 200,
            location: None,
            body: body.to_string(),
        }
    }

    fn status(status: u16) -> Self {
        Self {
            gate: None,
            status,
            location: None,
            body: "{}".to_owned(),
        }
    }
}

struct Server {
    address: SocketAddr,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn endpoint(&self) -> Endpoint {
        Endpoint::parse(&format!("http://{}/v1", self.address)).unwrap()
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

fn serve(responses: Vec<Canned>) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&requests);
    thread::spawn(move || {
        for canned in responses {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            seen.lock().unwrap().push(read_request(&mut stream));
            if let Some(gate) = &canned.gate {
                let _ = gate.recv();
            }
            let location = canned
                .location
                .map(|target| format!("Location: {target}\r\n"))
                .unwrap_or_default();
            let reply = format!(
                "HTTP/1.1 {} X\r\n{location}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                canned.status,
                canned.body.len(),
                canned.body
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    Server { address, requests }
}

fn read_request(stream: &mut std::net::TcpStream) -> String {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        let read = stream.read(&mut chunk).unwrap();
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
        let text = String::from_utf8_lossy(&buffer);
        if let Some(split) = text.find("\r\n\r\n") {
            let length = text[..split]
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().unwrap())
                })
                .unwrap_or(0);
            if buffer.len() >= split + 4 + length {
                break;
            }
        }
    }
    String::from_utf8_lossy(&buffer).into_owned()
}

fn request() -> GenerateRequest {
    GenerateRequest {
        instructions: "Name the intent.".to_owned(),
        input: "Please sign in".to_owned(),
        schema: json!({"type": "object"}),
    }
}

fn backend(server: &Server) -> OpenAiCompatBackend {
    OpenAiCompatBackend::new(Config::new(
        server.endpoint(),
        "deepseek-r1",
        Duration::from_secs(5),
    ))
}

fn body_of(raw_request: &str) -> Value {
    let (_, body) = raw_request.split_once("\r\n\r\n").unwrap();
    serde_json::from_str(body).unwrap()
}

#[tokio::test]
async fn posts_the_chat_request_and_returns_the_content() {
    let server = serve(vec![Canned::ok(r#"{"intent":"none"}"#)]);

    let output = backend(&server).generate(&request()).await.unwrap();

    assert_eq!(output.0, r#"{"intent":"none"}"#);
    let raw = &server.requests()[0];
    assert!(raw.starts_with("POST /v1/chat/completions HTTP/1.1"));
    let body = body_of(raw);
    assert_eq!(body["model"], "deepseek-r1");
    assert_eq!(body["messages"][1]["content"], "Please sign in");
    assert_eq!(body["response_format"]["type"], "json_schema");
}

#[tokio::test]
async fn sends_the_api_key_as_a_bearer_token() {
    let server = serve(vec![Canned::ok("{}")]);
    let config = Config::new(server.endpoint(), "m", Duration::from_secs(5))
        .with_api_key(ApiKey::new("sk-local").unwrap());

    OpenAiCompatBackend::new(config)
        .generate(&request())
        .await
        .unwrap();

    let raw = server.requests()[0].to_lowercase();
    assert!(raw.contains("authorization: bearer sk-local"));
}

#[tokio::test]
async fn omits_the_authorization_header_without_a_key() {
    let server = serve(vec![Canned::ok("{}")]);

    backend(&server).generate(&request()).await.unwrap();

    assert!(
        !server.requests()[0]
            .to_lowercase()
            .contains("authorization")
    );
}

#[tokio::test]
async fn prompt_constraint_sends_no_response_format() {
    let server = serve(vec![Canned::ok("{}")]);
    let config = Config::new(server.endpoint(), "m", Duration::from_secs(5))
        .with_constraint(Constraint::Prompt);

    OpenAiCompatBackend::new(config)
        .generate(&request())
        .await
        .unwrap();

    assert!(
        body_of(&server.requests()[0])
            .get("response_format")
            .is_none()
    );
}

#[tokio::test]
async fn maps_http_statuses_to_typed_failures() {
    let server = serve(vec![
        Canned::status(400),
        Canned::status(401),
        Canned::status(503),
        Canned::status(200),
    ]);
    let backend = backend(&server);

    assert_eq!(
        backend.generate(&request()).await.unwrap_err(),
        BackendFailure::Refused
    );
    assert_eq!(
        backend.generate(&request()).await.unwrap_err(),
        BackendFailure::Refused
    );
    assert_eq!(
        backend.generate(&request()).await.unwrap_err(),
        BackendFailure::Transport
    );
    assert_eq!(
        backend.generate(&request()).await.unwrap_err(),
        BackendFailure::Protocol
    );
}

#[tokio::test]
async fn a_closed_port_is_unreachable() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let endpoint = Endpoint::parse(&format!("http://{address}/v1")).unwrap();
    let backend = OpenAiCompatBackend::new(Config::new(endpoint, "m", Duration::from_secs(5)));

    let failure = backend.generate(&request()).await.unwrap_err();

    assert_eq!(
        failure,
        BackendFailure::Unavailable(UnavailableReason::Unreachable)
    );
}

#[tokio::test]
async fn redirects_are_never_followed() {
    let target = serve(vec![Canned::ok("{}")]);
    let redirect = Canned {
        gate: None,
        status: 307,
        location: Some(format!("http://{}/v1/chat/completions", target.address)),
        body: "{}".to_owned(),
    };
    let origin = serve(vec![redirect]);

    let failure = backend(&origin).generate(&request()).await.unwrap_err();

    assert_eq!(failure, BackendFailure::Protocol);
    assert!(target.requests().is_empty());
}

#[tokio::test]
async fn a_malformed_answer_is_a_protocol_failure() {
    let server = serve(vec![Canned {
        gate: None,
        status: 200,
        location: None,
        body: "<html>not json</html>".to_owned(),
    }]);

    let failure = backend(&server).generate(&request()).await.unwrap_err();

    assert_eq!(failure, BackendFailure::Protocol);
}

#[test]
fn reports_the_configured_context_and_one_request_at_a_time() {
    let endpoint = Endpoint::parse("http://localhost:11434/v1").unwrap();
    let config = Config::new(endpoint, "m", Duration::from_secs(8))
        .with_context_tokens(std::num::NonZeroUsize::new(8192).unwrap());
    let backend = OpenAiCompatBackend::new(config);

    assert_eq!(backend.availability(), Availability::Available);
    assert_eq!(backend.capabilities().context_tokens.get(), 8192);
    assert_eq!(backend.capabilities().max_concurrency.get(), 1);
}

#[test]
fn the_api_key_is_redacted_in_debug_output() {
    let key = ApiKey::new("sk-secret").unwrap();

    assert!(!format!("{key:?}").contains("sk-secret"));
    assert!(ApiKey::new("bad key").is_none());
    assert!(ApiKey::new("").is_none());
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Reading {
    intent: String,
}

struct ReadIntent;

impl Task for ReadIntent {
    type Output = Reading;

    const ID: &'static str = "test.read";
    const VERSION: u32 = 1;

    fn instructions() -> &'static str {
        "Name the intent."
    }

    fn schema() -> Value {
        json!({
            "type": "object",
            "properties": {"intent": {"type": "string"}},
            "required": ["intent"],
            "additionalProperties": false,
        })
    }
}

#[tokio::test]
async fn a_reasoning_model_answer_flows_through_the_whole_pipeline() {
    let content = "<think>this looks like a login mail</think>\n{\"intent\":\"open_link\"}";
    let server = serve(vec![Canned::ok(content)]);
    let ai = Ai::new(Arc::new(backend(&server)), Duration::from_secs(5));

    let reading = ai.run::<ReadIntent>("Please sign in").await.unwrap();

    assert_eq!(reading.intent, "open_link");
}

#[tokio::test]
async fn an_unreachable_endpoint_surfaces_as_unavailable() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let endpoint = Endpoint::parse(&format!("http://{address}")).unwrap();
    let ai = Ai::new(
        Arc::new(OpenAiCompatBackend::new(Config::new(
            endpoint,
            "m",
            Duration::from_secs(5),
        ))),
        Duration::from_secs(5),
    );

    let error = ai.run::<ReadIntent>("hello").await.unwrap_err();

    assert_eq!(error, AiError::Unavailable(UnavailableReason::Unreachable));
}

async fn until<T>(mut ready: impl FnMut() -> Option<T>) -> T {
    for _ in 0..200 {
        if let Some(value) = ready() {
            return value;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the condition was never met");
}

fn held_response() -> (Canned, std::sync::mpsc::Sender<()>) {
    let (release, gate) = std::sync::mpsc::channel();
    let mut held = Canned::ok(r#"{"intent":"none"}"#);
    held.gate = Some(gate);
    (held, release)
}

#[tokio::test]
async fn a_second_request_is_refused_while_the_first_still_runs() {
    let (held, release) = held_response();
    let server = serve(vec![held]);
    let backend = Arc::new(backend(&server));
    let request = request();

    let running = {
        let backend = Arc::clone(&backend);
        let request = request.clone();
        tokio::spawn(async move { backend.generate(&request).await })
    };
    until(|| (server.requests().len() == 1).then_some(())).await;
    let second = backend.generate(&request).await;
    release.send(()).unwrap();

    assert_eq!(second, Err(BackendFailure::Transport));
    assert!(running.await.unwrap().is_ok());
}

#[tokio::test]
async fn the_slot_stays_taken_after_the_caller_gives_up_and_frees_when_the_request_ends() {
    let (held, release) = held_response();
    let server = serve(vec![held, Canned::ok(r#"{"intent":"none"}"#)]);
    let backend = backend(&server);
    let request = request();

    let abandoned = tokio::time::timeout(Duration::from_millis(100), async {
        let running = backend.generate(&request);
        running.await
    })
    .await;
    assert!(abandoned.is_err());
    until(|| (server.requests().len() == 1).then_some(())).await;
    assert_eq!(
        backend.generate(&request).await,
        Err(BackendFailure::Transport)
    );

    release.send(()).unwrap();
    for _ in 0..200 {
        if backend.generate(&request).await.is_ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the slot was never freed");
}
