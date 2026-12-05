//! Personal identity kept apart from research data (`identity_map`, issue #267).
//!
//! * The Google account is found by the SHA-256 of its `sub`, with no key: sign-in keeps working
//!   even when `IDENTITY_KEY` is lost or wrong.
//! * Emails are AES-256-GCM encrypted with `IDENTITY_KEY`, a fresh random nonce each time. Only
//!   the PI's account list ever decrypts them. They never go to `usage_logs`, research events,
//!   the research dashboard or the server log.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use rand::RngCore;

/// Leading byte of a stored ciphertext, so a later key or format can sit next to this one.
const FORMAT_V1: u8 = 1;
const NONCE_LEN: usize = 12;
/// Longest Email accepted anywhere (RFC 5321's path limit).
pub const EMAIL_MAX: usize = 254;

/// The 32-byte `IDENTITY_KEY`. Never printed.
#[derive(Clone)]
pub struct IdentityKey([u8; 32]);

impl std::fmt::Debug for IdentityKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("IdentityKey(..)")
    }
}

impl IdentityKey {
    /// 32 bytes written as 64 hex digits or as base64 (`openssl rand -base64 32`).
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        let bytes = if raw.len() == 64 && raw.bytes().all(|b| b.is_ascii_hexdigit()) {
            hex::decode(raw).ok()?
        } else {
            base64::engine::general_purpose::STANDARD
                .decode(raw)
                .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(raw))
                .ok()?
        };
        Some(Self(bytes.try_into().ok()?))
    }

    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// A separate 32-byte key for `label` (HMAC-SHA256 of the label), e.g. for signing the
    /// Google sign-in cookie, so the encryption key itself is used for one thing only.
    pub fn derive(&self, label: &str) -> [u8; 32] {
        use hmac::{Hmac, Mac};
        let mut mac = <Hmac<sha2::Sha256> as Mac>::new_from_slice(&self.0)
            .expect("HMAC takes a key of any size");
        mac.update(label.as_bytes());
        mac.finalize().into_bytes().into()
    }

    fn cipher(&self) -> Aes256Gcm {
        Aes256Gcm::new_from_slice(&self.0).expect("AES-256 takes a 32-byte key")
    }

    /// `FORMAT_V1 || nonce || ciphertext+tag`.
    pub fn encrypt(&self, plain: &str) -> Vec<u8> {
        let mut nonce = [0u8; NONCE_LEN];
        rand::rngs::OsRng.fill_bytes(&mut nonce);
        let sealed = self
            .cipher()
            .encrypt(Nonce::from_slice(&nonce), plain.as_bytes())
            .expect("AES-GCM encryption of a short text cannot fail");
        let mut out = Vec::with_capacity(1 + NONCE_LEN + sealed.len());
        out.push(FORMAT_V1);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&sealed);
        out
    }

    /// None when the bytes were not sealed with this key (or are not ours at all).
    pub fn decrypt(&self, stored: &[u8]) -> Option<String> {
        let (&format, rest) = stored.split_first()?;
        if format != FORMAT_V1 || rest.len() < NONCE_LEN {
            return None;
        }
        let (nonce, sealed) = rest.split_at(NONCE_LEN);
        let plain = self
            .cipher()
            .decrypt(Nonce::from_slice(nonce), sealed)
            .ok()?;
        String::from_utf8(plain).ok()
    }
}

/// How a Google account is looked up: SHA-256 hex of its `sub`.
pub fn sub_hash(sub: &str) -> String {
    crate::auth::sha256_hex(sub)
}

/// Emails compare case-insensitively (Google's own addresses are case-insensitive).
pub fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}

/// An Email the PI typed: trimmed and lowercased, or None when it does not look like one.
pub fn clean_email(raw: &str) -> Option<String> {
    let email = normalize_email(raw);
    let (local, domain) = email.split_once('@')?;
    let ok = !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains('@')
        && email.chars().count() <= EMAIL_MAX
        && !email.chars().any(|c| c.is_whitespace() || c.is_control());
    ok.then_some(email)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(byte: u8) -> IdentityKey {
        IdentityKey::from_bytes([byte; 32])
    }

    #[test]
    fn round_trip_with_a_fresh_nonce_each_time() {
        let k = key(7);
        let a = k.encrypt("teacher@example.com");
        let b = k.encrypt("teacher@example.com");
        assert_ne!(a, b, "random nonce");
        assert!(!String::from_utf8_lossy(&a).contains("teacher"));
        assert_eq!(k.decrypt(&a).as_deref(), Some("teacher@example.com"));
        assert_eq!(k.decrypt(&b).as_deref(), Some("teacher@example.com"));
    }

    #[test]
    fn another_key_or_damaged_bytes_do_not_decrypt() {
        let sealed = key(1).encrypt("a@b.tw");
        assert_eq!(key(2).decrypt(&sealed), None);
        let mut damaged = sealed.clone();
        *damaged.last_mut().unwrap() ^= 1;
        assert_eq!(key(1).decrypt(&damaged), None);
        assert_eq!(key(1).decrypt(b""), None);
        assert_eq!(key(1).decrypt(b"secret"), None);
    }

    #[test]
    fn the_key_is_hex_or_base64_of_32_bytes() {
        let hex_key = "00".repeat(32);
        assert!(IdentityKey::parse(&hex_key).is_some());
        let b64 = base64::engine::general_purpose::STANDARD.encode([9u8; 32]);
        let parsed = IdentityKey::parse(&format!(" {b64}\n")).unwrap();
        assert_eq!(
            parsed.decrypt(&key(9).encrypt("x@y.z")).as_deref(),
            Some("x@y.z")
        );
        assert!(IdentityKey::parse("short").is_none());
        assert!(IdentityKey::parse(&"00".repeat(31)).is_none());
        let b64_16 = base64::engine::general_purpose::STANDARD.encode([9u8; 16]);
        assert!(IdentityKey::parse(&b64_16).is_none());
        assert_eq!(format!("{parsed:?}"), "IdentityKey(..)");
    }

    #[test]
    fn emails_are_cleaned() {
        assert_eq!(
            clean_email("  Teacher.Lin@Gmail.com ").as_deref(),
            Some("teacher.lin@gmail.com")
        );
        for bad in [
            "", "no-at", "@x.tw", "a@", "a@tw", "a@.tw", "a@x.", "a b@x.tw", "a@b@x.tw",
        ] {
            assert_eq!(clean_email(bad), None, "{bad}");
        }
        assert!(clean_email(&format!("{}@x.tw", "a".repeat(260))).is_none());
    }

    #[test]
    fn the_sub_hash_is_stable_and_not_the_sub() {
        assert_eq!(sub_hash("1234"), sub_hash("1234"));
        assert_ne!(sub_hash("1234"), sub_hash("1235"));
        assert!(!sub_hash("1234").contains("1234"));
        assert_eq!(sub_hash("1234").len(), 64);
    }
}
