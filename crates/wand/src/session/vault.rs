use std::{fs, path::Path};

use anyhow::{Context, Result};

use super::Session;

/// None when nothing is stored or the file is unreadable (corrupt, another Windows user).
pub(super) fn load(path: &Path) -> Option<Session> {
    let sealed = fs::read(path).ok()?;
    disk::unseal(&sealed).and_then(|plain| serde_json::from_slice(&plain).ok())
}

pub(super) fn save(path: &Path, session: &Session) -> Result<()> {
    let sealed = disk::seal(&serde_json::to_vec(session)?).context("encrypt session")?;
    disk::replace(path, &sealed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_is_encrypted() {
        let path = std::env::temp_dir().join(format!("impulse-vault-test-{}.bin", std::process::id()));
        let session = Session {
            access_token: "secret-access".to_owned(),
            refresh_token: "secret-refresh".to_owned(),
            expires_at: 1234,
            refresh_at: 1000,
            ..Session::default()
        };
        save(&path, &session).unwrap();
        let raw = fs::read(&path).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"secret"));
        let loaded = load(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(
            (loaded.access_token.as_str(), loaded.refresh_token.as_str(), loaded.expires_at, loaded.refresh_at),
            ("secret-access", "secret-refresh", 1234, 1000)
        );
        assert!(load(&path).is_none());
    }
}
