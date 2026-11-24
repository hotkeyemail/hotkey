//! The Microsoft adapter against a local fake token endpoint and a fake browser.
//! No Microsoft account or network access is needed.
use std::{
    collections::HashMap,
    error::Error,
    net::Ipv4Addr,
    sync::{Arc, Mutex},
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::json;
use tokio::{
    io::AsyncWriteExt,
    net::{TcpListener, TcpStream},
};
use url::Url;

use super::MicrosoftProvider;
use crate::accounts::{
    ProviderError,
    credentials::Secret,
    oauth::{
        BrowserLaunchFailed, OpenBrowser,
        pkce::challenge_for,
        test_support::{read_form_request, visit},
    },
    provider::{AuthorizationRequest, AuthorizedAccount, IdentityProvider},
};

type TestResult = Result<(), Box<dyn Error>>;

const CLIENT_ID: &str = "client-id.example.invalid";
const REFRESH_TOKEN: &str = "refresh-token-value";
const GRANTED_SCOPES: &str = "Mail.ReadWrite Mail.Send User.Read profile openid email";

#[derive(Clone)]
struct Success {
    audience: String,
    tenant_in_issuer: String,
    omit_refresh_token: bool,
    granted_scope: Option<String>,
}

impl Success {
    fn normal() -> Self {
        Self {
            audience: CLIENT_ID.to_owned(),
            tenant_in_issuer: "tenant-1".to_owned(),
            omit_refresh_token: false,
            granted_scope: Some(GRANTED_SCOPES.to_owned()),
        }
    }
}

#[derive(Clone)]
enum TokenReply {
    Success(Success),
    Raw(u16, String),
}

struct FakeState {
    reply: TokenReply,
    nonce: String,
    token_requests: Vec<HashMap<String, String>>,
}

struct FakeMicrosoft {
    port: u16,
    state: Arc<Mutex<FakeState>>,
}

impl FakeMicrosoft {
    async fn start() -> Result<Self, Box<dyn Error>> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        let state = Arc::new(Mutex::new(FakeState {
            reply: TokenReply::Success(Success::normal()),
            nonce: String::new(),
            token_requests: Vec::new(),
        }));
        let served = Arc::clone(&state);
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let state = Arc::clone(&served);
                tokio::spawn(async move {
                    let _ = serve(stream, state).await;
                });
            }
        });
        Ok(Self { port, state })
    }

    fn endpoint(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    fn with_state<T>(&self, read: impl FnOnce(&mut FakeState) -> T) -> T {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        read(&mut state)
    }

    fn token_requests(&self) -> Vec<HashMap<String, String>> {
        self.with_state(|state| state.token_requests.clone())
    }

    fn reply_with(&self, reply: TokenReply) {
        self.with_state(|state| state.reply = reply);
    }
}

async fn serve(mut stream: TcpStream, state: Arc<Mutex<FakeState>>) -> Result<(), Box<dyn Error>> {
    let (_, form) = read_form_request(&mut stream).await?;
    let (status, body) = {
        let mut state = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.token_requests.push(form);
        token_response(&state)
    };
    let response = format!(
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await?;
    stream.shutdown().await?;
    Ok(())
}

fn token_response(state: &FakeState) -> (u16, String) {
    match &state.reply {
        TokenReply::Raw(status, body) => (*status, body.clone()),
        TokenReply::Success(Success {
            audience,
            tenant_in_issuer,
            omit_refresh_token,
            granted_scope,
        }) => {
            let claims = json!({
                "iss": format!("https://login.microsoftonline.com/{tenant_in_issuer}/v2.0"),
                "tid": "tenant-1",
                "aud": audience,
                "sub": "microsoft-subject-1",
                "exp": 4_000_000_000_u64,
                "nonce": state.nonce,
                "email": "person@example.invalid",
            });
            let encode = |value: &serde_json::Value| URL_SAFE_NO_PAD.encode(value.to_string());
            let mut body = serde_json::Map::new();
            body.insert(
                "id_token".into(),
                json!(format!(
                    "{}.{}.signature",
                    encode(&json!({"alg": "none"})),
                    encode(&claims)
                )),
            );
            if !omit_refresh_token {
                body.insert("refresh_token".into(), json!(REFRESH_TOKEN));
            }
            if let Some(scope) = granted_scope {
                body.insert("scope".into(), json!(scope));
            }
            (200, serde_json::Value::Object(body).to_string())
        }
    }
}

#[derive(Clone, Copy)]
enum Browser {
    Approves,
    Denies,
    CannotOpen,
}

struct FakeBrowser {
    opened: Arc<Mutex<Vec<Url>>>,
    open: OpenBrowser,
}

impl FakeBrowser {
    fn new(behavior: Browser, microsoft: &FakeMicrosoft) -> Self {
        let opened: Arc<Mutex<Vec<Url>>> = Arc::default();
        let recorded = Arc::clone(&opened);
        let microsoft_state = Arc::clone(&microsoft.state);
        let open: OpenBrowser = Arc::new(move |url| {
            if matches!(behavior, Browser::CannotOpen) {
                return Err(BrowserLaunchFailed);
            }
            let url = Url::parse(url).map_err(|_| BrowserLaunchFailed)?;
            let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
            if let Ok(mut state) = microsoft_state.lock() {
                state.nonce = query.get("nonce").cloned().unwrap_or_default();
            }
            if let Ok(mut opened) = recorded.lock() {
                opened.push(url);
            }
            let redirect = query.get("redirect_uri").cloned().unwrap_or_default();
            let state = query.get("state").cloned().unwrap_or_default();
            tokio::spawn(async move {
                let outcome = match behavior {
                    Browser::Approves => format!("code=auth-code&state={state}"),
                    Browser::Denies => format!("error=access_denied&state={state}"),
                    Browser::CannotOpen => return,
                };
                let _ = visit(&redirect, &outcome).await;
            });
            Ok(())
        });
        Self { opened, open }
    }

    fn authorization_url(&self) -> Result<Url, Box<dyn Error>> {
        self.opened
            .lock()
            .map_err(|_| "poisoned")?
            .last()
            .cloned()
            .ok_or_else(|| "no browser was opened".into())
    }
}

fn provider(microsoft: &FakeMicrosoft, browser: &FakeBrowser) -> MicrosoftProvider {
    MicrosoftProvider::for_tests(
        CLIENT_ID,
        microsoft.endpoint("/authorize"),
        microsoft.endpoint("/token"),
        Arc::clone(&browser.open),
    )
}

async fn authorize(
    provider: &MicrosoftProvider,
    login_hint: Option<&str>,
) -> Result<AuthorizedAccount, ProviderError> {
    provider
        .authorize(AuthorizationRequest {
            login_hint: login_hint.map(str::to_owned),
        })
        .await
}

#[tokio::test]
async fn a_successful_sign_in_returns_the_tenant_identity_and_refresh_token() -> TestResult {
    let microsoft = FakeMicrosoft::start().await?;
    let browser = FakeBrowser::new(Browser::Approves, &microsoft);

    let account = authorize(&provider(&microsoft, &browser), None).await?;

    assert_eq!(account.email, "person@example.invalid");
    assert_eq!(account.identity.subject(), "microsoft-subject-1");
    assert_eq!(
        account.identity.issuer(),
        "https://login.microsoftonline.com/tenant-1/v2.0"
    );
    assert_eq!(account.credentials.expose(), REFRESH_TOKEN.as_bytes());
    Ok(())
}

#[tokio::test]
async fn the_authorization_request_uses_pkce_state_nonce_and_the_mail_scopes() -> TestResult {
    let microsoft = FakeMicrosoft::start().await?;
    let browser = FakeBrowser::new(Browser::Approves, &microsoft);

    authorize(
        &provider(&microsoft, &browser),
        Some("person@example.invalid"),
    )
    .await?;

    let url = browser.authorization_url()?;
    let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
    assert_eq!(query["client_id"], CLIENT_ID);
    assert_eq!(query["response_type"], "code");
    assert_eq!(query["code_challenge_method"], "S256");
    assert_eq!(query["prompt"], "select_account");
    assert_eq!(query["login_hint"], "person@example.invalid");
    for scope in ["offline_access", "Mail.ReadWrite", "Mail.Send", "User.Read"] {
        assert!(query["scope"].split(' ').any(|granted| granted == scope));
    }
    assert!(query["redirect_uri"].starts_with("http://localhost:"));
    assert!(query["state"].len() >= 43 && query["nonce"].len() >= 43);
    let exchange = &microsoft.token_requests()[0];
    assert_eq!(
        challenge_for(&exchange["code_verifier"]),
        query["code_challenge"]
    );
    Ok(())
}

#[tokio::test]
async fn the_code_exchange_sends_no_client_secret_and_repeats_the_redirect_uri() -> TestResult {
    let microsoft = FakeMicrosoft::start().await?;
    let browser = FakeBrowser::new(Browser::Approves, &microsoft);

    authorize(&provider(&microsoft, &browser), None).await?;

    let requests = microsoft.token_requests();
    assert_eq!(requests.len(), 1);
    let exchange = &requests[0];
    assert_eq!(exchange["grant_type"], "authorization_code");
    assert_eq!(exchange["code"], "auth-code");
    assert_eq!(exchange["client_id"], CLIENT_ID);
    assert!(!exchange.contains_key("client_secret"));
    let url = browser.authorization_url()?;
    let redirect = url
        .query_pairs()
        .find(|(name, _)| name == "redirect_uri")
        .map(|(_, value)| value.into_owned());
    assert_eq!(redirect.as_deref(), Some(exchange["redirect_uri"].as_str()));
    Ok(())
}

#[tokio::test]
async fn a_user_denial_is_reported_without_contacting_the_token_endpoint() -> TestResult {
    let microsoft = FakeMicrosoft::start().await?;
    let browser = FakeBrowser::new(Browser::Denies, &microsoft);

    let result = authorize(&provider(&microsoft, &browser), None).await;

    assert_eq!(result.err(), Some(ProviderError::Denied));
    assert!(microsoft.token_requests().is_empty());
    Ok(())
}

#[tokio::test]
async fn a_browser_that_cannot_open_fails_the_attempt() -> TestResult {
    let microsoft = FakeMicrosoft::start().await?;
    let browser = FakeBrowser::new(Browser::CannotOpen, &microsoft);

    let result = authorize(&provider(&microsoft, &browser), None).await;

    assert_eq!(result.err(), Some(ProviderError::Failed));
    Ok(())
}

#[tokio::test]
async fn token_endpoint_failures_and_incomplete_responses_fail_the_attempt() -> TestResult {
    let replies = [
        TokenReply::Raw(400, r#"{"error":"invalid_grant"}"#.to_owned()),
        TokenReply::Raw(500, "{}".to_owned()),
        TokenReply::Raw(200, "not json".to_owned()),
        TokenReply::Success(Success {
            omit_refresh_token: true,
            ..Success::normal()
        }),
        TokenReply::Success(Success {
            audience: "another-client".to_owned(),
            ..Success::normal()
        }),
        TokenReply::Success(Success {
            tenant_in_issuer: "tenant-2".to_owned(),
            ..Success::normal()
        }),
    ];
    for reply in replies {
        let microsoft = FakeMicrosoft::start().await?;
        microsoft.reply_with(reply);
        let browser = FakeBrowser::new(Browser::Approves, &microsoft);

        let result = authorize(&provider(&microsoft, &browser), None).await;

        assert_eq!(result.err(), Some(ProviderError::Failed));
    }
    Ok(())
}

#[tokio::test]
async fn a_sign_in_without_the_mail_scopes_is_declined() -> TestResult {
    for granted in [
        None,
        Some("openid profile email User.Read"),
        Some("Mail.Send"),
    ] {
        let microsoft = FakeMicrosoft::start().await?;
        microsoft.reply_with(TokenReply::Success(Success {
            granted_scope: granted.map(str::to_owned),
            ..Success::normal()
        }));
        let browser = FakeBrowser::new(Browser::Approves, &microsoft);

        let result = authorize(&provider(&microsoft, &browser), None).await;

        assert_eq!(result.err(), Some(ProviderError::Denied), "{granted:?}");
    }
    Ok(())
}

#[test]
fn graph_prefixed_and_differently_cased_scopes_count_as_granted() {
    assert!(super::grants_mail_access(Some(
        "https://graph.microsoft.com/Mail.ReadWrite https://graph.microsoft.com/mail.send openid"
    )));
    assert!(!super::grants_mail_access(Some("Mail.ReadWrite")));
}

#[tokio::test]
async fn revoking_succeeds_without_a_request_because_microsoft_has_no_endpoint() -> TestResult {
    let microsoft = FakeMicrosoft::start().await?;
    let browser = FakeBrowser::new(Browser::Approves, &microsoft);

    let result = provider(&microsoft, &browser)
        .revoke(&Secret::new(b"token".to_vec()))
        .await;

    assert_eq!(result, Ok(()));
    assert!(microsoft.token_requests().is_empty());
    Ok(())
}

#[test]
fn https_is_required_for_the_real_endpoints() {
    assert!(super::TOKEN_ENDPOINT.starts_with("https://"));
    assert!(super::AUTHORIZATION_ENDPOINT.starts_with("https://"));
}
