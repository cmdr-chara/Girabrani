//! Desktop OAuth for YouTube access.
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
const CLIENT_SECRET: &str = "GIRABRANI_YOUTUBE_CLIENT_SECRET";
const BUILD_CLIENT_ID: Option<&str> = option_env!("GIRABRANI_YOUTUBE_CLIENT_ID");
// Only embed a desktop client value when the packager explicitly opts in.
const BUILD_CLIENT_SECRET: Option<&str> = option_env!("GIRABRANI_YOUTUBE_EMBED_CLIENT_SECRET");
const SCOPE: &str = "https://www.googleapis.com/auth/youtube.readonly";
const MANAGE: &str = "https://www.googleapis.com/auth/youtube";

fn client_id(id: &str) -> Option<&str> {
    let id = id.trim();
    let prefix = id.strip_suffix(".apps.googleusercontent.com")?;
    (!prefix.is_empty()
        && prefix
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-'))
    .then_some(id)
}

pub fn configured() -> bool {
    selected_client_id().is_some()
}

fn selected_client_id() -> Option<String> {
    match std::env::var(CLIENT_ID) {
        Ok(id) if !id.trim().is_empty() => Some(client_id(&id)?.to_owned()),
        _ => Some(client_id(BUILD_CLIENT_ID?)?.to_owned()),
    }
}

fn client_secret<'a>(
    client: &str,
    runtime: Option<&'a str>,
    build_id: Option<&str>,
    build_secret: Option<&'a str>,
) -> Option<&'a str> {
    let secret = match runtime {
        Some(value) => value,
        None if build_id.map(str::trim) == Some(client) => build_secret?,
        None => return None,
    };
    let secret = secret.trim();
    (!secret.is_empty()).then_some(secret)
}

pub fn authorize(open: impl FnOnce(String), active: &impl Fn() -> bool) -> Option<String> {
    request_access(open, active, SCOPE)
}

pub fn authorize_edits(open: impl FnOnce(String), active: &impl Fn() -> bool) -> Option<String> {
    request_access(open, active, MANAGE)
}

fn request_access(
    open: impl FnOnce(String),
    active: &impl Fn() -> bool,
    scope: &str,
) -> Option<String> {
    let client = selected_client_id()?;
    let runtime = std::env::var(CLIENT_SECRET).ok().map(Zeroizing::new);
    let secret = client_secret(
        &client,
        runtime.as_ref().map(|value| value.as_str()),
        BUILD_CLIENT_ID,
        BUILD_CLIENT_SECRET,
    );
    let state = nonce()?;
    let verifier = nonce()?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    listener.set_nonblocking(true).ok()?;
    let host = listener.local_addr().ok()?.to_string();
    let redirect = format!("http://{host}/");
    open(authorization_url(&client, &redirect, &state, &verifier, scope)?.into());
    let code = wait_for_code(listener, &host, &state, active)?;
    if !active() {
        return None;
    }
    exchange(&client, secret, &redirect, &verifier, &code, scope)
}

fn nonce() -> Option<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).ok()?;
    Some(URL_SAFE_NO_PAD.encode(bytes))
}

fn authorization_url(
    client: &str,
    redirect: &str,
    state: &str,
    verifier: &str,
    scope: &str,
) -> Option<Url> {
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut url = Url::parse("https://accounts.google.com/o/oauth2/v2/auth").ok()?;
    url.query_pairs_mut().extend_pairs([
        ("client_id", client),
        ("redirect_uri", redirect),
        ("response_type", "code"),
        ("scope", scope),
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

fn exchange_form<'a>(
    client: &'a str,
    secret: Option<&'a str>,
    redirect: &'a str,
    verifier: &'a str,
    code: &'a str,
) -> Vec<(&'static str, &'a str)> {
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
    form
}

fn exchange(
    client: &str,
    secret: Option<&str>,
    redirect: &str,
    verifier: &str,
    code: &str,
    scope: &str,
) -> Option<String> {
    let form = exchange_form(client, secret, redirect, verifier, code);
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
    access_token(&bytes, scope)
}

fn access_token(bytes: &[u8], expected: &str) -> Option<String> {
    let body: Value = serde_json::from_slice(bytes).ok()?;
    if !body
        .get("token_type")?
        .as_str()?
        .eq_ignore_ascii_case("Bearer")
        || body.get("scope").is_some_and(|scope| scope != expected)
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
    fn accepts_only_google_client_id_format() {
        let id = "123-abc.apps.googleusercontent.com";
        assert_eq!(client_id(id), Some(id));
        assert_eq!(client_id("example.com"), None);
        assert_eq!(client_id(".apps.googleusercontent.com"), None);
        assert_eq!(client_id("a/b.apps.googleusercontent.com"), None);
    }

    #[test]
    fn browser_url_uses_rfc7636_challenge_and_only_read_access() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let redirect = "http://127.0.0.1:12345/";
        let url = authorization_url("client", redirect, "unique", verifier, SCOPE).unwrap();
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
    fn embedded_secret_only_applies_to_the_matching_desktop_client() {
        let select = |id, runtime| client_secret(id, runtime, Some("desktop "), Some(" value "));
        assert_eq!(select("desktop", None), Some("value"));
        assert_eq!(select("other", None), None);
        assert_eq!(select("other", Some("test")), Some("test"));
        assert_eq!(select("desktop", Some("local")), Some("local"));
        assert_eq!(select("desktop", Some(" ")), None);
        assert_eq!(client_secret("desktop", None, Some("desktop"), None), None);
    }

    #[test]
    fn token_exchange_uses_pkce_with_or_without_a_client_secret() {
        let redirect = "http://127.0.0.1:12345/";
        let form = exchange_form("client", None, redirect, "verifier", "code");
        assert!(form.contains(&("client_id", "client")));
        assert!(form.contains(&("redirect_uri", redirect)));
        assert!(form.contains(&("code_verifier", "verifier")));
        assert!(form.contains(&("code", "code")));
        assert!(form.contains(&("grant_type", "authorization_code")));
        assert!(!form.iter().any(|(key, _)| *key == "client_secret"));

        let form = exchange_form(
            "client",
            Some("runtime-secret"),
            redirect,
            "verifier",
            "code",
        );
        assert!(form.contains(&("client_secret", "runtime-secret")));
    }

    #[test]
    fn accepts_only_valid_read_only_bearer_tokens() {
        let valid = br#"{"access_token":"sample","token_type":"Bearer","scope":"https://www.googleapis.com/auth/youtube.readonly"}"#;
        assert_eq!(access_token(valid, SCOPE).as_deref(), Some("sample"));
        assert!(access_token(valid, MANAGE).is_none());
        let edit = br#"{"access_token":"sample","token_type":"Bearer","scope":"https://www.googleapis.com/auth/youtube"}"#;
        assert_eq!(access_token(edit, MANAGE).as_deref(), Some("sample"));
        assert!(access_token(edit, SCOPE).is_none());
        assert!(access_token(br#"{"error":"invalid_grant"}"#, SCOPE).is_none());
        assert!(
            access_token(
                br#"{"access_token":"bad\nvalue","token_type":"Bearer"}"#,
                SCOPE
            )
            .is_none()
        );
        assert!(
            access_token(
                br#"{"access_token":"x","token_type":"Bearer","scope":"write"}"#,
                SCOPE
            )
            .is_none()
        );
    }
}
