use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use futures::executor::block_on;
use model::{Cloud, CloudAccount, FailureKind};
use serde_json::json;
use sha2::{Digest, Sha256};
use url::Url;

use crate::{
    Drive, Service,
    client::bearer,
    http, oauth,
    session::{self, Saved},
};
use fake::{Request, Response, serve};

#[path = "fake.rs"]
mod fake;

const EMAIL: &str = "me@example.com";
const PAGE: usize = 2;

/// What the fake Drive holds and was asked.
#[derive(Default)]
struct Store {
    files: Vec<(String, String, Vec<u8>)>,
    /// The upload sessions: their path to the object they replace and the name.
    sessions: HashMap<String, (Option<String>, String)>,
    made: u32,
    /// The access token that is honored: `access-<generation>`.
    generation: u32,
    /// The refresh token is refused.
    revoked: bool,
    full: bool,
    /// The id token names no address (the user unticked the permission).
    no_address: bool,
    /// The next calls answered 429.
    busy: u32,
    calls: Vec<String>,
}

type Shared = Arc<Mutex<Store>>;

fn file_json(file: &(String, String, Vec<u8>)) -> serde_json::Value {
    let sum = format!("{:x}", Sha256::digest(&file.2));
    json!({ "id": file.0, "name": file.1, "size": file.2.len().to_string(), "md5Checksum": sum })
}

fn token(store: &Store, request: &Request) -> Response {
    let form = request.form();
    let agreed = match form.get("grant_type").map(String::as_str) {
        Some("authorization_code") => {
            form.get("code").map(String::as_str) == Some("the-code")
                && form.get("code_verifier").is_some_and(|verifier| verifier.len() >= 43)
        }
        Some("refresh_token") => !store.revoked && form.get("refresh_token").map(String::as_str) == Some("refresh-token-1"),
        _ => false,
    };
    if !agreed {
        return Response::json(400, &json!({ "error": "invalid_grant" }));
    }
    let claims = if store.no_address { json!({}) } else { json!({ "email": EMAIL }) };
    let id_token = format!("h.{}.s", URL_SAFE_NO_PAD.encode(claims.to_string()));
    Response::json(
        200,
        &json!({
            "access_token": format!("access-{}", store.generation), "expires_in": 3600, "refresh_token": "refresh-token-1",
            "scope": format!("{} openid email", oauth::DRIVE_SCOPE), "id_token": id_token,
        }),
    )
}

fn respond(store: &mut Store, request: &Request, base: &str) -> Response {
    store.calls.push(format!("{} {}", request.method, request.path()));
    match (request.method.as_str(), request.path()) {
        ("POST", "/token") => return token(store, request),
        ("POST", "/revoke") => return Response::status(200),
        _ => {}
    }
    if request.bearer() != Some(format!("access-{}", store.generation).as_str()) {
        return Response::json(401, &json!({ "error": { "code": 401 } }));
    }
    if store.busy > 0 {
        store.busy -= 1;
        return Response::status(429);
    }
    let rest = |prefix: &str| request.path().strip_prefix(prefix).map(str::to_owned);
    let missing = || Response::json(404, &json!({ "error": { "errors": [{ "reason": "notFound" }] } }));
    match request.method.as_str() {
        "GET" if request.path() == "/drive/v3/files" => {
            let from: usize = request.query("pageToken").and_then(|token| token.parse().ok()).unwrap_or(0);
            let page: Vec<_> = store.files.iter().skip(from).take(PAGE).map(file_json).collect();
            let mut body = json!({ "files": page });
            if from + PAGE < store.files.len() {
                body["nextPageToken"] = json!((from + PAGE).to_string());
            }
            Response::json(200, &body)
        }
        "GET" if request.path() == "/drive/v3/about" => Response::json(200, &json!({ "storageQuota": { "limit": "16106127360" } })),
        "GET" if let Some(id) = rest("/drive/v3/files/") => {
            store.files.iter().find(|file| file.0 == id).map_or_else(missing, |file| Response::bytes(file.2.clone()))
        }
        "DELETE" if let Some(id) = rest("/drive/v3/files/") => match store.files.iter().position(|file| file.0 == id) {
            Some(at) => {
                store.files.remove(at);
                Response::status(204)
            }
            None => missing(),
        },
        "POST" | "PATCH" if request.path().starts_with("/upload/drive/v3/files") => {
            if store.full {
                return Response::json(403, &json!({ "error": { "errors": [{ "reason": "storageQuotaExceeded" }] } }));
            }
            let replace = rest("/upload/drive/v3/files/");
            if replace.as_ref().is_some_and(|id| !store.files.iter().any(|file| &file.0 == id)) {
                return missing();
            }
            let meta: serde_json::Value = serde_json::from_slice(&request.body).unwrap();
            store.made += 1;
            let session = format!("/session/{}", store.made);
            store.sessions.insert(session.clone(), (replace, meta["name"].as_str().unwrap().to_owned()));
            Response::status(200).with("Location", &format!("{base}{session}"))
        }
        "PUT" if let Some((replace, name)) = store.sessions.remove(request.path()) => {
            let file = match replace {
                Some(id) => {
                    let file = store.files.iter_mut().find(|file| file.0 == id).unwrap();
                    file.2.clone_from(&request.body);
                    file.clone()
                }
                None => {
                    let file = (format!("id{}", store.made), name, request.body.clone());
                    store.files.push(file.clone());
                    file
                }
            };
            Response::json(200, &file_json(&file))
        }
        _ => missing(),
    }
}

struct Rig {
    drive: Drive,
    store: Shared,
    service: Service,
    file: PathBuf,
}

impl Rig {
    fn new(name: &str, signed_in: bool) -> Self {
        let store = Shared::default();
        let handler = store.clone();
        let base = serve(move |request, base| respond(&mut handler.lock().unwrap(), request, base));
        let service = Service {
            auth: format!("{base}/auth"),
            token: format!("{base}/token"),
            revoke: format!("{base}/revoke"),
            api: format!("{base}/drive/v3"),
            upload: format!("{base}/upload/drive/v3"),
            retry_ms: &[1, 1],
        };
        let dir = std::env::temp_dir().join(format!("impulse-drive-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let file = dir.join("drive.session");
        if signed_in {
            session::save(&file, &Saved { refresh_token: "refresh-token-1".to_owned(), email: EMAIL.to_owned() }).unwrap();
        }
        Self { drive: Drive::with(service.clone(), file.clone()), store, service, file }
    }

    fn calls(&self, call: &str) -> usize {
        self.store.lock().unwrap().calls.iter().filter(|seen| *seen == call).count()
    }
}

/// The user's browser: what it asks of the loopback address, in order. `{state}` stands for the page's own.
fn browse(consent: &str, targets: &'static [&str]) -> JoinHandle<()> {
    let query: HashMap<_, _> = Url::parse(consent).unwrap().query_pairs().into_owned().collect();
    let (redirect, state) = (Url::parse(&query["redirect_uri"]).unwrap(), query["state"].clone());
    thread::spawn(move || {
        for target in targets {
            let mut stream = TcpStream::connect((redirect.host_str().unwrap(), redirect.port().unwrap())).unwrap();
            write!(stream, "GET {} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n", target.replace("{state}", &state)).unwrap();
            let _ = stream.read_to_end(&mut Vec::new());
        }
    })
}

#[test]
fn the_browsers_answer_signs_in_and_the_sign_in_stays_sealed_between_runs() {
    let rig = Rig::new("signin", false);
    assert_eq!(rig.drive.account(), None);
    let consent = rig.drive.sign_in().unwrap();
    let browser = browse(&consent.url, &["/favicon.ico", "/?code=the-code&state=another", "/?code=the-code&state={state}"]);
    assert_eq!(block_on(consent.done).unwrap(), EMAIL);
    browser.join().unwrap();
    assert_eq!(rig.drive.account().as_deref(), Some(EMAIL));
    assert!(!fs::read(&rig.file).unwrap().windows(7).any(|window| window == b"refresh"));

    let next_run = Drive::with(rig.service.clone(), rig.file.clone());
    assert_eq!(next_run.account().as_deref(), Some(EMAIL));
    block_on(next_run.sign_out());
    assert!(next_run.account().is_none() && !rig.file.exists());
    assert_eq!(rig.calls("POST /revoke"), 1);
}

#[test]
fn a_sign_in_that_names_no_address_keeps_nothing() {
    let rig = Rig::new("noaddress", false);
    rig.store.lock().unwrap().no_address = true;
    let consent = rig.drive.sign_in().unwrap();
    let browser = browse(&consent.url, &["/?code=the-code&state={state}"]);
    assert_eq!(block_on(consent.done).unwrap_err().kind, FailureKind::Refused);
    browser.join().unwrap();
    assert!(rig.drive.account().is_none() && !rig.file.exists());
}

#[test]
fn a_user_who_declines_ends_the_wait() {
    let rig = Rig::new("decline", false);
    let consent = rig.drive.sign_in().unwrap();
    let browser = browse(&consent.url, &["/?error=access_denied&state={state}"]);
    assert_eq!(block_on(consent.done).unwrap_err().kind, FailureKind::Refused);
    browser.join().unwrap();
    assert!(rig.drive.account().is_none());
}

#[test]
fn objects_list_across_pages_and_are_read_replaced_and_deleted() {
    let rig = Rig::new("files", true);
    let put = |name: &str, bytes: &[u8], replace: Option<&str>| block_on(rig.drive.put(name, bytes.to_vec(), replace)).unwrap();
    let (a, b, c) = (put("a.json", b"one", None), put("b.json", b"two", None), put("a.json", b"three", None));
    assert_ne!(a.handle, c.handle, "a name repeats, the handle tells them apart");
    assert_eq!(block_on(rig.drive.list()).unwrap().len(), 3);
    assert_eq!(rig.calls("GET /drive/v3/files"), 2, "two pages");
    assert_eq!(block_on(rig.drive.get(&b.handle)).unwrap(), b"two");

    let replaced = put("b.json", b"two!!", Some(&b.handle));
    assert_eq!((replaced.handle.as_str(), replaced.size), (b.handle.as_str(), 5));
    assert_ne!(replaced.checksum, b.checksum);
    assert_eq!(block_on(rig.drive.get(&b.handle)).unwrap(), b"two!!");

    block_on(rig.drive.delete(&a.handle)).unwrap();
    block_on(rig.drive.delete(&a.handle)).unwrap();
    assert_eq!(block_on(rig.drive.list()).unwrap().len(), 2);
    assert_eq!(put("gone.json", b"x", Some("missing")).name, "gone.json", "an object that is gone is made again");
    assert_eq!(block_on(rig.drive.get("missing")).unwrap_err().kind, FailureKind::NotFound);
    assert_eq!(block_on(rig.drive.quota()).unwrap(), Some(15 << 30));
}

#[test]
fn an_expired_token_is_renewed_once_and_a_revoked_sign_in_is_forgotten() {
    let rig = Rig::new("renew", true);
    block_on(rig.drive.list()).unwrap();
    block_on(rig.drive.list()).unwrap();
    assert_eq!(rig.calls("POST /token"), 1, "the token is kept");
    rig.store.lock().unwrap().generation += 1;
    block_on(rig.drive.list()).unwrap();
    assert_eq!(rig.calls("POST /token"), 2);

    {
        let mut store = rig.store.lock().unwrap();
        store.generation += 1;
        store.revoked = true;
    }
    assert_eq!(block_on(rig.drive.list()).unwrap_err().kind, FailureKind::SignedOut);
    assert!(rig.drive.account().is_none() && !rig.file.exists());
}

#[test]
fn a_busy_answer_is_retried_and_a_full_drive_is_told() {
    let rig = Rig::new("busy", true);
    rig.store.lock().unwrap().busy = 2;
    assert!(block_on(rig.drive.list()).unwrap().is_empty());
    rig.store.lock().unwrap().busy = 3;
    assert_eq!(block_on(rig.drive.list()).unwrap_err().kind, FailureKind::Internal, "the pauses ran out");
    rig.store.lock().unwrap().full = true;
    assert_eq!(block_on(rig.drive.put("a.json", vec![1], None)).unwrap_err().kind, FailureKind::Full);
}

#[test]
fn a_server_that_is_not_there_is_offline_and_no_sign_out() {
    let rig = Rig::new("offline", true);
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let drive = Drive::with(Service { token: format!("http://127.0.0.1:{port}/token"), ..rig.service.clone() }, rig.file.clone());
    assert_eq!(block_on(drive.list()).unwrap_err().kind, FailureKind::Offline);
    assert!(drive.account().is_some());
}

#[test]
fn the_challenge_is_the_standards_and_the_page_asks_for_the_app_folder_only() {
    assert_eq!(oauth::challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    let page = oauth::consent_url(&Service::google(), "http://127.0.0.1:5", "chal", "st");
    let query: HashMap<_, _> = Url::parse(&page).unwrap().query_pairs().into_owned().collect();
    assert_eq!(query["scope"], "https://www.googleapis.com/auth/drive.appdata openid email");
    assert_eq!((query["code_challenge_method"].as_str(), query["state"].as_str()), ("S256", "st"));
    assert_eq!(query["redirect_uri"], "http://127.0.0.1:5");
}

#[test]
fn an_error_tells_its_status_and_reason_and_never_the_body() {
    let quota = br#"{"error":{"code":403,"message":"words of the body","errors":[{"reason":"storageQuotaExceeded"}]}}"#;
    let failure = http::failure(403, quota);
    assert_eq!((failure.kind, failure.detail.as_str()), (FailureKind::Full, "HTTP 403 storageQuotaExceeded"));
    assert_eq!(http::failure(404, b"<html>").kind, FailureKind::NotFound);
    assert_eq!(
        http::failure(400, br#"{"error":"invalid_grant","error_description":"Token has been expired"}"#).kind,
        FailureKind::SignedOut
    );
    assert_eq!(http::failure(500, b"").detail, "HTTP 500 ");
}

#[test]
fn the_address_is_read_from_an_id_token() {
    let payload = URL_SAFE_NO_PAD.encode(r#"{"email":"me@example.com"}"#);
    assert_eq!(oauth::email_of(&format!("h.{payload}.s")).as_deref(), Some(EMAIL));
    assert_eq!(oauth::email_of("junk"), None);
}

#[test]
fn a_call_begun_under_one_sign_in_does_not_go_on_under_another() {
    let rig = Rig::new("epoch", true);
    let before = rig.drive.0.epoch();
    block_on(rig.drive.sign_out());
    let consent = rig.drive.sign_in().unwrap();
    let browser = browse(&consent.url, &["/?code=the-code&state={state}"]);
    block_on(consent.done).unwrap();
    browser.join().unwrap();

    let url = rig.service.api_url(&["files"], &[]);
    let failure = rig.drive.0.call(before, |agent, token| agent.get(&url).header("Authorization", bearer(token)).call()).err().unwrap();
    assert_eq!(failure.kind, FailureKind::SignedOut);
    assert_eq!(rig.calls("GET /drive/v3/files"), 0, "nothing was sent for the earlier sign-in");
    assert!(block_on(rig.drive.list()).unwrap().is_empty(), "the new sign-in works");
}
