//! The Google adapter against a local fake of Google's endpoints and a fake browser.
//! No Google account or network access is needed.
mod live_quota;

use std::{
    collections::{BTreeMap, HashMap},
    error::Error,
    net::Ipv4Addr,
    sync::{Arc, Mutex},
    time::Duration,
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hotkey_engine::{AccountId, account::Authentication};
use serde_json::json;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use url::Url;

use super::{GoogleProvider, OpenBrowser, pkce::challenge_for};
use crate::{
    accounts::{
        AccountLifecycle, CredentialStore, Credentials, LifecycleConfig, ProviderError,
        credentials::{CredentialStoreError, Secret},
        provider::{AuthorizationRequest, IdentityProvider},
    },
    persistence::Persistence,
};

type TestResult = Result<(), Box<dyn Error>>;

const CLIENT_ID: &str = "client-id.example.invalid";
const REFRESH_TOKEN: &str = "refresh-token-value";

// ------------------------------------------------------------ fake Google

#[derive(Clone)]
enum TokenReply {
    /// A normal response whose ID token carries the nonce from the authorization URL.
    Success {
        audience: String,
        omit_refresh_token: bool,
        omit_id_token: bool,
        /// The `scope` Google reports granting; `None` omits the field.
        granted_scope: Option<String>,
    },
    Raw(u16, String),
}

impl TokenReply {
    fn success() -> Self {
        Self::Success {
            audience: CLIENT_ID.to_owned(),
            omit_refresh_token: false,
            omit_id_token: false,
            granted_scope: Some(GRANTED_SCOPES.to_owned()),
        }
    }
}

const GRANTED_SCOPES: &str =
    "openid https://www.googleapis.com/auth/userinfo.email https://mail.google.com/";

struct FakeGoogleState {
    token_reply: TokenReply,
    revoke_reply: (u16, String),
    /// The nonce the browser was sent, which a real Google echoes in the ID token.
    nonce: String,
    token_requests: Vec<HashMap<String, String>>,
    revoke_requests: Vec<HashMap<String, String>>,
}

struct FakeGoogle {
    port: u16,
    state: Arc<Mutex<FakeGoogleState>>,
}

impl FakeGoogle {
    async fn start() -> Result<Self, Box<dyn Error>> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        let state = Arc::new(Mutex::new(FakeGoogleState {
            token_reply: TokenReply::success(),
            revoke_reply: (200, "{}".to_owned()),
            nonce: String::new(),
            token_requests: Vec::new(),
            revoke_requests: Vec::new(),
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

    fn with_state<T>(&self, read: impl FnOnce(&mut FakeGoogleState) -> T) -> T {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        read(&mut state)
    }

    fn token_requests(&self) -> Vec<HashMap<String, String>> {
        self.with_state(|state| state.token_requests.clone())
    }

    fn revoke_requests(&self) -> Vec<HashMap<String, String>> {
        self.with_state(|state| state.revoke_requests.clone())
    }

    fn reply_to_token_requests_with(&self, reply: TokenReply) {
        self.with_state(|state| state.token_reply = reply);
    }

    fn reply_to_revocations_with(&self, status: u16, body: &str) {
        self.with_state(|state| state.revoke_reply = (status, body.to_owned()));
    }
}

async fn serve(
    mut stream: TcpStream,
    state: Arc<Mutex<FakeGoogleState>>,
) -> Result<(), Box<dyn Error>> {
    let (path, form) = read_form_request(&mut stream).await?;
    let (status, body) = {
        let mut state = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match path.as_str() {
            "/token" => {
                state.token_requests.push(form);
                token_response(&state)
            }
            "/revoke" => {
                state.revoke_requests.push(form);
                state.revoke_reply.clone()
            }
            _ => (404, "{}".to_owned()),
        }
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

fn token_response(state: &FakeGoogleState) -> (u16, String) {
    match &state.token_reply {
        TokenReply::Raw(status, body) => (*status, body.clone()),
        TokenReply::Success {
            audience,
            omit_refresh_token,
            omit_id_token,
            granted_scope,
        } => {
            let mut body = serde_json::Map::new();
            if !omit_refresh_token {
                body.insert("refresh_token".into(), json!(REFRESH_TOKEN));
            }
            if !omit_id_token {
                let claims = json!({
                    "iss": "https://accounts.google.com",
                    "aud": audience,
                    "sub": "google-subject-1",
                    "exp": 4_000_000_000_u64,
                    "nonce": state.nonce,
                    "email": "person@example.invalid",
                });
                body.insert("id_token".into(), json!(id_token(&claims)));
            }
            if let Some(scope) = granted_scope {
                body.insert("scope".into(), json!(scope));
            }
            (200, serde_json::Value::Object(body).to_string())
        }
    }
}

/// Signatures are not checked (see `identity`), so the fake does not sign.
fn id_token(claims: &serde_json::Value) -> String {
    let encode = |value: &serde_json::Value| URL_SAFE_NO_PAD.encode(value.to_string());
    format!(
        "{}.{}.signature",
        encode(&json!({"alg": "none"})),
        encode(claims)
    )
}

/// Reads one HTTP request and returns its path and URL-encoded form body.
async fn read_form_request(
    stream: &mut TcpStream,
) -> Result<(String, HashMap<String, String>), Box<dyn Error>> {
    let mut received = Vec::new();
    let mut chunk = [0_u8; 2048];
    let (head_end, content_length) = loop {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            return Err("connection closed early".into());
        }
        received.extend_from_slice(&chunk[..read]);
        if let Some(position) = received.windows(4).position(|window| window == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&received[..position]).to_lowercase();
            let length = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap_or(0);
            break (position + 4, length);
        }
    };
    while received.len() < head_end + content_length {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        received.extend_from_slice(&chunk[..read]);
    }
    let head = String::from_utf8_lossy(&received[..head_end]).into_owned();
    let path = head
        .split(' ')
        .nth(1)
        .ok_or("no request target")?
        .to_owned();
    let form = url::form_urlencoded::parse(&received[head_end..])
        .into_owned()
        .collect();
    Ok((path, form))
}

// ------------------------------------------------------------ fake browser

#[derive(Clone, Copy)]
enum Browser {
    /// Signs in: sends the provider the code with the right state.
    Approves,
    /// A hostile local request with a wrong state arrives before the real one.
    ProbedBeforeApproving,
    Denies,
    /// Opens but never completes, like a user who walks away.
    Ignores,
    /// The system could not open a browser.
    CannotOpen,
}

struct FakeBrowser {
    opened: Arc<Mutex<Vec<Url>>>,
    open: OpenBrowser,
}

impl FakeBrowser {
    fn new(behavior: Browser, google: &FakeGoogle) -> Self {
        let opened: Arc<Mutex<Vec<Url>>> = Arc::default();
        let recorded = Arc::clone(&opened);
        let google_state = Arc::clone(&google.state);
        let open: OpenBrowser = Arc::new(move |url| {
            if matches!(behavior, Browser::CannotOpen) {
                return Err(super::BrowserLaunchFailed);
            }
            let url = Url::parse(url).map_err(|_| super::BrowserLaunchFailed)?;
            let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
            if let Ok(mut state) = google_state.lock() {
                state.nonce = query.get("nonce").cloned().unwrap_or_default();
            }
            if let Ok(mut opened) = recorded.lock() {
                opened.push(url);
            }
            let redirect = query.get("redirect_uri").cloned().unwrap_or_default();
            let state = query.get("state").cloned().unwrap_or_default();
            tokio::spawn(async move {
                match behavior {
                    Browser::Approves => {
                        let _ = visit(&redirect, &format!("code=auth-code&state={state}")).await;
                    }
                    Browser::ProbedBeforeApproving => {
                        let _ = visit(&redirect, "code=stolen&state=guess").await;
                        let _ = visit(&redirect, &format!("code=auth-code&state={state}")).await;
                    }
                    Browser::Denies => {
                        let _ =
                            visit(&redirect, &format!("error=access_denied&state={state}")).await;
                    }
                    Browser::Ignores | Browser::CannotOpen => {}
                }
            });
            Ok(())
        });
        Self { opened, open }
    }

    /// The authorization URL most recently opened.
    fn authorization_url(&self) -> Result<Url, Box<dyn Error>> {
        self.opened
            .lock()
            .map_err(|_| "poisoned")?
            .last()
            .cloned()
            .ok_or_else(|| "no browser was opened".into())
    }
}

async fn visit(redirect_uri: &str, query: &str) -> Result<(), Box<dyn Error>> {
    let redirect = Url::parse(redirect_uri)?;
    let port = redirect.port().ok_or("redirect has no port")?;
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
    let request = format!(
        "GET {}?{query} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n",
        redirect.path()
    );
    stream.write_all(request.as_bytes()).await?;
    let mut ignored = String::new();
    stream.read_to_string(&mut ignored).await?;
    Ok(())
}

fn provider(google: &FakeGoogle, browser: &FakeBrowser) -> GoogleProvider {
    GoogleProvider::for_tests(
        CLIENT_ID,
        google.endpoint("/authorize"),
        google.endpoint("/token"),
        google.endpoint("/revoke"),
        Arc::clone(&browser.open),
    )
}

async fn authorize(
    provider: &GoogleProvider,
    login_hint: Option<&str>,
) -> Result<crate::accounts::provider::AuthorizedAccount, ProviderError> {
    provider
        .authorize(AuthorizationRequest {
            login_hint: login_hint.map(str::to_owned),
        })
        .await
}

// ------------------------------------------------------------ authorization

#[tokio::test]
async fn a_successful_sign_in_returns_the_verified_identity_and_refresh_token() -> TestResult {
    let google = FakeGoogle::start().await?;
    let browser = FakeBrowser::new(Browser::Approves, &google);

    let account = authorize(&provider(&google, &browser), None).await?;

    assert_eq!(account.identity.subject(), "google-subject-1");
    assert_eq!(account.email, "person@example.invalid");
    assert_eq!(account.credentials.expose(), REFRESH_TOKEN.as_bytes());
    Ok(())
}

#[tokio::test]
async fn the_authorization_request_uses_pkce_state_nonce_and_gmail_scopes() -> TestResult {
    let google = FakeGoogle::start().await?;
    let browser = FakeBrowser::new(Browser::Approves, &google);

    authorize(&provider(&google, &browser), None).await?;

    let url = browser.authorization_url()?;
    let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
    assert_eq!(query["client_id"], CLIENT_ID);
    assert_eq!(query["response_type"], "code");
    assert_eq!(query["scope"], "openid email https://mail.google.com/");
    assert_eq!(query["code_challenge_method"], "S256");
    assert_eq!(query["access_type"], "offline");
    assert_eq!(query["prompt"], "consent");
    assert!(query["redirect_uri"].starts_with("http://127.0.0.1:"));
    assert!(!query["state"].is_empty() && !query["nonce"].is_empty());
    assert!(!query.contains_key("login_hint"));
    Ok(())
}

#[tokio::test]
async fn the_code_exchange_proves_the_verifier_and_repeats_the_redirect_uri() -> TestResult {
    let google = FakeGoogle::start().await?;
    let browser = FakeBrowser::new(Browser::Approves, &google);

    authorize(&provider(&google, &browser), None).await?;

    let query: HashMap<String, String> = browser
        .authorization_url()?
        .query_pairs()
        .into_owned()
        .collect();
    let requests = google.token_requests();
    assert_eq!(requests.len(), 1);
    let exchange = &requests[0];
    assert_eq!(exchange["grant_type"], "authorization_code");
    assert_eq!(exchange["code"], "auth-code");
    assert_eq!(exchange["client_id"], CLIENT_ID);
    assert_eq!(exchange["client_secret"], "client-secret");
    assert_eq!(exchange["redirect_uri"], query["redirect_uri"]);
    assert_eq!(
        challenge_for(&exchange["code_verifier"]),
        query["code_challenge"]
    );
    Ok(())
}

#[tokio::test]
async fn reconnecting_passes_the_email_as_a_login_hint() -> TestResult {
    let google = FakeGoogle::start().await?;
    let browser = FakeBrowser::new(Browser::Approves, &google);

    authorize(&provider(&google, &browser), Some("person@example.invalid")).await?;

    let query: HashMap<String, String> = browser
        .authorization_url()?
        .query_pairs()
        .into_owned()
        .collect();
    assert_eq!(query["login_hint"], "person@example.invalid");
    Ok(())
}

#[tokio::test]
async fn a_hostile_request_with_the_wrong_state_cannot_hijack_the_flow() -> TestResult {
    let google = FakeGoogle::start().await?;
    let browser = FakeBrowser::new(Browser::ProbedBeforeApproving, &google);

    authorize(&provider(&google, &browser), None).await?;

    let requests = google.token_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0]["code"], "auth-code",
        "the stolen code must never be exchanged"
    );
    Ok(())
}

#[tokio::test]
async fn a_user_denial_is_reported_without_contacting_the_token_endpoint() -> TestResult {
    let google = FakeGoogle::start().await?;
    let browser = FakeBrowser::new(Browser::Denies, &google);

    let result = authorize(&provider(&google, &browser), None).await.err();

    assert_eq!(result, Some(ProviderError::Denied));
    assert!(google.token_requests().is_empty());
    Ok(())
}

#[tokio::test]
async fn a_browser_that_cannot_open_fails_the_attempt() -> TestResult {
    let google = FakeGoogle::start().await?;
    let browser = FakeBrowser::new(Browser::CannotOpen, &google);

    let result = authorize(&provider(&google, &browser), None).await.err();

    assert_eq!(result, Some(ProviderError::Failed));
    Ok(())
}

#[tokio::test]
async fn token_endpoint_failures_and_incomplete_responses_fail_the_attempt() -> TestResult {
    let replies = [
        TokenReply::Raw(400, r#"{"error":"invalid_grant"}"#.to_owned()),
        TokenReply::Raw(500, "oops".to_owned()),
        TokenReply::Raw(200, "not json".to_owned()),
        TokenReply::Raw(200, "x".repeat(70 * 1024)),
        TokenReply::Success {
            audience: CLIENT_ID.to_owned(),
            omit_refresh_token: true,
            omit_id_token: false,
            granted_scope: Some(GRANTED_SCOPES.to_owned()),
        },
        TokenReply::Success {
            audience: CLIENT_ID.to_owned(),
            omit_refresh_token: false,
            omit_id_token: true,
            granted_scope: Some(GRANTED_SCOPES.to_owned()),
        },
    ];
    for reply in replies {
        let google = FakeGoogle::start().await?;
        google.reply_to_token_requests_with(reply);
        let browser = FakeBrowser::new(Browser::Approves, &google);

        let result = authorize(&provider(&google, &browser), None).await.err();

        assert_eq!(result, Some(ProviderError::Failed));
    }
    Ok(())
}

#[tokio::test]
async fn a_sign_in_without_gmail_access_is_declined_and_its_token_revoked() -> TestResult {
    let ungranted_scopes = [
        None,
        Some("openid https://www.googleapis.com/auth/userinfo.email".to_owned()),
        // A different Gmail scope is not full access.
        Some("openid https://www.googleapis.com/auth/gmail.readonly".to_owned()),
    ];
    for granted_scope in ungranted_scopes {
        let google = FakeGoogle::start().await?;
        google.reply_to_token_requests_with(TokenReply::Success {
            audience: CLIENT_ID.to_owned(),
            omit_refresh_token: false,
            omit_id_token: false,
            granted_scope,
        });
        let browser = FakeBrowser::new(Browser::Approves, &google);

        let result = authorize(&provider(&google, &browser), None).await.err();

        assert_eq!(result, Some(ProviderError::Denied));
        let revocations = google.revoke_requests();
        assert_eq!(revocations.len(), 1);
        assert_eq!(revocations[0]["token"], REFRESH_TOKEN);
    }
    Ok(())
}

#[tokio::test]
async fn an_id_token_for_another_client_is_rejected() -> TestResult {
    let google = FakeGoogle::start().await?;
    google.reply_to_token_requests_with(TokenReply::Success {
        audience: "someone-elses-client".to_owned(),
        omit_refresh_token: false,
        omit_id_token: false,
        granted_scope: Some(GRANTED_SCOPES.to_owned()),
    });
    let browser = FakeBrowser::new(Browser::Approves, &google);

    let result = authorize(&provider(&google, &browser), None).await.err();

    assert_eq!(result, Some(ProviderError::Failed));
    Ok(())
}

#[tokio::test]
async fn cancelling_a_sign_in_closes_the_loopback_port() -> TestResult {
    let google = FakeGoogle::start().await?;
    let browser = FakeBrowser::new(Browser::Ignores, &google);
    let provider = Arc::new(provider(&google, &browser));
    let attempt = tokio::spawn({
        let provider = Arc::clone(&provider);
        async move { authorize(&provider, None).await.map(|_| ()) }
    });
    let redirect_port = loop {
        if let Ok(url) = browser.authorization_url() {
            let redirect = url
                .query_pairs()
                .find(|(name, _)| name == "redirect_uri")
                .map(|(_, value)| value.into_owned())
                .ok_or("no redirect")?;
            break Url::parse(&redirect)?.port().ok_or("no port")?;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    };
    assert!(
        TcpStream::connect((Ipv4Addr::LOCALHOST, redirect_port))
            .await
            .is_ok()
    );

    attempt.abort();
    let _ = attempt.await;

    assert!(
        TcpStream::connect((Ipv4Addr::LOCALHOST, redirect_port))
            .await
            .is_err()
    );
    Ok(())
}

// ------------------------------------------------------------- revocation

#[tokio::test]
async fn revoking_sends_the_refresh_token_to_the_revocation_endpoint() -> TestResult {
    let google = FakeGoogle::start().await?;
    let browser = FakeBrowser::new(Browser::Approves, &google);

    let secret = Secret::new(REFRESH_TOKEN.as_bytes().to_vec());
    provider(&google, &browser).revoke(&secret).await?;

    let requests = google.revoke_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["token"], REFRESH_TOKEN);
    Ok(())
}

#[tokio::test]
async fn a_token_google_already_considers_invalid_counts_as_revoked() -> TestResult {
    let google = FakeGoogle::start().await?;
    google.reply_to_revocations_with(400, r#"{"error":"invalid_token"}"#);
    let browser = FakeBrowser::new(Browser::Approves, &google);

    let result = provider(&google, &browser)
        .revoke(&Secret::new(b"stale".to_vec()))
        .await;

    assert_eq!(result, Ok(()));
    Ok(())
}

#[tokio::test]
async fn other_revocation_failures_are_reported() -> TestResult {
    for (status, body) in [
        (500, "{}"),
        (400, r#"{"error":"invalid_request"}"#),
        (400, "garbage"),
    ] {
        let google = FakeGoogle::start().await?;
        google.reply_to_revocations_with(status, body);
        let browser = FakeBrowser::new(Browser::Approves, &google);

        let result = provider(&google, &browser)
            .revoke(&Secret::new(b"token".to_vec()))
            .await;

        assert_eq!(result, Err(ProviderError::Failed), "{status} {body}");
    }
    Ok(())
}

#[tokio::test]
async fn an_unreachable_provider_fails_revocation_instead_of_hanging() -> TestResult {
    let google = FakeGoogle::start().await?;
    let browser = FakeBrowser::new(Browser::Approves, &google);
    let mut unreachable = provider(&google, &browser);
    unreachable.http = super::token_client::TokenClient::new(
        super::token_client::ClientCredentials {
            id: CLIENT_ID.to_owned(),
            secret: zeroize::Zeroizing::new("client-secret".to_owned()),
        },
        "http://127.0.0.1:1/token".to_owned(),
        "http://127.0.0.1:1/revoke".to_owned(),
        false,
    );

    let result = unreachable.revoke(&Secret::new(b"token".to_vec())).await;

    assert_eq!(result, Err(ProviderError::Failed));
    Ok(())
}

#[test]
fn https_is_required_for_the_real_endpoints() {
    // Tokens and the client secret must never travel over plain HTTP.
    assert!(super::TOKEN_ENDPOINT.starts_with("https://"));
    assert!(super::REVOCATION_ENDPOINT.starts_with("https://"));
    assert!(super::AUTHORIZATION_ENDPOINT.starts_with("https://"));
}

// ------------------------------------------------- with the account lifecycle

#[derive(Default)]
struct MemoryStore(Mutex<BTreeMap<u32, Vec<u8>>>);

impl CredentialStore for MemoryStore {
    fn read(&self, account: AccountId) -> Result<Option<Secret>, CredentialStoreError> {
        let entries = self.0.lock().map_err(|_| CredentialStoreError)?;
        Ok(entries.get(&account.0).cloned().map(Secret::new))
    }

    fn write(&self, account: AccountId, secret: &Secret) -> Result<(), CredentialStoreError> {
        let mut entries = self.0.lock().map_err(|_| CredentialStoreError)?;
        entries.insert(account.0, secret.expose().to_vec());
        Ok(())
    }

    fn delete(&self, account: AccountId) -> Result<(), CredentialStoreError> {
        let mut entries = self.0.lock().map_err(|_| CredentialStoreError)?;
        entries.remove(&account.0);
        Ok(())
    }
}

#[tokio::test]
async fn a_google_account_connects_survives_restart_and_disconnects_with_revocation() -> TestResult
{
    let google = FakeGoogle::start().await?;
    let browser = FakeBrowser::new(Browser::Approves, &google);
    let provider: Arc<dyn IdentityProvider> = Arc::new(provider(&google, &browser));
    let store = Arc::new(MemoryStore::default());
    let directory = std::env::temp_dir().join(format!("hotkey-google-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let start = || async {
        let persistence = Arc::new(Persistence::open(&directory).await?);
        let engine = Arc::new(hotkey_engine::Engine::new(directory.join("accounts")));
        let lifecycle = AccountLifecycle::start(
            persistence,
            engine,
            Credentials::new(Arc::clone(&store) as Arc<dyn CredentialStore>),
            Arc::clone(&provider),
            LifecycleConfig::default(),
        )
        .await?;
        Ok::<_, Box<dyn Error>>(lifecycle)
    };

    let lifecycle = start().await?;
    let id = lifecycle.connect(None).await?;
    drop(lifecycle);

    let lifecycle = start().await?;
    let status = lifecycle.status().snapshot().accounts;
    assert_eq!(status.len(), 1);
    assert_eq!(status[0].id, id);
    assert_eq!(status[0].authentication, Authentication::Authenticated);
    assert_eq!(status[0].email, "person@example.invalid");

    lifecycle.disconnect(id).await?;
    assert_eq!(google.revoke_requests().len(), 1);
    assert_eq!(google.revoke_requests()[0]["token"], REFRESH_TOKEN);
    assert!(store.read(id)?.is_none());
    let _ = std::fs::remove_dir_all(&directory);
    Ok(())
}

// ------------------------------------------------------------- live check

/// Opt-in check against a real Google development account. It opens your browser.
///
/// ```sh
/// cargo test -p hotkey-mail live_google -- --ignored --nocapture
/// ```
///
/// The client comes from `.env` or the environment (see docs/development.md).
///
/// It connects, restarts, then disconnects and removes the account, using a
/// throwaway Keychain service and a temporary database. It prints no email address.
#[tokio::test]
#[ignore = "opens a browser and needs a Google development account"]
async fn live_google_account_flow() -> TestResult {
    let provider: Arc<dyn IdentityProvider> = Arc::new(
        GoogleProvider::from_environment()
            .ok_or("set HOTKEY_GOOGLE_CLIENT_ID and HOTKEY_GOOGLE_CLIENT_SECRET")?,
    );
    let service = format!("dev.hotkey.desktop.test-live-{}", std::process::id());
    let store = Arc::new(crate::accounts::KeychainCredentialStore::new(service));
    let directory = std::env::temp_dir().join(format!("hotkey-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let start = || async {
        let persistence = Arc::new(Persistence::open(&directory).await?);
        let engine = Arc::new(hotkey_engine::Engine::new(directory.join("accounts")));
        let lifecycle = AccountLifecycle::start(
            persistence,
            Arc::clone(&engine),
            Credentials::new(Arc::clone(&store) as Arc<dyn CredentialStore>),
            Arc::clone(&provider),
            LifecycleConfig::default(),
        )
        .await?;
        Ok::<_, Box<dyn Error>>((lifecycle, engine))
    };

    let (lifecycle, engine) = start().await?;
    println!("Sign in with your development Google account in the browser…");
    let id = lifecycle.connect(None).await?;
    println!("connected account {}", id.0);
    tokio::time::timeout(Duration::from_secs(180), async {
        loop {
            if engine.sync_coverage(id).await? != hotkey_engine::SyncCoverage::NotStarted {
                let _ = engine
                    .inbox(id, hotkey_engine::PageRequest::newest(1)?)
                    .await?;
                return Ok::<_, Box<dyn Error>>(());
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    })
    .await??;
    engine.stop_sync(id).await;
    drop(lifecycle);
    drop(engine);

    let (lifecycle, _engine) = start().await?;
    let accounts = lifecycle.status().snapshot().accounts;
    println!(
        "after restart: {:?}",
        accounts
            .iter()
            .map(|a| a.authentication)
            .collect::<Vec<_>>()
    );
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].authentication, Authentication::Authenticated);

    let revocation = lifecycle.remove(id).await?;
    println!("removed; revocation: {revocation:?}");
    let _ = std::fs::remove_dir_all(&directory);
    Ok(())
}

async fn check_refreshed_google_identity(
    provider: &GoogleProvider,
    account: &crate::accounts::provider::AuthorizedAccount,
) -> TestResult {
    let refresh_token = std::str::from_utf8(account.credentials.expose())?;
    let refreshed = provider
        .http
        .refresh(zeroize::Zeroizing::new(refresh_token.to_owned()))
        .await?;
    let id_token = zeroize::Zeroizing::new(
        refreshed
            .id_token
            .ok_or("Google returned no ID token on refresh")?,
    );
    let identity = super::identity::verify_refreshed_identity(
        &id_token,
        provider.http.client_id(),
        super::unix_time()?,
    )
    .map_err(|_| "The refreshed ID token failed issuer, audience, expiry or identity checks")?;
    if identity.identity != account.identity || identity.email != account.email {
        return Err("The refreshed ID token identifies a different mailbox".into());
    }
    Ok(())
}

#[tokio::test]
async fn refreshed_id_token_identifies_the_authorized_account() -> TestResult {
    let google = FakeGoogle::start().await?;
    let browser = FakeBrowser::new(Browser::Approves, &google);
    let provider = provider(&google, &browser);
    let account = authorize(&provider, None).await?;

    let reply = |audience: &str, subject: &str| {
        let claims = json!({
            "iss": "https://accounts.google.com",
            "aud": audience,
            "sub": subject,
            "exp": 4_000_000_000_u64,
            "email": "person@example.invalid",
        });
        TokenReply::Raw(
            200,
            json!({
                "access_token": "temporary-access",
                "expires_in": 3_600,
                "id_token": id_token(&claims),
            })
            .to_string(),
        )
    };

    google.reply_to_token_requests_with(reply(CLIENT_ID, "google-subject-1"));
    check_refreshed_google_identity(&provider, &account).await?;

    google.reply_to_token_requests_with(reply("wrong-client", "google-subject-1"));
    assert!(
        check_refreshed_google_identity(&provider, &account)
            .await
            .is_err()
    );

    google.reply_to_token_requests_with(reply(CLIENT_ID, "another-subject"));
    assert!(
        check_refreshed_google_identity(&provider, &account)
            .await
            .is_err()
    );

    google.reply_to_token_requests_with(TokenReply::Raw(
        200,
        r#"{"access_token":"temporary-access","expires_in":3600}"#.into(),
    ));
    assert!(
        check_refreshed_google_identity(&provider, &account)
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
#[ignore = "opens Google consent for a dedicated development account"]
async fn live_relay_google_id_token_refresh() -> TestResult {
    let provider = GoogleProvider::from_environment()
        .ok_or("set HOTKEY_GOOGLE_CLIENT_ID and HOTKEY_GOOGLE_CLIENT_SECRET")?;
    let account = authorize(&provider, None).await?;
    let result = check_refreshed_google_identity(&provider, &account).await;
    let revocation = provider.revoke(&account.credentials).await;
    result?;
    revocation?;
    println!("Google returned a current ID token for the expected client and mailbox.");
    Ok(())
}

#[tokio::test]
async fn access_tokens_are_cached_invalidated_and_rejected_credentials_are_reported() -> TestResult
{
    use hotkey_engine::provider::ProviderError as MailError;
    use hotkey_gmail::AccessToken;

    let google = FakeGoogle::start().await?;
    google.reply_to_token_requests_with(TokenReply::Raw(
        200,
        r#"{"access_token":"temporary-access","expires_in":3600}"#.into(),
    ));
    let browser = FakeBrowser::new(Browser::Approves, &google);
    let identity = provider(&google, &browser);
    let store = Arc::new(MemoryStore::default());
    let account = AccountId(42);
    store.write(account, &Secret::new(REFRESH_TOKEN.as_bytes().to_vec()))?;
    let tokens = super::access_token::GoogleAccessToken::new(
        account,
        Credentials::new(store),
        identity.http.clone(),
    );

    assert_eq!(tokens.access_token().await?, "temporary-access");
    assert_eq!(tokens.access_token().await?, "temporary-access");
    let requests = google.token_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].get("grant_type").map(String::as_str),
        Some("refresh_token")
    );
    assert_eq!(
        requests[0].get("refresh_token").map(String::as_str),
        Some(REFRESH_TOKEN)
    );

    tokens.invalidate();
    google
        .reply_to_token_requests_with(TokenReply::Raw(400, r#"{"error":"invalid_grant"}"#.into()));
    assert_eq!(
        tokens.access_token().await,
        Err(MailError::AuthorizationRejected)
    );
    Ok(())
}

/// Read-only measurement of a fresh account download in a disposable database.
/// Tokens stay in memory, and only aggregate counts/timings are printed.
#[tokio::test]
#[ignore = "opens Google sign-in and downloads real mail for up to ten minutes"]
async fn live_google_sync_baseline() -> TestResult {
    use hotkey_engine::SyncCoverage;
    let provider: Arc<dyn IdentityProvider> = Arc::new(
        GoogleProvider::from_environment()
            .ok_or("set HOTKEY_GOOGLE_CLIENT_ID and HOTKEY_GOOGLE_CLIENT_SECRET")?,
    );
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let directory =
        std::env::temp_dir().join(format!("hotkey-sync-baseline-{}", std::process::id()));
    // Never reuse an interrupted baseline's mail or checkpoints.
    let directory = directory.join(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
            .to_string(),
    );
    let _cleanup = Cleanup(directory.clone());
    let persistence = Arc::new(Persistence::open(&directory).await?);
    let engine = Arc::new(hotkey_engine::Engine::new(directory.join("accounts")));
    let lifecycle = AccountLifecycle::start(
        persistence,
        Arc::clone(&engine),
        Credentials::new(Arc::new(MemoryStore::default())),
        provider,
        LifecycleConfig::default(),
    )
    .await?;
    println!("Sign in with your development Google account in the browser…");
    let id = lifecycle.connect(None).await?;
    let started = std::time::Instant::now();
    let result = tokio::time::timeout(Duration::from_secs(600), async {
        loop {
            let coverage = engine.sync_coverage(id).await?;
            let stored = engine.stored_message_count(id).await?;
            let metrics = engine.request_metrics(id).await;
            println!(
                "elapsed_s={} stored={} coverage={:?} metrics={:?}",
                started.elapsed().as_secs(),
                stored,
                coverage,
                metrics
            );
            if matches!(coverage, SyncCoverage::History | SyncCoverage::Complete) {
                return Ok::<_, Box<dyn Error>>(());
            }
            if lifecycle
                .status()
                .snapshot()
                .accounts
                .iter()
                .any(|account| account.sync_failed)
            {
                return Err("sync worker stopped before the initial headers completed".into());
            }
            tokio::time::sleep(Duration::from_secs(15)).await;
        }
    })
    .await;
    engine.stop_sync(id).await;
    engine.shutdown(Duration::from_secs(10)).await;
    drop(lifecycle);
    drop(engine);
    result??;
    Ok(())
}

fn identity_reply(id_token: Option<&str>) -> TokenReply {
    let mut body = json!({"access_token": "temporary-access", "expires_in": 3_600});
    if let Some(id_token) = id_token {
        body["id_token"] = json!(id_token);
    }
    TokenReply::Raw(200, body.to_string())
}

fn stored_credentials(account: AccountId) -> Result<Credentials, Box<dyn std::error::Error>> {
    let store = Arc::new(MemoryStore::default());
    store.write(account, &Secret::new(REFRESH_TOKEN.as_bytes().to_vec()))?;
    Ok(Credentials::new(store))
}

#[tokio::test]
async fn the_id_token_comes_from_the_same_refresh_as_the_access_token() -> TestResult {
    use hotkey_gmail::AccessToken;

    let google = FakeGoogle::start().await?;
    google.reply_to_token_requests_with(identity_reply(Some("identity-one")));
    let browser = FakeBrowser::new(Browser::Approves, &google);
    let identity = provider(&google, &browser);
    let account = AccountId(42);
    let tokens = super::access_token::GoogleAccessToken::new(
        account,
        stored_credentials(account)?,
        identity.http.clone(),
    );

    assert_eq!(tokens.access_token().await?, "temporary-access");
    assert_eq!(tokens.id_token().await?, "identity-one");
    assert_eq!(tokens.id_token().await?, "identity-one");
    assert_eq!(google.token_requests().len(), 1);

    tokens.invalidate();
    google.reply_to_token_requests_with(identity_reply(Some("identity-two")));
    assert_eq!(tokens.id_token().await?, "identity-two");
    assert_eq!(google.token_requests().len(), 2);
    Ok(())
}

#[tokio::test]
async fn a_refresh_without_an_id_token_fails_the_id_token_but_not_the_access_token() -> TestResult {
    use hotkey_engine::provider::ProviderError as MailError;
    use hotkey_gmail::AccessToken;

    for missing in [None, Some("")] {
        let google = FakeGoogle::start().await?;
        google.reply_to_token_requests_with(identity_reply(missing));
        let browser = FakeBrowser::new(Browser::Approves, &google);
        let identity = provider(&google, &browser);
        let account = AccountId(42);
        let tokens = super::access_token::GoogleAccessToken::new(
            account,
            stored_credentials(account)?,
            identity.http.clone(),
        );

        assert_eq!(tokens.id_token().await, Err(MailError::Failed));
        assert_eq!(tokens.access_token().await?, "temporary-access");
    }
    Ok(())
}

#[tokio::test]
async fn rejected_credentials_are_reported_for_the_id_token() -> TestResult {
    use hotkey_engine::provider::ProviderError as MailError;

    let google = FakeGoogle::start().await?;
    google
        .reply_to_token_requests_with(TokenReply::Raw(400, r#"{"error":"invalid_grant"}"#.into()));
    let browser = FakeBrowser::new(Browser::Approves, &google);
    let identity = provider(&google, &browser);
    let account = AccountId(42);
    let tokens = super::access_token::GoogleAccessToken::new(
        account,
        stored_credentials(account)?,
        identity.http.clone(),
    );

    assert_eq!(
        tokens.id_token().await,
        Err(MailError::AuthorizationRejected)
    );
    Ok(())
}

#[tokio::test]
async fn a_push_channel_needs_a_topic_and_enabled_mail_and_serves_the_id_token() -> TestResult {
    let google = FakeGoogle::start().await?;
    google.reply_to_token_requests_with(identity_reply(Some("identity-one")));
    let browser = FakeBrowser::new(Browser::Approves, &google);
    let account = AccountId(42);
    let topic = hotkey_gmail::WatchTopic::parse("projects/hotkey-test/topics/gmail-relay")
        .ok_or("a valid topic")?;

    let without_topic = provider(&google, &browser);
    assert!(
        without_topic
            .push_channel(account, stored_credentials(account)?)
            .is_none()
    );

    let mail_disabled = provider(&google, &browser).with_push_topic(topic.clone());
    assert!(
        mail_disabled
            .push_channel(account, stored_credentials(account)?)
            .is_none()
    );

    let mut enabled = provider(&google, &browser).with_push_topic(topic);
    enabled.mail_enabled = true;
    let channel = enabled
        .push_channel(account, stored_credentials(account)?)
        .ok_or("a push channel")?;
    assert_eq!(channel.id_token().await?, "identity-one");
    Ok(())
}
