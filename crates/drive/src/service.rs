use url::Url;

/// Where Google's endpoints are; a test points them at a server of its own.
#[derive(Clone)]
pub struct Service {
    pub auth: String,
    pub token: String,
    pub revoke: String,
    pub api: String,
    pub upload: String,
    /// Waits before each retry of an answer that says "busy".
    pub retry_ms: &'static [u64],
}

impl Service {
    pub fn google() -> Self {
        Self {
            auth: "https://accounts.google.com/o/oauth2/v2/auth".to_owned(),
            token: "https://oauth2.googleapis.com/token".to_owned(),
            revoke: "https://oauth2.googleapis.com/revoke".to_owned(),
            api: "https://www.googleapis.com/drive/v3".to_owned(),
            upload: "https://www.googleapis.com/upload/drive/v3".to_owned(),
            retry_ms: &[500, 2000],
        }
    }

    pub(crate) fn api_url(&self, segments: &[&str], query: &[(&str, &str)]) -> String {
        url(&self.api, segments, query)
    }

    pub(crate) fn upload_url(&self, segments: &[&str], query: &[(&str, &str)]) -> String {
        url(&self.upload, segments, query)
    }

    /// Whether `address` is on the upload host: the token is sent only there.
    pub(crate) fn is_upload(&self, address: &str) -> bool {
        matches!((Url::parse(&self.upload), Url::parse(address)), (Ok(ours), Ok(theirs)) if ours.origin() == theirs.origin())
    }
}

/// `base` with `segments` appended (each escaped) and the query.
fn url(base: &str, segments: &[&str], query: &[(&str, &str)]) -> String {
    let mut url = Url::parse(base).expect("a fixed address");
    url.path_segments_mut().expect("a base address").pop_if_empty().extend(segments);
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query);
    }
    url.into()
}
