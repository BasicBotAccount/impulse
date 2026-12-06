//! The app's own folder of the user's Drive (`appDataFolder`): invisible to them and to every other app.

use model::{Failure, FailureKind, Object};
use serde::Deserialize;
use serde_json::json;

use crate::{
    client::{Inner, bearer},
    http::failed,
};

const FIELDS: &str = "id,name,size,md5Checksum";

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

    /// Writes `bytes` as `name`, over the object `replace` names, or as a new one when that is gone or not named.
    pub fn put(&self, name: &str, bytes: &[u8], replace: Option<&str>) -> Result<Object, Failure> {
        let epoch = self.epoch();
        let session = match replace.map(|handle| self.initiate(epoch, name, Some(handle))) {
            Some(Err(failure)) if failure.kind == FailureKind::NotFound => self.initiate(epoch, name, None)?,
            Some(started) => started?,
            None => self.initiate(epoch, name, None)?,
        };
        let reply = self.call(epoch, |agent, token| {
            agent.put(&session).header("Authorization", bearer(token)).header("Content-Type", "application/json").send(bytes)
        })?;
        serde_json::from_slice::<File>(&reply.body).map(Object::from).or_else(unread)
    }

    /// The address a resumable upload goes to.
    fn initiate(&self, epoch: u64, name: &str, replace: Option<&str>) -> Result<String, Failure> {
        let query = [("uploadType", "resumable"), ("fields", FIELDS)];
        let (url, meta) = match replace {
            Some(handle) => (self.service.upload_url(&["files", handle], &query), json!({ "name": name })),
            None => (self.service.upload_url(&["files"], &query), json!({ "name": name, "parents": ["appDataFolder"] })),
        };
        let meta = serde_json::to_vec(&meta).or_else(unread)?;
        let reply = self.call(epoch, |agent, token| {
            let request = if replace.is_some() { agent.patch(&url) } else { agent.post(&url) };
            request.header("Authorization", bearer(token)).header("Content-Type", "application/json; charset=UTF-8").send(&meta[..])
        })?;
        match reply.location {
            Some(location) if self.service.is_upload(&location) => Ok(location),
            _ => Err(failed(FailureKind::Internal, "Drive gave no upload address of its own")),
        }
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
