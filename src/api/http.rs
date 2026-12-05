//! Shared HTTP core: TLS, auth headers, rate limiting, retry [M1.6].

use crate::api::{AuthKind, Connection, Deployment};
use crate::error::{JiredError, Result};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use reqwest::{Method, StatusCode};
use secrecy::ExposeSecret;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

#[derive(Debug, Clone, Default)]
pub struct TlsOptions {
    pub ca_path: Option<PathBuf>,
    pub insecure: bool,
}

/// Requests per second allowed before jired throttles itself.
///
/// Cloud enforces per-user limits that a 10k-issue fetch will hit; Data Center
/// instances are usually smaller machines, so they get a gentler default.
fn default_rate(deployment: Deployment) -> f64 {
    match deployment {
        Deployment::Cloud => 8.0,
        Deployment::DataCenter => 4.0,
    }
}

const MAX_RETRIES: u32 = 5;

/// Token bucket shared by all requests of one client.
struct RateLimiter {
    inner: Mutex<Bucket>,
    rate: f64,
    burst: f64,
}

struct Bucket {
    tokens: f64,
    last: Instant,
}

impl RateLimiter {
    fn new(rate: f64) -> Self {
        let burst = (rate * 2.0).max(1.0);
        Self {
            inner: Mutex::new(Bucket {
                tokens: burst,
                last: Instant::now(),
            }),
            rate,
            burst,
        }
    }

    async fn acquire(&self) {
        loop {
            let wait = {
                let mut b = self.inner.lock().await;
                let now = Instant::now();
                let elapsed = now.duration_since(b.last).as_secs_f64();
                b.last = now;
                b.tokens = (b.tokens + elapsed * self.rate).min(self.burst);
                if b.tokens >= 1.0 {
                    b.tokens -= 1.0;
                    return;
                }
                Duration::from_secs_f64((1.0 - b.tokens) / self.rate)
            };
            tokio::time::sleep(wait).await;
        }
    }
}

/// An HTML reply, and the URL the redirects finished at.
pub struct WebPage {
    pub url: String,
    pub html: String,
    /// Whether the answer handed out a new session cookie: what tells a server
    /// that keeps no session for a credential from one that does.
    pub new_session: bool,
}

/// A response taken verbatim, in whatever format the server chose to send it.
#[derive(Debug, Clone)]
pub struct Document {
    /// The `Content-Type` header, empty when the server sent none.
    pub media_type: String,
    pub bytes: Vec<u8>,
}

pub struct HttpClient {
    client: reqwest::Client,
    auth: HeaderValue,
    /// The configured server's scheme, host and port: the only place the
    /// credential is sent.
    origin: String,
    base_url: String,
    deployment: Deployment,
    limiter: Arc<RateLimiter>,
}

/// rustls needs exactly one process-wide crypto provider. jired picks `ring`
/// so the build stays pure Rust; installing it is idempotent and racing
/// installs are harmless because a second call simply loses.
pub(crate) fn install_crypto_provider() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = ring_provider().install_default();
    });
}

/// rustls 0.23.48 deprecated the `ring` provider because `ring` has no
/// post-quantum key exchange; the one that does, aws-lc-rs, is the C and cmake
/// build `Cargo.toml` keeps out. Connections still negotiate X25519 as before,
/// so the deprecation is accepted here, in one place, rather than the toolchain.
#[allow(deprecated)]
pub(crate) fn ring_provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

impl HttpClient {
    pub fn new(conn: Connection) -> Result<Self> {
        install_crypto_provider();
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        // Per request, not a client-wide default: a default goes with every
        // request whatever its host, and an attachment's URL and a form's
        // action are whatever the server's payload names.
        let auth = auth_header(&conn)
            .map_err(|e| JiredError::auth(format!("cannot build the authorization header: {e}")))?;
        let origin = reqwest::Url::parse(&conn.base_url)
            .map(|u| u.origin().ascii_serialization())
            .map_err(|e| JiredError::usage(format!("server.url `{}`: {e}", conn.base_url)))?;
        // Atlassian rejects some clients without this on POST/PUT.
        headers.insert("X-Atlassian-Token", HeaderValue::from_static("no-check"));

        let mut builder = reqwest::Client::builder()
            .default_headers(headers)
            // Only Data Center's Move wizard needs this, and it needs it twice
            // over: the session cookie carries the wizard's own state between
            // its two steps, and the XSRF cookie is half of the pair the
            // `atl_token` in the form is checked against.
            .cookie_store(true)
            .user_agent(concat!("jired/", env!("CARGO_PKG_VERSION")))
            // Per read, not per request: a total deadline covered the body too,
            // so an attachment that took longer than a minute to move could
            // never be downloaded or uploaded at all.
            .read_timeout(Duration::from_secs(60))
            .connect_timeout(Duration::from_secs(15));

        if conn.tls.insecure {
            builder = builder.danger_accept_invalid_certs(true);
        }
        if let Some(ca) = &conn.tls.ca_path {
            let pem = std::fs::read(ca).map_err(|e| {
                JiredError::usage(format!("cannot read CA bundle {}: {e}", ca.display()))
            })?;
            // A bundle may hold several certificates; add them all.
            for cert in reqwest::Certificate::from_pem_bundle(&pem).map_err(|e| {
                JiredError::usage(format!("invalid CA bundle {}: {e}", ca.display()))
            })? {
                builder = builder.add_root_certificate(cert);
            }
        }

        let client = builder
            .build()
            .map_err(|e| JiredError::network(format!("cannot create the HTTP client: {e}")))?;

        Ok(Self {
            client,
            auth,
            origin,
            base_url: conn.base_url.trim_end_matches('/').to_string(),
            deployment: conn.deployment,
            limiter: Arc::new(RateLimiter::new(default_rate(conn.deployment))),
        })
    }

    /// A request to `url`, carrying the credential only when `url` is on the
    /// configured server: same scheme, host and port. Anywhere else it goes
    /// without, so a payload naming another host, or `http://` for an
    /// `https://` server, cannot have the token sent there.
    fn request(&self, method: Method, url: &str) -> reqwest::RequestBuilder {
        let req = self.client.request(method, url);
        match reqwest::Url::parse(url) {
            Ok(u) if u.origin().is_tuple() && u.origin().ascii_serialization() == self.origin => {
                req.header(AUTHORIZATION, self.auth.clone())
            }
            _ => {
                tracing::warn!(
                    "{url} is not on {}; sending it without the credential",
                    self.base_url
                );
                req
            }
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn deployment(&self) -> Deployment {
        self.deployment
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    pub async fn get_json(&self, path: &str) -> Result<serde_json::Value> {
        self.request_json(Method::GET, path, None).await
    }

    pub async fn post_json(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value> {
        self.send_json(Method::POST, path, Some(body), Repeat::Unsafe)
            .await
    }

    /// A POST that reads, or that sets something to a state rather than adding
    /// to it — a search, a move to a sprint, a watch — so sending it twice
    /// does what sending it once does, and a lost answer can be asked again.
    pub async fn post_json_repeatable(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value> {
        self.send_json(Method::POST, path, Some(body), Repeat::Safe)
            .await
    }

    pub async fn put_json(&self, path: &str, body: serde_json::Value) -> Result<serde_json::Value> {
        self.request_json(Method::PUT, path, Some(body)).await
    }

    pub async fn delete(&self, path: &str) -> Result<()> {
        self.request_json(Method::DELETE, path, None).await?;
        Ok(())
    }

    /// Issue a request, retrying throttling and transient server failures.
    pub async fn request_json(
        &self,
        method: Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<serde_json::Value> {
        let repeat = if method == Method::POST {
            Repeat::Unsafe
        } else {
            Repeat::Safe
        };
        self.send_json(method, path, body, repeat).await
    }

    async fn send_json(
        &self,
        method: Method,
        path: &str,
        body: Option<serde_json::Value>,
        repeat: Repeat,
    ) -> Result<serde_json::Value> {
        let url = self.url(path);
        // The body at `-vv`: it can carry issue content, and a token never
        // travels in one.
        if let Some(b) = &body {
            tracing::trace!("{method} {path} body: {b}");
        }
        let resp = self
            .send_retrying(&method, path, repeat, || {
                let req = self.request(method.clone(), &url);
                match &body {
                    Some(b) => req.header(CONTENT_TYPE, "application/json").json(b),
                    None => req,
                }
            })
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let err = self.status_error(status, &method, path, resp).await;
            return Err(if should_retry_status(status) {
                repeat.unsettled(err)
            } else {
                err
            });
        }
        let html = resp
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|t| t.starts_with("text/html"));
        // 204 and empty bodies are normal for PUT/DELETE. A body that breaks
        // off is not one of them: read as empty, a search came back with no
        // issues and every issue in the project was marked deleted.
        let text = match resp.text().await {
            Ok(text) => text,
            Err(e) => {
                let err = network_error(&e, &method, path).with_detail("status", status.as_u16());
                return Err(repeat.unsettled(err));
            }
        };
        if text.trim().is_empty() {
            return Ok(serde_json::Value::Null);
        }
        // A web page where JSON was asked for is a login or single sign-on
        // page a proxy put in front of the API, not a server bug: it was
        // reported as "malformed JSON", which sent people looking at jired.
        if html || text.trim_start().starts_with('<') {
            return Err(JiredError::auth(format!(
                "{method} {path}: the server answered with a web page, not the API"
            ))
            .with_detail("status", status.as_u16())
            .with_hint(
                "a login or single sign-on page is in front of the REST API; check \
                 server.url and that the credential is accepted without a browser",
            ));
        }
        serde_json::from_str(&text)
            .map_err(|e| JiredError::generic(format!("{method} {path}: malformed JSON: {e}")))
    }

    /// Send what `build` makes until it is answered, retrying what `repeat`
    /// allows: throttling and a failing gateway for a read, only what cannot
    /// have reached Jira for a write. The answer is returned whatever its
    /// status, for the caller to read. Every path uses it: only the JSON calls
    /// did, so a download or an upload failed on the first 429.
    async fn send_retrying(
        &self,
        method: &Method,
        path: &str,
        repeat: Repeat,
        build: impl Fn() -> reqwest::RequestBuilder,
    ) -> Result<reqwest::Response> {
        let mut attempt = 0u32;
        loop {
            self.limiter.acquire().await;
            // Every request, at `-v`: the way to find out whether a call was
            // even made should not be reading the source.
            let started = Instant::now();
            tracing::debug!("{method} {path}");
            match build().send().await {
                Ok(resp) => {
                    let status = resp.status();
                    tracing::debug!(
                        "{method} {path} → {} in {}ms",
                        status.as_u16(),
                        started.elapsed().as_millis()
                    );
                    if !status.is_success()
                        && repeat.may_retry_status(status)
                        && attempt < MAX_RETRIES
                    {
                        let wait = retry_after(&resp).unwrap_or_else(|| backoff(attempt));
                        tracing::warn!(
                            "{method} {path} returned {status}; retrying in {:.1}s \
                             (attempt {}/{MAX_RETRIES})",
                            wait.as_secs_f64(),
                            attempt + 1
                        );
                        tokio::time::sleep(wait).await;
                        attempt += 1;
                        continue;
                    }
                    return Ok(resp);
                }
                Err(e) => {
                    if repeat.may_retry_error(&e) && attempt < MAX_RETRIES {
                        let wait = backoff(attempt);
                        tracing::warn!(
                            "{method} {path}: {e}; retrying in {:.1}s",
                            wait.as_secs_f64()
                        );
                        tokio::time::sleep(wait).await;
                        attempt += 1;
                        continue;
                    }
                    let err = network_error(&e, method, path);
                    return Err(if e.is_timeout() {
                        repeat.unsettled(err)
                    } else {
                        err
                    });
                }
            }
        }
    }

    /// Fetch a Jira page that is not part of the REST API.
    ///
    /// One operation needs this: re-parenting a sub-task on Data Center, which
    /// Jira exposes only as the web action behind the Move dialog. The reply is
    /// HTML, so `Accept` has to say so — the client-wide default asks for JSON,
    /// and Jira honours it by answering some web actions with a JSON error
    /// instead of the form the caller came for.
    pub async fn get_page(&self, path: &str) -> Result<WebPage> {
        self.limiter.acquire().await;
        let url = self.url(path);
        tracing::debug!("GET {path}");
        let resp = self
            .request(Method::GET, &url)
            .header(ACCEPT, "text/html,application/xhtml+xml")
            .send()
            .await
            .map_err(|e| network_error(&e, &Method::GET, path))?;
        self.page(Method::GET, path, resp).await
    }

    /// Submit an HTML form, following Jira's redirect to the next step.
    ///
    /// `action` is whatever the form itself declared, which is a path far more
    /// often than a URL; both are accepted so the caller can pass it through
    /// unread.
    pub async fn post_form(&self, action: &str, fields: &[(String, String)]) -> Result<WebPage> {
        self.limiter.acquire().await;
        let url = if action.starts_with("http://") || action.starts_with("https://") {
            action.to_string()
        } else {
            self.url(action)
        };
        // A form is the page's to aim, and the page is the server's: one that
        // posts somewhere else is not followed, credential or not.
        let same_origin = reqwest::Url::parse(&url).is_ok_and(|u| {
            u.origin().is_tuple() && u.origin().ascii_serialization() == self.origin
        });
        if !same_origin {
            return Err(JiredError::unsupported_server(format!(
                "a form on {} posts to {url}, which is not this server",
                self.base_url
            ))
            .with_detail("action", action.to_string()));
        }
        tracing::debug!("POST {action} ({} field(s))", fields.len());
        // The values can name an issue and its new parent, which is content;
        // the same rule the JSON bodies follow puts them at `-vv`.
        tracing::trace!("POST {action} form: {fields:?}");
        let resp = self
            .request(Method::POST, &url)
            .header(ACCEPT, "text/html,application/xhtml+xml")
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(form_encode(fields))
            .send()
            .await
            .map_err(|e| network_error(&e, &Method::POST, action))?;
        self.page(Method::POST, action, resp).await
    }

    async fn page(&self, method: Method, path: &str, resp: reqwest::Response) -> Result<WebPage> {
        let status = resp.status();
        // Where the redirects stopped, which is how the wizard says which step
        // it is on — and, at the end, that it has left the wizard entirely.
        let url = resp.url().to_string();
        tracing::debug!("{method} {path} → {} at {url}", status.as_u16());
        if !status.is_success() {
            return Err(self.status_error(status, &method, path, resp).await);
        }
        let new_session = resp
            .headers()
            .get_all(reqwest::header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .any(|v| {
                v.trim_start()
                    .to_ascii_uppercase()
                    .starts_with("JSESSIONID=")
            });
        Ok(WebPage {
            url,
            html: resp.text().await.unwrap_or_default(),
            new_session,
        })
    }

    /// GET a document that is not JSON, asking for it in the caller's terms.
    ///
    /// `None` means the server answered 404: a REST module a given Jira version
    /// does not mount still answers for itself, and "there is nothing here" is
    /// that answer rather than a failure worth reporting. No retry loop — this
    /// is a one-shot fetch, not part of a sync that has to survive a flaky link.
    pub async fn get_document(&self, path: &str, accept: &str) -> Result<Option<Document>> {
        let url = self.url(path);
        // A per-request `Accept` wins over the client's default: reqwest fills
        // in default headers only where the request left the key vacant.
        let resp = self
            .send_retrying(&Method::GET, path, Repeat::Safe, || {
                self.request(Method::GET, &url).header(ACCEPT, accept)
            })
            .await?;
        let status = resp.status();
        if status == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(self.status_error(status, &Method::GET, path, resp).await);
        }
        let media_type = resp
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string();
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| network_error(&e, &Method::GET, path))?
            .to_vec();
        Ok(Some(Document { media_type, bytes }))
    }

    pub async fn get_bytes(&self, url: &str) -> Result<Vec<u8>> {
        let resp = self
            .send_retrying(&Method::GET, url, Repeat::Safe, || {
                self.request(Method::GET, url)
            })
            .await?;
        let status = resp.status();
        if !status.is_success() {
            return Err(self.status_error(status, &Method::GET, url, resp).await);
        }
        Ok(resp
            .bytes()
            .await
            .map_err(|e| network_error(&e, &Method::GET, url))?
            .to_vec())
    }

    /// Multipart upload used by the attachment endpoints.
    pub async fn post_multipart(
        &self,
        path: &str,
        filename: &str,
        bytes: Vec<u8>,
    ) -> Result<serde_json::Value> {
        let mime = mime_guess::from_path(filename)
            .first_or_octet_stream()
            .to_string();
        // Checked once, here, so building the form for each try cannot fail.
        reqwest::multipart::Part::bytes(Vec::new())
            .mime_str(&mime)
            .map_err(|e| JiredError::generic(format!("invalid MIME type for {filename}: {e}")))?;
        let url = self.url(path);
        // An upload adds an attachment, so it goes again only when Jira cannot
        // have taken it; the form is built anew for each try.
        let resp = self
            .send_retrying(&Method::POST, path, Repeat::Unsafe, || {
                let part = reqwest::multipart::Part::bytes(bytes.clone())
                    .file_name(filename.to_string())
                    .mime_str(&mime)
                    .expect("checked above");
                let form = reqwest::multipart::Form::new().part("file", part);
                self.request(Method::POST, &url).multipart(form)
            })
            .await?;
        let status = resp.status();
        if !status.is_success() {
            return Err(self.status_error(status, &Method::POST, path, resp).await);
        }
        let text = resp.text().await.unwrap_or_default();
        if text.trim().is_empty() {
            return Ok(serde_json::Value::Null);
        }
        Ok(serde_json::from_str(&text)?)
    }

    async fn status_error(
        &self,
        status: StatusCode,
        method: &Method,
        path: &str,
        resp: reqwest::Response,
    ) -> JiredError {
        // Where the redirects ended, when that is not the configured site.
        let moved_to = reqwest::Url::parse(&self.base_url)
            .ok()
            .filter(|base| base.origin() != resp.url().origin())
            .map(|_| resp.url().origin().ascii_serialization());
        let body = resp.text().await.unwrap_or_default();
        let detail = extract_error_messages(&body);

        // The REST path is jired's business, not the user's. What they need is
        // what jired was trying to do and what the server said back; the path
        // stays in `details`, which `-v` prints.
        let subject = describe_target(path);
        let message = match (&subject, &detail) {
            (Some(s), Some(d)) => format!("{s}: {d} (HTTP {})", status.as_u16()),
            (Some(s), None) => format!("{s}: the server refused with HTTP {}", status.as_u16()),
            (None, Some(d)) => format!("{d} (HTTP {})", status.as_u16()),
            (None, None) => format!("the server refused with HTTP {}", status.as_u16()),
        };

        let err = match status {
            // Redirected to another origin — `http://` on to `https://`, most
            // often — the request arrived without its credential, which the
            // client drops crossing sites. The 401 is about the URL, and
            // blaming the token sent people to mint a new one that fared no
            // better.
            StatusCode::UNAUTHORIZED if moved_to.is_some() => {
                let to = moved_to.expect("checked");
                JiredError::auth(format!(
                    "{message}: the server sent the request on to {to}, and the credential \
                     does not follow a redirect to another site"
                ))
                .with_detail("redirected_to", to.clone())
                .with_hint(format!("use that URL: `jired init --force --url {to}`"))
            }
            StatusCode::UNAUTHORIZED => JiredError::auth(message)
                .with_hint("the credential was rejected — run `jired init --force`"),
            StatusCode::FORBIDDEN => JiredError::auth(message)
                .with_hint("the account lacks permission for this operation"),
            // A 404 on a probe endpoint means the URL is not a Jira, which is a
            // very different problem from an issue that does not exist.
            StatusCode::NOT_FOUND if is_probe_path(path) => JiredError::usage(format!(
                "no Jira REST API at this URL (HTTP {})",
                status.as_u16()
            ))
            .with_hint(
                "check server.url — it should be the site root, e.g. https://acme.atlassian.net",
            ),
            // The user typed the key; a key that does not resolve is their input.
            StatusCode::NOT_FOUND if path.contains("/issue/") => JiredError::usage(message)
                .with_hint("the issue may not exist, or the account cannot see it"),
            StatusCode::NOT_FOUND => JiredError::usage(message)
                .with_hint("it may not exist, or the account cannot see it"),
            // What a caller acts on: wait and go again, not report a bug.
            StatusCode::TOO_MANY_REQUESTS => JiredError::network(message)
                .with_hint("Jira is limiting requests; wait a minute and run it again"),
            StatusCode::CONFLICT => JiredError::conflict(message)
                .with_hint("the server holds something that conflicts; `jired pull` and look"),
            s if s.is_server_error() => JiredError::network(message)
                .with_hint("the server failed, not jired — retrying later usually works"),
            _ => JiredError::generic(message),
        };
        err.with_detail("status", status.as_u16())
            .with_detail("method", method.to_string())
            .with_detail("path", path.to_string())
    }
}

/// Endpoints jired calls to check the server itself rather than an issue.
fn is_probe_path(path: &str) -> bool {
    path.contains("serverInfo") || path.ends_with("/myself")
}

/// Name what a REST path was acting on, in the user's vocabulary.
fn describe_target(path: &str) -> Option<String> {
    let rest = path.split("/issue/").nth(1)?;
    let key = rest.split('/').next()?;
    if key.is_empty() {
        return None;
    }
    let what = if rest.contains("/comment") {
        "comment on "
    } else if rest.contains("/attachments") {
        "attachment on "
    } else if rest.contains("/transitions") {
        "transition of "
    } else if rest.contains("/assignee") {
        "assignee of "
    } else {
        ""
    };
    Some(format!("{what}{key}"))
}

fn auth_header(
    conn: &Connection,
) -> std::result::Result<HeaderValue, reqwest::header::InvalidHeaderValue> {
    let token = conn.token.expose_secret();
    let mut value = match conn.auth_kind {
        // Cloud API tokens authenticate as basic auth with the account email.
        // The strings the header is built from hold the token too, and are
        // wiped when dropped rather than left in freed memory.
        AuthKind::ApiToken | AuthKind::Basic => {
            let user = conn.identity.clone().unwrap_or_default();
            let pair = zeroize::Zeroizing::new(format!("{user}:{token}"));
            let encoded = zeroize::Zeroizing::new(b64(&pair));
            let header = zeroize::Zeroizing::new(format!("Basic {}", encoded.as_str()));
            HeaderValue::from_str(&header)?
        }
        AuthKind::Pat | AuthKind::OAuth2 => {
            HeaderValue::from_str(&zeroize::Zeroizing::new(format!("Bearer {token}")))?
        }
        AuthKind::Cookie => HeaderValue::from_str(token)?,
    };
    // Marking the header sensitive keeps it out of reqwest's own debug output.
    value.set_sensitive(true);
    Ok(value)
}

fn b64(s: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// `application/x-www-form-urlencoded`, as a browser would send it.
///
/// A space is `+` and everything outside the unreserved set is escaped: an
/// XSRF token carries `|`, and a summary carried in a hidden field can carry
/// anything at all.
fn form_encode(fields: &[(String, String)]) -> String {
    fields
        .iter()
        .map(|(k, v)| {
            format!(
                "{}={}",
                urlencoding::encode(k).replace("%20", "+"),
                urlencoding::encode(v).replace("%20", "+")
            )
        })
        .collect::<Vec<_>>()
        .join("&")
}

/// Whether a request may be sent again when its answer is lost.
///
/// A POST that creates something — an issue, a comment, a worklog — may
/// already have been carried out when it times out or a proxy answers 502:
/// sending it again made a second issue, booked the time twice. Such a
/// request is retried only when the server cannot have acted on it: the
/// connection never opened, or Jira answered 429 before doing anything.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Repeat {
    Safe,
    Unsafe,
}

impl Repeat {
    fn may_retry_status(self, status: StatusCode) -> bool {
        match self {
            Repeat::Safe => should_retry_status(status),
            Repeat::Unsafe => status == StatusCode::TOO_MANY_REQUESTS,
        }
    }

    fn may_retry_error(self, e: &reqwest::Error) -> bool {
        e.is_connect() || (self == Repeat::Safe && e.is_timeout())
    }

    /// The error for a failure that leaves it open whether the server acted.
    fn unsettled(self, err: JiredError) -> JiredError {
        match self {
            Repeat::Safe => err,
            Repeat::Unsafe => err
                .with_hint(
                    "the server may have done it anyway: check the issue (`jired pull`) \
                     before trying again, or it may happen twice",
                )
                .with_detail("outcome", "unknown"),
        }
    }
}

fn should_retry_status(status: StatusCode) -> bool {
    status == StatusCode::TOO_MANY_REQUESTS || matches!(status.as_u16(), 502..=504)
}

fn retry_after(resp: &reqwest::Response) -> Option<Duration> {
    let value = resp.headers().get("retry-after")?.to_str().ok()?;
    value
        .trim()
        .parse::<u64>()
        .ok()
        .map(Duration::from_secs)
        // Cap so a hostile or misconfigured header cannot hang a command.
        .map(|d| d.min(Duration::from_secs(120)))
}

fn backoff(attempt: u32) -> Duration {
    let base = 2f64.powi(attempt as i32).min(30.0);
    // Jitter keeps clients that failed together from retrying together, which
    // a fixed function of the attempt number cannot do.
    let jitter = rand::random::<f64>() * 0.5;
    Duration::from_secs_f64(base * (1.0 + jitter))
}

fn network_error(e: &reqwest::Error, method: &Method, path: &str) -> JiredError {
    let kind = if e.is_timeout() {
        "the server did not answer in time"
    } else if e.is_connect() {
        "cannot reach the server"
    } else {
        "the request failed"
    };
    // `reqwest`'s Display is a chain ending in the part that actually explains
    // it; the whole chain repeats the URL and the layer names for no gain.
    let cause = innermost_cause(e);
    let text = format!("{e}").to_lowercase();
    let hint = if text.contains("certificate") || text.contains("tls") || text.contains("ssl") {
        "for a self-signed Data Center instance pass --ca-cert <bundle.pem>, \
         or --insecure to skip verification"
    } else if text.contains("dns") || text.contains("resolve") {
        "the hostname did not resolve — check server.url, and any VPN or proxy you need"
    } else if e.is_timeout() {
        "check your network and any HTTPS_PROXY setting; `jired doctor` verifies connectivity"
    } else {
        "check server.url and your network; `jired doctor` verifies connectivity"
    };
    JiredError::network(format!("{kind}: {cause}"))
        .with_hint(hint)
        .with_detail("method", method.to_string())
        .with_detail("path", path.to_string())
        .with_detail("cause", e.to_string())
}

/// The last link in an error's source chain: the part that says what went wrong.
fn innermost_cause(e: &dyn std::error::Error) -> String {
    let mut current: &dyn std::error::Error = e;
    while let Some(next) = current.source() {
        current = next;
    }
    current.to_string()
}

/// Jira reports problems in `errorMessages` and `errors`; surface both.
fn extract_error_messages(body: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let mut parts = Vec::new();
    if let Some(arr) = v.get("errorMessages").and_then(|m| m.as_array()) {
        parts.extend(arr.iter().filter_map(|m| m.as_str().map(str::to_string)));
    }
    if let Some(obj) = v.get("errors").and_then(|m| m.as_object()) {
        parts.extend(
            obj.iter()
                .map(|(k, v)| format!("{k}: {}", v.as_str().unwrap_or(""))),
        );
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_reference_vectors() {
        assert_eq!(b64(""), "");
        assert_eq!(b64("f"), "Zg==");
        assert_eq!(b64("fo"), "Zm8=");
        assert_eq!(b64("foo"), "Zm9v");
        assert_eq!(b64("foob"), "Zm9vYg==");
        assert_eq!(b64("fooba"), "Zm9vYmE=");
        assert_eq!(b64("foobar"), "Zm9vYmFy");
        assert_eq!(b64("a@b.c:tok"), "YUBiLmM6dG9r");
    }

    /// The credential lives in a header; if that header were ever formatted
    /// into a log or an error, the token would travel with it.
    #[test]
    fn the_authorization_header_never_formats_its_value() {
        use secrecy::SecretString;

        let conn = Connection {
            base_url: "https://fixture.invalid".into(),
            deployment: Deployment::Cloud,
            auth_kind: AuthKind::ApiToken,
            identity: Some("a@b.c".into()),
            token: SecretString::from("leak-canary".to_string()),
            tls: TlsOptions::default(),
        };
        let header = auth_header(&conn).unwrap();
        assert!(header.is_sensitive());
        assert!(
            !format!("{header:?}").contains("leak-canary"),
            "the header debug output exposed the credential"
        );

        // The encoded form does contain it, which is exactly why the header is
        // marked sensitive rather than merely being handled carefully.
        assert!(String::from_utf8_lossy(header.as_bytes()).starts_with("Basic "));
    }

    #[test]
    fn a_bearer_token_is_used_for_personal_access_tokens() {
        use secrecy::SecretString;

        let conn = Connection {
            base_url: "https://jira.corp.example".into(),
            deployment: Deployment::DataCenter,
            auth_kind: AuthKind::Pat,
            identity: None,
            token: SecretString::from("pat-value".to_string()),
            tls: TlsOptions::default(),
        };
        let header = auth_header(&conn).unwrap();
        assert_eq!(
            String::from_utf8_lossy(header.as_bytes()),
            "Bearer pat-value"
        );
        assert!(header.is_sensitive());
    }

    #[test]
    fn only_throttling_and_gateway_failures_are_retried() {
        assert!(should_retry_status(StatusCode::TOO_MANY_REQUESTS));
        assert!(should_retry_status(StatusCode::BAD_GATEWAY));
        assert!(should_retry_status(StatusCode::SERVICE_UNAVAILABLE));
        assert!(!should_retry_status(StatusCode::UNAUTHORIZED));
        assert!(!should_retry_status(StatusCode::NOT_FOUND));
        // A 500 usually means a bad payload; retrying just repeats the mistake.
        assert!(!should_retry_status(StatusCode::INTERNAL_SERVER_ERROR));
    }

    #[test]
    fn backoff_grows_and_stays_bounded() {
        let waits: Vec<f64> = (0..6).map(|a| backoff(a).as_secs_f64()).collect();
        assert!(waits[0] < waits[3]);
        assert!(waits.iter().all(|w| *w <= 45.0), "{waits:?}");
    }

    #[test]
    fn jira_error_bodies_are_summarized() {
        let body = r#"{"errorMessages":["Issue does not exist"],"errors":{}}"#;
        assert_eq!(
            extract_error_messages(body).as_deref(),
            Some("Issue does not exist")
        );
        let body = r#"{"errorMessages":[],"errors":{"summary":"is required"}}"#;
        assert_eq!(
            extract_error_messages(body).as_deref(),
            Some("summary: is required")
        );
        assert!(extract_error_messages("not json").is_none());
    }

    #[tokio::test]
    async fn rate_limiter_throttles_beyond_the_burst() {
        let limiter = RateLimiter::new(10.0);
        let start = Instant::now();
        // burst is 2x rate, so the 25th request must have waited.
        for _ in 0..25 {
            limiter.acquire().await;
        }
        assert!(
            start.elapsed() >= Duration::from_millis(300),
            "expected throttling, took {:?}",
            start.elapsed()
        );
    }

    use crate::api::loopback::{self, Reply, TOKEN};

    /// A server that answers every request with `reply` as written.
    fn replying(reply: &'static str) -> (String, loopback::Seen) {
        loopback::serve(move |_| Reply::Raw(reply.to_string()))
    }

    fn client(url: &str) -> HttpClient {
        loopback::client(url, Deployment::DataCenter)
    }

    const BAD_GATEWAY: &str = "HTTP/1.1 502 Bad Gateway\r\nRetry-After: 0\r\n\
                               Content-Length: 0\r\nConnection: close\r\n\r\n";

    /// A proxy's 502 does not say whether Jira made the comment behind it, so
    /// a POST that adds something is sent once and the error says the outcome
    /// is unknown; sending it again posted the comment twice.
    #[tokio::test]
    async fn a_post_that_adds_something_is_not_sent_twice() {
        let (url, seen) = replying(BAD_GATEWAY);
        let err = client(&url)
            .post_json(
                "/rest/api/2/issue/A-1/comment",
                serde_json::json!({"body": "x"}),
            )
            .await
            .unwrap_err();
        assert_eq!(seen.lock().unwrap().len(), 1);
        assert_eq!(err.to_json()["details"]["outcome"], "unknown", "{err:?}");
    }

    /// Asking again is harmless for a read, so a GET, and a POST that only
    /// searches, still ride out a proxy's 502.
    #[tokio::test]
    async fn a_read_is_retried_through_a_bad_gateway() {
        let (url, seen) = replying(BAD_GATEWAY);
        let http = client(&url);
        assert!(http.get_json("/rest/api/2/myself").await.is_err());
        assert_eq!(seen.lock().unwrap().len(), 1 + MAX_RETRIES as usize);

        assert!(http
            .post_json_repeatable("/rest/api/2/search", serde_json::json!({}))
            .await
            .is_err());
        assert_eq!(seen.lock().unwrap().len(), 2 * (1 + MAX_RETRIES as usize));
    }

    /// A POST answered 429 was refused before Jira did anything with it.
    #[tokio::test]
    async fn a_post_refused_for_throttling_is_sent_again() {
        let (url, seen) = replying(
            "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\n\
             Content-Length: 0\r\nConnection: close\r\n\r\n",
        );
        assert!(client(&url)
            .post_json("/rest/api/2/issue", serde_json::json!({}))
            .await
            .is_err());
        assert_eq!(seen.lock().unwrap().len(), 1 + MAX_RETRIES as usize);
    }

    /// A 200 whose body breaks off is a failure, not an empty answer.
    #[tokio::test]
    async fn a_body_that_breaks_off_is_an_error() {
        let (url, _) = replying(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
             Content-Length: 500\r\nConnection: close\r\n\r\n{\"issues\": [",
        );
        let err = client(&url)
            .post_json_repeatable("/rest/api/2/search", serde_json::json!({}))
            .await
            .unwrap_err();
        assert_eq!(err.to_json()["kind"], "network", "{err:?}");
    }

    /// An attachment URL is whatever the issue payload names; the token goes
    /// only to the configured server, not to another host or port.
    #[tokio::test]
    async fn the_credential_goes_only_to_the_configured_server() {
        let ok = || Reply::With(200, vec![], String::new());
        let (home, home_seen) = loopback::serve(move |_| ok());
        let (elsewhere, elsewhere_seen) = loopback::serve(move |_| ok());
        let http = client(&home);
        http.get_bytes(&format!("{home}/secure/attachment/1/a.txt"))
            .await
            .unwrap();
        http.get_bytes(&format!("{elsewhere}/secure/attachment/1/a.txt"))
            .await
            .unwrap();
        let auth = |seen: &loopback::Seen| {
            seen.lock()
                .unwrap()
                .iter()
                .map(|r| r.header("authorization").map(str::to_string))
                .collect::<Vec<_>>()
        };
        assert_eq!(auth(&home_seen), [Some(format!("Bearer {TOKEN}"))]);
        assert_eq!(auth(&elsewhere_seen), [None]);
    }

    /// What a caller acts on is the kind: a refused credential is `auth` and
    /// exit 3, an issue that is not there is the user's input, a server that
    /// failed is `network`; and Jira's own words reach the message.
    #[tokio::test]
    async fn a_status_becomes_the_kind_a_caller_acts_on() {
        let (url, _) = loopback::serve(|r| {
            let status = r
                .path
                .rsplit('/')
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(500);
            Reply::Json(
                status,
                serde_json::json!({"errorMessages": ["said the server"], "errors": {}}),
            )
        });
        let http = client(&url);
        for (status, kind) in [
            (401, "auth"),
            (403, "auth"),
            (404, "usage"),
            (500, "network"),
            (400, "generic"),
        ] {
            let err = http
                .get_json(&format!("/rest/api/2/issue/A-1/x/{status}"))
                .await
                .unwrap_err();
            let json = err.to_json();
            assert_eq!(json["kind"], kind, "{status}: {json}");
            assert_eq!(json["details"]["status"], status, "{json}");
            assert!(
                err.message.contains("said the server"),
                "{status}: {}",
                err.message
            );
        }
    }

    /// Throttling that outlasts the retries is `network`, a conflict is
    /// `conflict`, a missing sprint is not called a missing issue, and a login
    /// page where JSON was asked for is `auth`, not "malformed JSON".
    #[tokio::test]
    async fn what_a_caller_acts_on_is_the_kind() {
        let (url, _) = loopback::serve(|r| {
            let json = vec![
                "Content-Type: application/json".to_string(),
                "Retry-After: 0".into(),
            ];
            match r.path.as_str() {
                "/throttled" => Reply::With(429, json, "{}".into()),
                "/conflict" => Reply::With(409, json, "{}".into()),
                "/rest/agile/1.0/sprint/9" => Reply::With(404, json, "{}".into()),
                _ => Reply::With(
                    200,
                    vec!["Content-Type: text/html".into()],
                    "<html><body>Log in</body></html>".into(),
                ),
            }
        });
        let http = client(&url);
        let kind = |e: JiredError| e.to_json();
        let e = kind(http.get_json("/throttled").await.unwrap_err());
        assert_eq!(e["kind"], "network", "{e}");
        let e = kind(http.get_json("/conflict").await.unwrap_err());
        assert_eq!(e["kind"], "conflict", "{e}");
        let e = kind(http.get_json("/rest/agile/1.0/sprint/9").await.unwrap_err());
        assert!(!e["hint"].as_str().unwrap_or("").contains("issue"), "{e}");
        let e = kind(http.get_json("/rest/api/2/myself").await.unwrap_err());
        assert_eq!(e["kind"], "auth", "{e}");
    }

    /// A download rides out throttling as a JSON read does.
    #[tokio::test]
    async fn a_download_is_retried_through_throttling() {
        let (url, seen) = loopback::serve(|r| {
            if r.path.ends_with("first") {
                Reply::With(429, vec!["Retry-After: 0".into()], String::new())
            } else {
                Reply::With(200, vec![], "body".into())
            }
        });
        let http = client(&url);
        assert!(http.get_bytes(&format!("{url}/a/first")).await.is_err());
        assert_eq!(seen.lock().unwrap().len(), 1 + MAX_RETRIES as usize);
        assert_eq!(
            http.get_bytes(&format!("{url}/a/b")).await.unwrap(),
            b"body"
        );
    }

    /// An upload goes as multipart with the header Jira wants before it
    /// accepts one, and the credential with it.
    #[tokio::test]
    async fn an_upload_is_multipart_with_the_token_check_header() {
        let (url, seen) = loopback::serve(|_| Reply::Json(200, serde_json::json!([{"id": "1"}])));
        client(&url)
            .post_multipart(
                "/rest/api/2/issue/A-1/attachments",
                "a.txt",
                b"hello".to_vec(),
            )
            .await
            .unwrap();
        let seen = seen.lock().unwrap();
        let r = &seen[0];
        assert_eq!(r.method, "POST");
        assert!(r
            .header("content-type")
            .unwrap_or("")
            .starts_with("multipart/form-data"));
        assert_eq!(r.header("x-atlassian-token"), Some("no-check"));
        assert_eq!(
            r.header("authorization"),
            Some(format!("Bearer {TOKEN}").as_str())
        );
        assert!(String::from_utf8_lossy(&r.body).contains("hello"));
    }

    /// The token never reaches the log, at the level that logs request bodies.
    ///
    /// The subscriber is the process's own rather than this thread's: tracing
    /// decides once per call site whether anyone listens, and with tests on
    /// other threads reaching the same call sites unsubscribed, a thread-local
    /// one was told no now and then and saw nothing.
    #[tokio::test]
    async fn the_trace_log_holds_no_token() {
        #[derive(Clone, Default)]
        struct Buf(Arc<std::sync::Mutex<Vec<u8>>>);
        impl std::io::Write for Buf {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        static LOG: std::sync::OnceLock<Buf> = std::sync::OnceLock::new();
        let buf = LOG.get_or_init(|| {
            let buf = Buf::default();
            let sink = buf.clone();
            let subscriber = tracing_subscriber::fmt()
                .with_max_level(tracing::Level::TRACE)
                .with_writer(move || sink.clone())
                .finish();
            tracing::subscriber::set_global_default(subscriber).expect("no other subscriber");
            buf
        });

        let (url, _) = loopback::serve(|_| Reply::Json(401, serde_json::json!({})));
        let http = client(&url);
        let _ = http
            .post_json(
                "/rest/api/2/issue/TRACE-1",
                serde_json::json!({"fields": {}}),
            )
            .await;
        let _ = http.get_json("/rest/api/2/myself").await;
        let log = String::from_utf8_lossy(&buf.0.lock().unwrap()).into_owned();
        assert!(
            log.contains("/rest/api/2/issue/TRACE-1"),
            "nothing was logged:\n{log}"
        );
        assert!(!log.contains(TOKEN), "{log}");
    }
}
