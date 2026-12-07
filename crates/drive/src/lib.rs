//! The user's Google Drive app folder as a `model::Cloud`, and the sign-in to it (`model::CloudAccount`).
//!
//! The permission is `drive.appdata` only: the folder is the app's own and no file of the user's is in reach. No GPUI;
//! the UI opens the page `sign_in` gives. Calls block, so each runs through `unblock`.

mod client;
mod files;
mod http;
mod oauth;
mod service;
mod session;
#[cfg(test)]
mod tests;

use std::{io::Read, path::PathBuf, sync::Arc};

use blocking::unblock;
use futures::{FutureExt, future::BoxFuture};
use model::{Cloud, CloudAccount, Consent, Failure, Object};

use self::client::Inner;
pub use self::service::Service;

#[derive(Clone)]
pub struct Drive(Arc<Inner>);

impl Drive {
    /// `file` keeps the sign-in between runs.
    pub fn open(file: PathBuf) -> Self {
        Self::with(Service::google(), file)
    }

    pub fn with(service: Service, file: PathBuf) -> Self {
        Self(Arc::new(Inner::open(service, file)))
    }
}

impl Cloud for Drive {
    fn list(&self) -> BoxFuture<'static, Result<Vec<Object>, Failure>> {
        let inner = self.0.clone();
        unblock(move || inner.list()).boxed()
    }

    fn get(&self, handle: &str) -> BoxFuture<'static, Result<Vec<u8>, Failure>> {
        let (inner, handle) = (self.0.clone(), handle.to_owned());
        unblock(move || inner.get(&handle)).boxed()
    }

    fn put(&self, name: &str, bytes: Vec<u8>, replace: Option<&str>) -> BoxFuture<'static, Result<Object, Failure>> {
        let (inner, name, replace) = (self.0.clone(), name.to_owned(), replace.map(str::to_owned));
        unblock(move || inner.put(&name, &bytes, replace.as_deref())).boxed()
    }

    fn delete(&self, handle: &str) -> BoxFuture<'static, Result<(), Failure>> {
        let (inner, handle) = (self.0.clone(), handle.to_owned());
        unblock(move || inner.delete(&handle)).boxed()
    }

    fn quota(&self) -> BoxFuture<'static, Result<Option<u64>, Failure>> {
        let inner = self.0.clone();
        unblock(move || inner.quota()).boxed()
    }

    fn upload(&self, name: &str, from: PathBuf) -> BoxFuture<'static, Result<Object, Failure>> {
        let (inner, name) = (self.0.clone(), name.to_owned());
        unblock(move || inner.upload(&name, &from)).boxed()
    }

    fn open(&self, handle: &str) -> BoxFuture<'static, Result<Box<dyn Read + Send>, Failure>> {
        let (inner, handle) = (self.0.clone(), handle.to_owned());
        unblock(move || inner.stream(&handle)).boxed()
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
        let inner = self.0.clone();
        unblock(move || inner.sign_out()).boxed()
    }
}
