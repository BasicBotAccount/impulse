//! The user's Google Drive app folder as a `model::Cloud`, and the sign-in to it (`model::CloudAccount`).
//!
//! The permission is `drive.appdata` only: the folder is the app's own and no file of the user's is in reach. No GPUI;
//! the UI opens the page `sign_in` gives. Calls block, so each runs through `unblock`.

mod client;
mod files;
mod http;
mod oauth;
mod service;
#[cfg(test)]
mod tests;

use std::{io::Read, path::PathBuf, sync::Arc};

use blocking::unblock;
use futures::{FutureExt, future::BoxFuture};
use model::{Cloud, CloudAccount, Consent, Failure, Object};

use self::{client::Inner, service::Service};

#[derive(Clone)]
pub struct Drive(Arc<Inner>);

impl Drive {
    /// `file` keeps the sign-in between runs.
    pub fn open(file: PathBuf) -> Self {
        Self::with(Service::google(), file)
    }

    fn with(service: Service, file: PathBuf) -> Self {
        Self(Arc::new(Inner::open(service, file)))
    }

    /// `work` off the caller's thread: every call blocks.
    fn run<T: Send + 'static>(&self, work: impl FnOnce(&Inner) -> T + Send + 'static) -> BoxFuture<'static, T> {
        let inner = self.0.clone();
        unblock(move || work(&inner)).boxed()
    }
}

impl Cloud for Drive {
    fn list(&self) -> BoxFuture<'static, Result<Vec<Object>, Failure>> {
        self.run(Inner::list)
    }

    fn put(&self, name: &str, bytes: Vec<u8>, replace: Option<&str>) -> BoxFuture<'static, Result<Object, Failure>> {
        let (name, replace) = (name.to_owned(), replace.map(str::to_owned));
        self.run(move |inner| inner.put(&name, &bytes, replace.as_deref()))
    }

    fn delete(&self, handle: &str) -> BoxFuture<'static, Result<(), Failure>> {
        let handle = handle.to_owned();
        self.run(move |inner| inner.delete(&handle))
    }

    fn quota(&self) -> BoxFuture<'static, Result<Option<u64>, Failure>> {
        self.run(Inner::quota)
    }

    fn upload(&self, name: &str, from: PathBuf) -> BoxFuture<'static, Result<Object, Failure>> {
        let name = name.to_owned();
        self.run(move |inner| inner.upload(&name, &from))
    }

    fn open(&self, handle: &str) -> BoxFuture<'static, Result<Box<dyn Read + Send>, Failure>> {
        let handle = handle.to_owned();
        self.run(move |inner| inner.stream(&handle))
    }
}

impl CloudAccount for Drive {
    fn account(&self) -> Option<String> {
        self.0.account()
    }

    fn sign_in(&self) -> Result<Consent, Failure> {
        self.0.sign_in()
    }

    fn sign_out(&self) -> BoxFuture<'static, ()> {
        self.run(Inner::sign_out)
    }
}
