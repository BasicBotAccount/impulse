//! Google's sign-in for an installed app: PKCE, the browser's answer on a loopback port, the token calls.

use std::{
    io::{ErrorKind, Read, Write},
    net::{TcpListener, TcpStream},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use model::{Failure, FailureKind};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;

use crate::{
    http::{self, failed},
    service::Service,
};

/// A public client: PKCE stands where a secret would.
const CLIENT_ID: &str = "392778436489-icebavp3pcird26g97tsasg41tejvkpj.apps.googleusercontent.com";
/// Google's token call wants a desktop client's secret too, though it is no secret there. The repository is public, so the
/// build brings it (`IMPULSE_GOOGLE_CLIENT_SECRET`; a repository secret in a release build).
const CLIENT_SECRET: Option<&str> = match option_env!("IMPULSE_GOOGLE_CLIENT_SECRET") {
    Some(secret) if !secret.is_empty() => Some(secret),
    _ => None,
};
pub(crate) const DRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive.appdata";
/// The account's address comes with the token (`openid email`), with no call of its own.
const SCOPE: &str = "https://www.googleapis.com/auth/drive.appdata openid email";
/// The most of the browser's request that is read, and the time it has.
const MAX_REQUEST: usize = 8 << 10;
const REQUEST_WAIT: Duration = Duration::from_secs(5);
// Said before the permission is checked, so it does not claim the sign-in worked.
const OPENED: &str = "<!doctype html><meta charset=utf-8><title>Impulse</title><p>You can close this tab and go back to Impulse.";
const DECLINED: &str = "<!doctype html><meta charset=utf-8><title>Impulse</title><p>Nothing was connected. You can close this tab.";

#[derive(Deserialize)]
pub(crate) struct Tokens {
    pub access_token: String,
    #[serde(default)]
    pub expires_in: u64,
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub scope: String,
    pub id_token: Option<String>,
}

pub(crate) fn random(bytes: usize) -> String {
    let mut raw = vec![0; bytes];
    getrandom::fill(&mut raw).expect("the system's random source");
    URL_SAFE_NO_PAD.encode(raw)
}

pub(crate) fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

pub(crate) fn consent_url(service: &Service, redirect: &str, challenge: &str, state: &str) -> String {
    let query = [
        ("client_id", CLIENT_ID),
        ("redirect_uri", redirect),
        ("response_type", "code"),
        ("scope", SCOPE),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
        ("state", state),
        // The refresh token comes with every consent, not only the first.
        ("access_type", "offline"),
        ("prompt", "consent"),
    ];
    Url::parse_with_params(&service.auth, query).expect("a fixed address").into()
}

pub(crate) fn exchange(service: &Service, code: &str, verifier: &str, redirect: &str) -> Result<Tokens, Failure> {
    tokens(service, &[("grant_type", "authorization_code"), ("code", code), ("code_verifier", verifier), ("redirect_uri", redirect)])
}

pub(crate) fn refresh(service: &Service, refresh_token: &str) -> Result<Tokens, Failure> {
    tokens(service, &[("grant_type", "refresh_token"), ("refresh_token", refresh_token)])
}

fn tokens(service: &Service, params: &[(&str, &str)]) -> Result<Tokens, Failure> {
    let mut form = params.to_vec();
    form.push(("client_id", CLIENT_ID));
    if let Some(secret) = CLIENT_SECRET {
        form.push(("client_secret", secret));
    }
    let reply = http::run(|agent| agent.post(&service.token).send_form(form))?;
    if reply.status != 200 {
        if CLIENT_SECRET.is_none() {
            log::warn!("this build has no Google client secret (IMPULSE_GOOGLE_CLIENT_SECRET): Google may refuse the call");
        }
        return Err(http::failure(reply.status, &reply.body));
    }
    serde_json::from_slice(&reply.body).map_err(|_| failed(FailureKind::Internal, "the token answer does not read"))
}

/// Takes the permission back at Google. The answer says nothing the caller can use.
pub(crate) fn revoke(service: &Service, refresh_token: &str) -> Result<(), Failure> {
    let reply = http::run(|agent| agent.post(&service.revoke).send_form([("token", refresh_token)]))?;
    match reply.status {
        200 => Ok(()),
        status => Err(http::failure(status, &reply.body)),
    }
}

/// The address in an id token. The token came straight from Google's endpoint over TLS, so its signature is not checked.
pub(crate) fn email_of(id_token: &str) -> Option<String> {
    let payload = URL_SAFE_NO_PAD.decode(id_token.split('.').nth(1)?).ok()?;
    let claims: Value = serde_json::from_slice(&payload).ok()?;
    claims["email"].as_str().map(str::to_owned)
}

/// The code the browser brings to `listener` once the user agreed. Requests for anything else (a favicon, a stray one
/// with another `state`) are answered and passed over. Ends when `cancel` is set, the time is up or the user declined.
pub(crate) fn wait_for_code(listener: &TcpListener, state: &str, cancel: &AtomicBool, wait: Duration) -> Result<String, Failure> {
    listener.set_nonblocking(true).map_err(|e| failed(FailureKind::Internal, format!("listen: {e}")))?;
    let end = Instant::now() + wait;
    while !cancel.load(Ordering::Relaxed) && Instant::now() < end {
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(answer) = answered(stream, state) {
                    return answer;
                }
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(failed(FailureKind::Internal, format!("accept: {e}"))),
        }
    }
    Err(failed(FailureKind::Refused, "the browser did not answer"))
}

/// What one browser request settles: None when it settles nothing.
fn answered(mut stream: TcpStream, state: &str) -> Option<Result<String, Failure>> {
    let _ = stream.set_nonblocking(false);
    let end = Instant::now() + REQUEST_WAIT;
    let mut request = Vec::new();
    let mut chunk = [0; 1024];
    while !request.windows(4).any(|window| window == b"\r\n\r\n") && request.len() < MAX_REQUEST {
        // The whole request has this long, however slowly it trickles in.
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() {
            break;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(read) => request.extend_from_slice(&chunk[..read]),
        }
    }
    let line = String::from_utf8_lossy(&request).lines().next()?.to_owned();
    let target = line.split_whitespace().nth(1)?;
    let query: Vec<(String, String)> = Url::parse("http://127.0.0.1")
        .ok()?
        .join(target)
        .ok()?
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    let find = |key: &str| query.iter().find(|(name, _)| name == key).map(|(_, value)| value.as_str());
    let (code, error) = (find("code"), find("error"));
    let outcome = match (find("state") == Some(state), code, error) {
        (true, Some(code), _) => Some(Ok(code.to_owned())),
        (true, None, Some(_)) => Some(Err(failed(FailureKind::Refused, "the user declined"))),
        _ => None,
    };
    let (status, page) = match &outcome {
        Some(Ok(_)) => ("200 OK", OPENED),
        Some(Err(_)) => ("200 OK", DECLINED),
        None => ("404 Not Found", ""),
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{page}",
        page.len()
    );
    outcome
}
