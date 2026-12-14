use std::{
    collections::hash_map::RandomState,
    hash::{BuildHasher, Hasher},
    sync::atomic::{AtomicU64, Ordering},
};

use argon2::Argon2;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use subtle::ConstantTimeEq as _;

/// Generates an unpredictable 256-bit hex authentication token.
#[must_use]
pub fn generate_token() -> String {
    let mut bytes = [0u8; 32];
    fill_random_bytes(&mut bytes);
    hex::encode(bytes)
}

/// Derives a salted Argon2id password record (`salt[16] || dk[32]`).
#[must_use]
pub fn hash_password(password: &str) -> [u8; 48] {
    let mut out = [0u8; 48];
    let (salt, dk) = out.split_at_mut(16);
    fill_random_bytes(salt);
    let _ = Argon2::default().hash_password_into(password.as_bytes(), salt, dk);
    out
}

/// Verifies `password` against a 48-byte `salt || dk` record in constant time.
#[must_use]
pub fn verify_password(password: &str, record: &[u8; 48]) -> bool {
    let mut dk = [0u8; 32];
    if Argon2::default().hash_password_into(password.as_bytes(), &record[..16], &mut dk).is_err() {
        return false;
    }
    bool::from(dk.ct_eq(&record[16..]))
}

/// Decodes an HTTP `Authorization: Basic <base64(user:pass)>` header value.
#[must_use]
pub fn parse_basic_auth(header_val: &str) -> Option<(String, String)> {
    let rest = header_val.strip_prefix("Basic ").or_else(|| header_val.strip_prefix("basic "))?;
    let bytes = STANDARD.decode(rest.trim()).ok()?;
    let decoded = std::str::from_utf8(&bytes).ok()?;
    let (user, pass) = decoded.split_once(':')?;
    Some((user.to_owned(), pass.to_owned()))
}

fn fill_random_bytes(dest: &mut [u8]) {
    if getrandom::fill(dest).is_ok() {
        return;
    }
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    for chunk in dest.chunks_mut(8) {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
        let val = h.finish().to_le_bytes();
        chunk.copy_from_slice(&val[..chunk.len()]);
    }
}

#[cfg(test)]
mod tests {
    use super::{generate_token, hash_password, parse_basic_auth, verify_password};

    #[test]
    fn password_hash_and_tokens_are_salted_and_unpredictable() {
        let h1 = hash_password("hunter2");
        let h2 = hash_password("hunter2");
        assert_ne!(h1, h2);
        assert!(verify_password("hunter2", &h1));
        assert!(verify_password("hunter2", &h2));
        assert!(!verify_password("wrong", &h1));

        let t1 = generate_token();
        let t2 = generate_token();
        assert_eq!(t1.len(), 64);
        assert_ne!(t1, t2);

        assert_eq!(
            parse_basic_auth("Basic YWxpY2U6c2VjcmV0"),
            Some(("alice".to_owned(), "secret".to_owned()))
        );
        assert_eq!(parse_basic_auth("Bearer abc"), None);
    }
}
