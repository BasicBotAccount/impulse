//! Where the user's own data is kept beyond this PC, so another PC of theirs can read it: a store of named objects.

use std::{io::Read, path::PathBuf};

use futures::future::BoxFuture;

use crate::Failure;

/// What the store holds under a name. A name is not unique: two writers may each make one, so `handle` tells them apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    pub handle: String,
    pub name: String,
    pub size: u64,
    /// Changes whenever the bytes do.
    pub checksum: String,
}

/// A store of the user's, behind their sign-in. A call fails as `Offline`, `SignedOut` (the sign-in is gone), `Full` or
/// `Internal`.
pub trait Cloud: Send + Sync {
    /// Every object, those of one name included.
    fn list(&self) -> BoxFuture<'static, Result<Vec<Object>, Failure>>;

    fn get(&self, handle: &str) -> BoxFuture<'static, Result<Vec<u8>, Failure>>;

    /// Writes `bytes` over the object `replace` names, which keeps its name, else (none, or gone) as a new object `name`.
    fn put(&self, name: &str, bytes: Vec<u8>, replace: Option<&str>) -> BoxFuture<'static, Result<Object, Failure>>;

    fn delete(&self, handle: &str) -> BoxFuture<'static, Result<(), Failure>>;

    /// The file at `from` as a new object `name`, read as it is sent: a file may be large. One that cannot be opened is
    /// `NotFound`.
    fn upload(&self, name: &str, from: PathBuf) -> BoxFuture<'static, Result<Object, Failure>>;

    /// The object's bytes as they come, once the store answered. Reading blocks (never on the UI thread) and is bounded
    /// by the reader; a read that fails is the connection's.
    fn open(&self, handle: &str) -> BoxFuture<'static, Result<Box<dyn Read + Send>, Failure>>;

    /// The bytes the user's account may hold, theirs and ours together; None when nothing limits it.
    fn quota(&self) -> BoxFuture<'static, Result<Option<u64>, Failure>>;
}

/// The page the user agrees on, and the wait for their answer.
pub struct Consent {
    /// To open in a browser.
    pub url: String,
    /// The signed-in account's address once the user agreed; an error if they refused or the wait ran out. Dropping it stops the wait.
    pub done: BoxFuture<'static, Result<String, Failure>>,
}

/// Who is signed in to the `Cloud`.
pub trait CloudAccount: Send + Sync {
    /// The address of the signed-in account; None when nobody is.
    fn account(&self) -> Option<String>;

    fn sign_in(&self) -> Result<Consent, Failure>;

    /// Forgets the sign-in here and takes the permission back where the store allows it.
    fn sign_out(&self) -> BoxFuture<'static, ()>;
}
