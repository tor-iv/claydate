//! Read-only port of iron-session v8 / iron-webcrypto `unseal`.
//!
//! The Next.js app still *writes* the `claydate-session` cookie (it owns the
//! login redirect flow); this side only verifies and decrypts it so every API
//! call is authenticated by the same cookie the browser already holds.
//!
//! Seal format: `Fe26.2*<pwId>*<encSalt>*<ivB64>*<cipherB64>*<expMs>*<hmacSalt>*<hmacB64>~2`
//! Keys: PBKDF2-HMAC-SHA1(password, salt-as-utf8, 1 iteration, 32 bytes) for
//! both AES-256-CBC and HMAC-SHA256.

use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, Mac};
use serde::Deserialize;
use sha2::Sha256;
use subtle::ConstantTimeEq;

type Aes256CbcDec = cbc::Decryptor<aes::Aes256>;

const MAC_PREFIX: &str = "Fe26.2";
const TIMESTAMP_SKEW_MS: i64 = 60_000;

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SessionData {
    pub user_id: Option<String>,
    pub user_name: Option<String>,
    pub role: Option<String>,
    pub santa_key: Option<String>,
}

fn derive_key(password: &str, salt: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password.as_bytes(), salt.as_bytes(), 1, &mut out);
    out
}

/// Returns `None` for anything that is not a valid, unexpired seal made with
/// `password` (iron-session treats those as an empty session too).
pub fn unseal(sealed: &str, password: &str, now_ms: i64) -> Option<SessionData> {
    let (body, version) = match sealed.split_once('~') {
        Some((b, v)) => (b, v.parse::<u32>().ok()),
        None => (sealed, None),
    };
    let parts: Vec<&str> = body.split('*').collect();
    if parts.len() != 8 || parts[0] != MAC_PREFIX {
        return None;
    }
    let (pw_id, enc_salt, iv_b64, cipher_b64, expiration, hmac_salt, mac) =
        (parts[1], parts[2], parts[3], parts[4], parts[5], parts[6], parts[7]);
    // iron-session stores a single password under id "1"; seals without an id
    // map to "default", which we don't issue.
    if !pw_id.is_empty() && pw_id != "1" {
        return None;
    }
    if !expiration.is_empty() {
        let exp: i64 = expiration.parse().ok()?;
        if exp <= now_ms - TIMESTAMP_SKEW_MS {
            return None;
        }
    }

    let mac_base = format!("{MAC_PREFIX}*{pw_id}*{enc_salt}*{iv_b64}*{cipher_b64}*{expiration}");
    let mac_key = derive_key(password, hmac_salt);
    let mut h = <Hmac<Sha256> as Mac>::new_from_slice(&mac_key).ok()?;
    h.update(mac_base.as_bytes());
    let expected = URL_SAFE_NO_PAD.encode(h.finalize().into_bytes());
    if !bool::from(expected.as_bytes().ct_eq(mac.as_bytes())) {
        return None;
    }

    let iv = URL_SAFE_NO_PAD.decode(iv_b64).ok()?;
    let mut buf = URL_SAFE_NO_PAD.decode(cipher_b64).ok()?;
    let key = derive_key(password, enc_salt);
    let plain = Aes256CbcDec::new_from_slices(&key, &iv)
        .ok()?
        .decrypt_padded_mut::<Pkcs7>(&mut buf)
        .ok()?;
    let value: serde_json::Value = serde_json::from_slice(plain).ok()?;
    // Pre-v2 iron-session tokens nested the data under `persistent`.
    let value = if version == Some(2) {
        value
    } else {
        value.get("persistent").cloned().unwrap_or_default()
    };
    serde_json::from_value(value).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PW: &str = "test-secret-that-is-at-least-32-chars-long";
    // Produced by iron-session 8.0.4 `sealData({userId:"u1",userName:"Maya",role:"guest",santaKey:"abc"}, {password: PW, ttl: 0})`
    // (see server/tests/gen-seal.mjs). ttl 0 = no expiry so the vector never goes stale.
    const SEALED: &str = include_str!("../tests/fixtures/seal.txt");

    #[test]
    fn unseals_iron_session_cookie() {
        let s = unseal(SEALED.trim(), PW, 1_700_000_000_000).expect("valid seal");
        assert_eq!(s.user_id.as_deref(), Some("u1"));
        assert_eq!(s.user_name.as_deref(), Some("Maya"));
        assert_eq!(s.role.as_deref(), Some("guest"));
        assert_eq!(s.santa_key.as_deref(), Some("abc"));
    }

    #[test]
    fn rejects_wrong_password_and_tampering() {
        assert!(unseal(SEALED.trim(), "another-secret-that-is-at-least-32-chars", 0).is_none());
        let tampered = SEALED.trim().replacen("Fe26.2*1*", "Fe26.2*1*0", 1);
        assert!(unseal(&tampered, PW, 0).is_none());
        assert!(unseal("garbage", PW, 0).is_none());
    }
}
