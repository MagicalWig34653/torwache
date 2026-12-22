//! Secrets of integrations made by the service: stored encrypted (AES-256-GCM) with a key that
//! comes from the signing key, so that a copy of the database alone reveals nothing.

use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

/// Prefix of a generated secret, so that an operator recognises it.
const PREFIX: &str = "tws_";

pub struct Sealer(RandomizedNonceKey);

/// A new random secret.
pub fn generate() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("system randomness");
    format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes))
}

impl Sealer {
    pub fn new(signing_key: &[u8]) -> Self {
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(signing_key)
            .expect("HMAC takes a key of any length");
        mac.update(b"torwache integration secrets v1");
        let key = mac.finalize().into_bytes();
        Self(RandomizedNonceKey::new(&AES_256_GCM, &key).expect("a 32 byte key"))
    }

    /// Bound to the integration: a row moved to another one does not open.
    pub fn seal(&self, name: &str, secret: &str) -> Vec<u8> {
        let mut data = secret.as_bytes().to_vec();
        let nonce = self
            .0
            .seal_in_place_append_tag(Aad::from(name.as_bytes()), &mut data)
            .expect("encryption of a short text");
        let mut sealed = nonce.as_ref().to_vec();
        sealed.append(&mut data);
        sealed
    }

    pub fn open(&self, name: &str, sealed: &[u8]) -> Option<Vec<u8>> {
        let (nonce, data) = sealed.split_first_chunk::<NONCE_LEN>()?;
        let mut data = data.to_vec();
        let plain = self
            .0
            .open_in_place(
                Nonce::from(nonce),
                Aad::from(name.as_bytes()),
                &mut data,
            )
            .ok()?;
        Some(plain.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_with_the_same_key_and_name() {
        let sealer = Sealer::new(b"0123456789012345678901234567890x");
        let sealed = sealer.seal("shop", "secret");
        assert_eq!(sealer.open("shop", &sealed).unwrap(), b"secret");
        assert!(sealer.open("other", &sealed).is_none());
        let other = Sealer::new(b"another key 0123456789012345678901");
        assert!(other.open("shop", &sealed).is_none());
    }
}
