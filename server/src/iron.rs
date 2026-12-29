//! Port of iron-session v8 / iron-webcrypto `seal` and `unseal`, so cookies
//! issued by the old Next.js app stay valid and new ones look the same.
//!
//! Seal format: `Fe26.2*<pwId>*<encSalt>*<ivB64>*<cipherB64>*<expMs>*<hmacSalt>*<hmacB64>~2`
//! Keys: PBKDF2-HMAC-SHA1(password, salt-as-utf8, 1 iteration, 32 bytes) for
//! both AES-256-CBC and HMAC-SHA256.

use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use rand::RngCore;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use subtle::ConstantTimeEq;

type Aes256CbcDec = cbc::Decryptor<aes::Aes256>;
type Aes256CbcEnc = cbc::Encryptor<aes::Aes256>;

const MAC_PREFIX: &str = "Fe26.2";
const TIMESTAMP_SKEW_MS: i64 = 60_000;

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SessionData {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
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

fn random_hex_salt() -> String {
    let mut b = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut b);
    hex::encode(b)
}

/// Seal `data` the way iron-session's `sealData` does (password id "1",
/// expiry `now + ttl`).
pub fn seal(data: &SessionData, password: &str, now_ms: i64, ttl_ms: i64) -> String {
    let json = serde_json::to_vec(data).expect("session serializes");
    let enc_salt = random_hex_salt();
    let mut iv = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut iv);
    let key = derive_key(password, &enc_salt);
    let cipher = Aes256CbcEnc::new_from_slices(&key, &iv).expect("key/iv sizes").encrypt_padded_vec_mut::<Pkcs7>(&json);
    let iv_b64 = URL_SAFE_NO_PAD.encode(iv);
    let cipher_b64 = URL_SAFE_NO_PAD.encode(cipher);
    let expiration = if ttl_ms > 0 { (now_ms + ttl_ms).to_string() } else { String::new() };
    let mac_base = format!("{MAC_PREFIX}*1*{enc_salt}*{iv_b64}*{cipher_b64}*{expiration}");
    let hmac_salt = random_hex_salt();
    let mut h = <Hmac<Sha256> as Mac>::new_from_slice(&derive_key(password, &hmac_salt)).expect("any key length");
    h.update(mac_base.as_bytes());
    let mac = URL_SAFE_NO_PAD.encode(h.finalize().into_bytes());
    format!("{mac_base}*{hmac_salt}*{mac}~2")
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

    #[test]
    fn seal_round_trips_and_expires() {
        let d = SessionData { user_id: Some("u9".into()), user_name: Some("Tor".into()), role: Some("friend".into()), santa_key: None };
        let sealed = seal(&d, PW, 1_000_000, 10_000);
        assert!(sealed.starts_with("Fe26.2*1*") && sealed.ends_with("~2"));
        let back = unseal(&sealed, PW, 1_000_000).expect("round trip");
        assert_eq!(back.user_name.as_deref(), Some("Tor"));
        assert!(back.santa_key.is_none());
        assert!(unseal(&sealed, PW, 1_000_000 + 10_000 + 60_001).is_none());
        // key order and omission match iron-session's JSON.stringify
        assert_eq!(serde_json::to_string(&d).unwrap(), r#"{"userId":"u9","userName":"Tor","role":"friend"}"#);
    }
}
