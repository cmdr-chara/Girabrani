//! Desktop OAuth for read-only YouTube access.
//! https://developers.google.com/identity/protocols/oauth2/native-app
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::time::{Duration, Instant};
use url::{Url, form_urlencoded};
use zeroize::Zeroizing;

const CLIENT_ID: &str = "GIRABRANI_YOUTUBE_CLIENT_ID";
const SCOPE: &str = "https://www.googleapis.com/auth/youtube.readonly";

fn setting(name: &str) -> Option<String> {
    let value = std::env::var(name).ok()?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

pub fn configured() -> bool {
    setting(CLIENT_ID).is_some()
}

struct Client {
    id: String,
    secret: Option<Zeroizing<String>>,
}

fn desktop_client(bytes: &[u8]) -> Option<Client> {
    let mut config: Value = serde_json::from_slice(bytes).ok()?;
    let installed = config.get_mut("installed")?.as_object_mut()?;
    let id = installed.get("client_id")?.as_str()?.trim();
    let prefix = id.strip_suffix(".apps.googleusercontent.com")?;
    if prefix.is_empty()
        || !prefix
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        return None;
    }
    let id = id.to_owned();
    let secret = match installed.remove("client_secret") {
        Some(Value::String(value)) if !value.is_empty() => Some(Zeroizing::new(value)),
        None => None,
        _ => return None,
    };
    Some(Client { id, secret })
}

fn client(path: Option<&std::path::Path>) -> Option<Client> {
    let Some(path) = path else {
        return Some(Client {
            id: setting(CLIENT_ID)?,
            secret: setting("GIRABRANI_YOUTUBE_CLIENT_SECRET").map(Zeroizing::new),
        });
    };
    let file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Zeroizing::new(Vec::new());
    file.take(65537).read_to_end(&mut bytes).ok()?;
    if bytes.len() > 65536 {
        return None;
    }
    desktop_client(&bytes)
}

/// Only take credentials from the file. The OAuth endpoints and redirect are set here.
pub fn authorize(
    path: Option<&std::path::Path>,
    open: impl FnOnce(String),
    active: &impl Fn() -> bool,
) -> Option<String> {
    let Client { id: client, secret } = client(path)?;
    let state = nonce()?;
    let verifier = nonce()?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    listener.set_nonblocking(true).ok()?;
    let host = listener.local_addr().ok()?.to_string();
    let redirect = format!("http://{host}/");
    open(authorization_url(&client, &redirect, &state, &verifier)?.into());
    let code = wait_for_code(listener, &host, &state, active)?;
    if !active() {
        return None;
    }
    exchange(
        &client,
        secret.as_ref().map(|s| s.as_str()),
        &redirect,
        &verifier,
        &code,
    )
}

fn nonce() -> Option<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).ok()?;
    Some(URL_SAFE_NO_PAD.encode(bytes))
}

fn authorization_url(client: &str, redirect: &str, state: &str, verifier: &str) -> Option<Url> {
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut url = Url::parse("https://accounts.google.com/o/oauth2/v2/auth").ok()?;
    url.query_pairs_mut().extend_pairs([
        ("client_id", client),
        ("redirect_uri", redirect),
        ("response_type", "code"),
        ("scope", SCOPE),
        ("state", state),
        ("code_challenge_method", "S256"),
        ("code_challenge", &challenge),
    ]);
    Some(url)
}

enum Callback {
    Code(String),
    Denied,
}

// Ignore unrelated requests, including browser preconnects and favicon requests.
fn wait_for_code(
    listener: TcpListener,
    host: &str,
    state: &str,
    active: &impl Fn() -> bool,
) -> Option<String> {
    let deadline = Instant::now() + Duration::from_secs(180);
    while active() && Instant::now() < deadline {
        let mut stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            Err(_) => return None,
        };
        let until = deadline.min(Instant::now() + Duration::from_secs(2));
        let result = read_callback(&mut stream, host, state, until);
        let status = if result.is_some() {
            "200 OK"
        } else {
            "400 Bad Request"
        };
        if stream
            .set_write_timeout(Some(Duration::from_millis(250)))
            .is_ok()
        {
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nConnection: close\r\nCache-Control: no-store\r\n\
                 Referrer-Policy: no-referrer\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n\
                 You can close this tab and return to Girabrani."
            );
        }
        match result {
            Some(Callback::Code(code)) => return Some(code),
            Some(Callback::Denied) => return None,
            None => continue,
        }
    }
    None
}

fn read_callback(
    stream: &mut TcpStream,
    host: &str,
    state: &str,
    until: Instant,
) -> Option<Callback> {
    stream.set_nonblocking(false).ok()?;
    let mut buffer = [0; 16384];
    let mut used = 0;
    while used < buffer.len() {
        let remaining = until.checked_duration_since(Instant::now())?;
        stream.set_read_timeout(Some(remaining)).ok()?;
        let count = stream.read(&mut buffer[used..]).ok()?;
        if count == 0 {
            return None;
        }
        used += count;
        if buffer[..used].ends_with(b"\r\n\r\n") {
            return parse_callback(&buffer[..used], host, state);
        }
    }
    None
}

fn parse_callback(bytes: &[u8], host: &str, expected_state: &str) -> Option<Callback> {
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut request = httparse::Request::new(&mut headers);
    if !request.parse(bytes).ok()?.is_complete() || request.method != Some("GET") {
        return None;
    }
    let mut hosts = request
        .headers
        .iter()
        .filter(|h| h.name.eq_ignore_ascii_case("host"));
    if hosts.next()?.value != host.as_bytes() || hosts.next().is_some() {
        return None;
    }
    let query = request.path?.strip_prefix("/?")?;
    let mut state = None;
    let mut result = None;
    for (key, value) in form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "state" if state.is_none() => state = Some(value),
            "code" if result.is_none() && !value.trim().is_empty() => {
                result = Some(Callback::Code(value.into_owned()));
            }
            "error" if result.is_none() => result = Some(Callback::Denied),
            "state" | "code" | "error" => return None,
            _ => {}
        }
    }
    if state.as_deref() != Some(expected_state) {
        return None;
    }
    result
}

fn exchange(
    client: &str,
    secret: Option<&str>,
    redirect: &str,
    verifier: &str,
    code: &str,
) -> Option<String> {
    let mut form = vec![
        ("client_id", client),
        ("redirect_uri", redirect),
        ("code_verifier", verifier),
        ("code", code),
        ("grant_type", "authorization_code"),
    ];
    if let Some(secret) = secret {
        form.push(("client_secret", secret));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    let mut response = agent
        .post("https://oauth2.googleapis.com/token")
        .send_form(form)
        .ok()?;
    if response.status() != 200 {
        return None;
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_vec()
        .ok()?;
    access_token(&bytes)
}

fn access_token(bytes: &[u8]) -> Option<String> {
    let body: Value = serde_json::from_slice(bytes).ok()?;
    if !body
        .get("token_type")?
        .as_str()?
        .eq_ignore_ascii_case("Bearer")
        || body.get("scope").is_some_and(|scope| scope != SCOPE)
    {
        return None;
    }
    let token = body.get("access_token")?.as_str()?;
    if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    Some(token.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_installed_google_clients() {
        let client = desktop_client(br#"{"installed":{"client_id":"123-abc.apps.googleusercontent.com","client_secret":"sample"}}"#).unwrap();
        assert_eq!(client.id, "123-abc.apps.googleusercontent.com");
        assert!(client.secret.is_some());
        assert!(
            desktop_client(br#"{"web":{"client_id":"123-abc.apps.googleusercontent.com"}}"#)
                .is_none()
        );
        assert!(desktop_client(br#"{"installed":{"client_id":"example.com"}}"#).is_none());
    }

    #[test]
    fn browser_url_uses_rfc7636_challenge_and_only_read_access() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let redirect = "http://127.0.0.1:12345/";
        let url = authorization_url("client", redirect, "unique", verifier).unwrap();
        assert_eq!(
            url.origin().ascii_serialization(),
            "https://accounts.google.com"
        );
        assert_eq!(url.path(), "/o/oauth2/v2/auth");
        let params: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(params["redirect_uri"], redirect);
        assert_eq!(params["state"], "unique");
        assert_eq!(
            params["scope"],
            "https://www.googleapis.com/auth/youtube.readonly"
        );
        assert_eq!(params["response_type"], "code");
        assert_eq!(params["code_challenge_method"], "S256");
        assert_eq!(
            params["code_challenge"],
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert!(!url.as_str().contains(verifier));
    }

    fn callback(target: &str) -> Option<Callback> {
        let host = "127.0.0.1:12345";
        let request = format!("GET {target} HTTP/1.1\r\nHost: {host}\r\n\r\n");
        parse_callback(request.as_bytes(), host, "expected")
    }

    #[test]
    fn loopback_accepts_one_matching_callback_and_stops_on_cancel() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let mut client = TcpStream::connect(&host).unwrap();
        write!(
            client,
            "GET /?state=expected&code=sample HTTP/1.1\r\nHost: {host}\r\n\r\n"
        )
        .unwrap();
        assert_eq!(
            wait_for_code(listener, &host, "expected", &|| true).as_deref(),
            Some("sample")
        );
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        assert!(response.contains("Cache-Control: no-store"));
        assert!(!response.contains("sample"));
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        assert!(wait_for_code(listener, &host, "expected", &|| false).is_none());
    }

    #[test]
    fn callback_decodes_code_and_recognizes_consent_denial() {
        assert!(matches!(
            callback("/?code=4%2Fabc%2B%3D&scope=extra&state=expected"),
            Some(Callback::Code(code)) if code == "4/abc+="
        ));
        assert!(matches!(
            callback("/?state=expected&error=access_denied"),
            Some(Callback::Denied)
        ));
    }

    #[test]
    fn unrelated_or_ambiguous_requests_cannot_finish_authorization() {
        for target in [
            "/favicon.ico?state=expected&code=x",
            "/?code=x",
            "/?state=wrong&code=x",
            "/?state=wrong&error=access_denied",
            "/?state=expected&state=wrong&code=x",
            "/?state=expected&code=",
            "/?state=expected&code=x&code=y",
            "/?state=expected&code=x&error=access_denied",
        ] {
            assert!(callback(target).is_none(), "{target}");
        }
        let request = b"GET /?state=expected&code=x HTTP/1.1\r\nHost: example.org\r\n\r\n";
        assert!(parse_callback(request, "127.0.0.1:12345", "expected").is_none());
    }

    #[test]
    fn accepts_only_valid_read_only_bearer_tokens() {
        let valid = br#"{"access_token":"sample","token_type":"Bearer","scope":"https://www.googleapis.com/auth/youtube.readonly"}"#;
        assert_eq!(access_token(valid).as_deref(), Some("sample"));
        assert!(access_token(br#"{"error":"invalid_grant"}"#).is_none());
        assert!(access_token(br#"{"access_token":"bad\nvalue","token_type":"Bearer"}"#).is_none());
        assert!(
            access_token(br#"{"access_token":"x","token_type":"Bearer","scope":"write"}"#)
                .is_none()
        );
    }
}
