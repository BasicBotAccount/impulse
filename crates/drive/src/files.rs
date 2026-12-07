//! The app's own folder of the user's Drive (`appDataFolder`): invisible to them and to every other app.

use std::{
    fs,
    io::{self, Read, Seek},
    path::Path,
};

use model::{Failure, FailureKind, Object};
use serde::Deserialize;
use serde_json::json;
use ureq::{RequestBuilder, typestate::WithBody};

use crate::{
    client::{Inner, bearer},
    http::{Answer, Reply, failed},
};

const FIELDS: &str = "id,name,size,md5Checksum";
/// Google's bound for a body sent in one request; a larger one goes through an upload session.
const ONE_SHOT: u64 = 5 << 20;
/// Splits a one-request upload's parts; bytes that hold it go through a session.
pub(crate) const BOUNDARY: &str = "impulse-part-5c1e9f3a7d2b8e64";

#[derive(Deserialize)]
struct File {
    id: String,
    #[serde(default)]
    name: String,
    /// Drive writes the size as text.
    size: Option<String>,
    #[serde(default, rename = "md5Checksum")]
    md5: String,
}

#[derive(Deserialize)]
struct Listing {
    #[serde(default)]
    files: Vec<File>,
    #[serde(rename = "nextPageToken")]
    next: Option<String>,
}

#[derive(Deserialize)]
struct About {
    #[serde(default, rename = "storageQuota")]
    quota: Quota,
}

#[derive(Default, Deserialize)]
struct Quota {
    /// Written as text; absent when the account has no limit.
    limit: Option<String>,
}

impl From<File> for Object {
    fn from(file: File) -> Self {
        Self { handle: file.id, name: file.name, size: file.size.and_then(|size| size.parse().ok()).unwrap_or(0), checksum: file.md5 }
    }
}

fn unread<T>(_: serde_json::Error) -> Result<T, Failure> {
    Err(failed(FailureKind::Internal, "an answer of Drive does not read"))
}

/// A new object's metadata.
fn meta(name: &str) -> String {
    json!({ "name": name, "parents": ["appDataFolder"] }).to_string()
}

/// The object a write's answer names.
fn object(reply: Result<Reply, Failure>) -> Result<Object, Failure> {
    serde_json::from_slice::<File>(&reply?.body).map(Object::from).or_else(unread)
}

impl Inner {
    pub fn list(&self) -> Result<Vec<Object>, Failure> {
        let (epoch, fields) = (self.epoch(), format!("nextPageToken,files({FIELDS})"));
        let (mut objects, mut page) = (Vec::new(), None::<String>);
        loop {
            let mut query = vec![("spaces", "appDataFolder"), ("pageSize", "1000"), ("fields", fields.as_str())];
            query.extend(page.as_deref().map(|token| ("pageToken", token)));
            let url = self.service.api_url(&["files"], &query);
            let reply = self.call(epoch, |agent, token| agent.get(&url).header("Authorization", bearer(token)).call())?;
            let listing: Listing = serde_json::from_slice(&reply.body).or_else(unread)?;
            objects.extend(listing.files.into_iter().map(Object::from));
            match listing.next {
                Some(next) => page = Some(next),
                None => return Ok(objects),
            }
        }
    }

    pub fn get(&self, handle: &str) -> Result<Vec<u8>, Failure> {
        let url = self.service.api_url(&["files", handle], &[("alt", "media")]);
        Ok(self.call(self.epoch(), |agent, token| agent.get(&url).header("Authorization", bearer(token)).call())?.body)
    }

    /// Writes `bytes` over the object `replace` names (its name stays), or as a new object `name` when that is gone or
    /// not named.
    pub fn put(&self, name: &str, bytes: &[u8], replace: Option<&str>) -> Result<Object, Failure> {
        let epoch = self.epoch();
        if let Some(handle) = replace {
            match self.send(epoch, Some(handle), name, bytes, "application/json") {
                Err(failure) if failure.kind == FailureKind::NotFound => {}
                written => return written,
            }
        }
        self.send(epoch, None, name, bytes, "application/json")
    }

    /// The file `from` as a new object `name`; a large one is sent as it is read.
    pub fn upload(&self, name: &str, from: &Path) -> Result<Object, Failure> {
        let unopened = |e: io::Error| failed(FailureKind::NotFound, format!("open the file: {}", e.kind()));
        let mut file = fs::File::open(from).map_err(unopened)?;
        let epoch = self.epoch();
        if file.metadata().map_err(unopened)?.len() <= ONE_SHOT {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).map_err(unopened)?;
            return self.send(epoch, None, name, &bytes, "application/octet-stream");
        }
        self.resumable(epoch, None, name, "application/octet-stream", |request| {
            // A retry sends it from the start.
            let mut body = &file;
            body.rewind()?;
            request.send(body)
        })
    }

    /// `bytes` over the object `over` names, or as a new object `name`: in one request, unless they are past
    /// `ONE_SHOT` or a new object's hold the parts' boundary.
    fn send(&self, epoch: u64, over: Option<&str>, name: &str, bytes: &[u8], kind: &str) -> Result<Object, Failure> {
        let parted = over.is_none() && bytes.windows(BOUNDARY.len()).any(|window| window == BOUNDARY.as_bytes());
        if bytes.len() as u64 > ONE_SHOT || parted {
            return self.resumable(epoch, over, name, kind, |request| request.send(bytes));
        }
        if let Some(handle) = over {
            let url = self.service.upload_url(&["files", handle], &[("uploadType", "media"), ("fields", FIELDS)]);
            return object(self.call(epoch, |agent, token| {
                agent.patch(&url).header("Authorization", bearer(token)).header("Content-Type", kind).send(bytes)
            }));
        }
        let head = format!(
            "--{BOUNDARY}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{}\r\n--{BOUNDARY}\r\nContent-Type: {kind}\r\n\r\n",
            meta(name)
        );
        let body = [head.as_bytes(), bytes, format!("\r\n--{BOUNDARY}--").as_bytes()].concat();
        let url = self.service.upload_url(&["files"], &[("uploadType", "multipart"), ("fields", FIELDS)]);
        let parts = format!("multipart/related; boundary={BOUNDARY}");
        object(self.call(epoch, |agent, token| {
            agent.post(&url).header("Authorization", bearer(token)).header("Content-Type", &parts).send(&body[..])
        }))
    }

    /// The body `send` gives, through an upload session over the object `over` names, or of a new object `name`.
    fn resumable(
        &self,
        epoch: u64,
        over: Option<&str>,
        name: &str,
        kind: &str,
        send: impl Fn(RequestBuilder<WithBody>) -> Result<Answer, ureq::Error>,
    ) -> Result<Object, Failure> {
        let query = [("uploadType", "resumable"), ("fields", FIELDS)];
        let (url, meta) = match over {
            Some(handle) => (self.service.upload_url(&["files", handle], &query), "{}".to_owned()),
            None => (self.service.upload_url(&["files"], &query), meta(name)),
        };
        let reply = self.call(epoch, |agent, token| {
            let request = if over.is_some() { agent.patch(&url) } else { agent.post(&url) };
            request.header("Authorization", bearer(token)).header("Content-Type", "application/json; charset=UTF-8").send(meta.as_bytes())
        })?;
        let session = match reply.location {
            Some(location) if self.service.is_upload(&location) => location,
            _ => return Err(failed(FailureKind::Internal, "Drive gave no upload address of its own")),
        };
        object(
            self.call(epoch, |agent, token| send(agent.put(&session).header("Authorization", bearer(token)).header("Content-Type", kind))),
        )
    }

    /// The object's bytes as they come; the reader is not bounded.
    pub fn stream(&self, handle: &str) -> Result<Box<dyn Read + Send>, Failure> {
        let url = self.service.api_url(&["files", handle], &[("alt", "media")]);
        let answer = self.answer(self.epoch(), |agent, token| agent.get(&url).header("Authorization", bearer(token)).call())?;
        Ok(Box::new(answer.into_body().into_reader()))
    }

    pub fn quota(&self) -> Result<Option<u64>, Failure> {
        let url = self.service.api_url(&["about"], &[("fields", "storageQuota(limit)")]);
        let reply = self.call(self.epoch(), |agent, token| agent.get(&url).header("Authorization", bearer(token)).call())?;
        let about: About = serde_json::from_slice(&reply.body).or_else(unread)?;
        Ok(about.quota.limit.and_then(|limit| limit.parse().ok()))
    }

    /// An object already gone is deleted.
    pub fn delete(&self, handle: &str) -> Result<(), Failure> {
        let url = self.service.api_url(&["files", handle], &[]);
        match self.call(self.epoch(), |agent, token| agent.delete(&url).header("Authorization", bearer(token)).call()) {
            Err(failure) if failure.kind == FailureKind::NotFound => Ok(()),
            other => other.map(|_| ()),
        }
    }
}
