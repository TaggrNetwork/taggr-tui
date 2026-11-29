//! The session key and the browser sign-in link.
//!
//! The client never sees the user's own key: it makes a random Ed25519 session key and
//! asks the user to authorise it on Taggr's web app (`#/delegate/<domain>/<principal>`,
//! the flow custom domains use). The backend then resolves the session principal to
//! the user's account for 4 weeks.

use anyhow::{Context, Result, bail};
use ic_agent::Identity;
pub use ic_agent::identity::BasicIdentity;
use std::io::Read;
use std::path::Path;

/// A new random 32-byte Ed25519 seed from the OS.
pub fn new_seed() -> Result<[u8; 32]> {
    let mut seed = [0u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut seed))
        .context("reading /dev/urandom")?;
    Ok(seed)
}

pub fn identity_from_seed(seed: &[u8; 32]) -> BasicIdentity {
    BasicIdentity::from_raw_key(seed)
}

pub fn principal_of(identity: &BasicIdentity) -> String {
    identity.sender().map(|p| p.to_text()).unwrap_or_default()
}

/// Persist a raw 32-byte seed as hex with 0600 permissions.
pub fn write_seed(path: &Path, seed: &[u8; 32]) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, hex::encode(seed))
        .with_context(|| format!("writing {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(path)?.permissions();
        perms.set_mode(0o600);
        std::fs::set_permissions(path, perms)?;
    }
    Ok(())
}

pub fn read_seed(path: &Path) -> Result<[u8; 32]> {
    let raw =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let bytes = hex::decode(raw.trim()).context("key file is not valid hex")?;
    if bytes.len() != 32 {
        bail!("key file must contain a 32-byte key");
    }
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&bytes);
    Ok(seed)
}

/// The stored session key, or a new one written to `path`.
pub fn load_or_create(path: &Path) -> Result<BasicIdentity> {
    let seed = match read_seed(path) {
        Ok(s) => s,
        Err(_) if !path.exists() => {
            let s = new_seed()?;
            write_seed(path, &s)?;
            s
        }
        Err(e) => return Err(e),
    };
    Ok(identity_from_seed(&seed))
}

/// The domain to name in the delegation: the backend only accepts one it knows.
/// `preferred` (the configured domain) if listed, else `localhost` (every canister
/// adds it on init), else the first listed one.
pub fn delegation_domain<'a>(
    preferred: &'a str,
    listed: impl IntoIterator<Item = &'a String>,
) -> String {
    let listed: Vec<&String> = listed.into_iter().collect();
    if listed.iter().any(|d| *d == preferred) {
        return preferred.to_string();
    }
    if listed.iter().any(|d| *d == "localhost") {
        return "localhost".into();
    }
    listed
        .first()
        .map(|d| d.to_string())
        .unwrap_or_else(|| preferred.to_string())
}

/// The web app page that authorises `principal`: on the canonical domain on mainnet
/// (the only one the web app allows it on), on the canister's local host otherwise.
pub fn delegate_url(
    canister: &str,
    local_host: Option<&str>,
    domain: &str,
    principal: &str,
) -> String {
    let base = match local_host {
        None => format!("https://{canister}.icp.net"),
        Some(h) => format!("http://{canister}.{h}"),
    };
    format!("{base}/#/delegate/{domain}/{principal}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn principal_is_stable() {
        let seed = [7u8; 32];
        let a = identity_from_seed(&seed).sender().unwrap();
        let b = identity_from_seed(&seed).sender().unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn random_seeds_differ() {
        assert_ne!(new_seed().unwrap(), new_seed().unwrap());
    }

    #[test]
    fn key_file_round_trip() {
        let dir = std::env::temp_dir().join(format!("taggr-id-{}", std::process::id()));
        let path = dir.join("session");
        let a = principal_of(&load_or_create(&path).unwrap());
        let b = principal_of(&load_or_create(&path).unwrap());
        assert_eq!(a, b);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn domain_choice() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            delegation_domain("a.net", &l(&["x", "a.net", "localhost"])),
            "a.net"
        );
        assert_eq!(
            delegation_domain("a.net", &l(&["x", "localhost"])),
            "localhost"
        );
        assert_eq!(delegation_domain("a.net", &l(&["x", "y"])), "x");
        assert_eq!(delegation_domain("a.net", &l(&[])), "a.net");
    }

    #[test]
    fn urls() {
        assert_eq!(
            delegate_url("c-ai", None, "localhost", "p-q"),
            "https://c-ai.icp.net/#/delegate/localhost/p-q"
        );
        assert_eq!(
            delegate_url("c-ai", Some("localhost:8080"), "localhost", "p-q"),
            "http://c-ai.localhost:8080/#/delegate/localhost/p-q"
        );
    }
}
