//! A passkey in software, as a browser and a phone would answer: it creates a credential and
//! signs logins. Invented keys only.

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD as B64};
use ciborium::Value as Cbor;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub struct Authenticator {
    key: SigningKey,
    pub id: Vec<u8>,
    pub rp_id: String,
    /// What the browser puts into the signed data: the page the person is on.
    pub origin: String,
    pub counter: u32,
}

fn b64(bytes: &[u8]) -> String {
    B64.encode(bytes)
}

impl Authenticator {
    pub fn new(seed: u8, rp_id: &str, origin: &str) -> Self {
        Self {
            key: SigningKey::from_slice(&[seed; 32]).unwrap(),
            id: vec![seed; 20],
            rp_id: rp_id.into(),
            origin: origin.into(),
            counter: 0,
        }
    }

    fn client_data(&self, kind: &str, options: &Value) -> Vec<u8> {
        json!({
            "type": kind,
            "challenge": options["challenge"],
            "origin": self.origin,
            "crossOrigin": false,
        })
        .to_string()
        .into_bytes()
    }

    fn authenticator_data(&self, flags: u8, attested: &[u8]) -> Vec<u8> {
        let mut data = Sha256::digest(self.rp_id.as_bytes()).to_vec();
        data.push(flags);
        data.extend(self.counter.to_be_bytes());
        data.extend(attested);
        data
    }

    fn credential(&self, response: Value) -> Value {
        json!({"id": b64(&self.id), "rawId": b64(&self.id), "type": "public-key",
               "response": response})
    }

    /// The answer to the options of a registration.
    pub fn create(&mut self, options: &Value) -> Value {
        let point = self.key.verifying_key().to_sec1_point(false);
        let int = |n: i64| Cbor::Integer(n.into());
        let cose = Cbor::Map(vec![
            (int(1), int(2)),
            (int(3), int(-7)),
            (int(-1), int(1)),
            (int(-2), Cbor::Bytes(point.x().unwrap().to_vec())),
            (int(-3), Cbor::Bytes(point.y().unwrap().to_vec())),
        ]);
        let mut attested = vec![0u8; 16];
        attested.extend((self.id.len() as u16).to_be_bytes());
        attested.extend(&self.id);
        ciborium::into_writer(&cose, &mut attested).unwrap();
        // user present, user verified, attested credential data
        let auth_data = self.authenticator_data(0x45, &attested);
        let object = Cbor::Map(vec![
            (Cbor::Text("fmt".into()), Cbor::Text("none".into())),
            (Cbor::Text("attStmt".into()), Cbor::Map(Vec::new())),
            (Cbor::Text("authData".into()), Cbor::Bytes(auth_data)),
        ]);
        let mut bytes = Vec::new();
        ciborium::into_writer(&object, &mut bytes).unwrap();
        self.credential(json!({
            "clientDataJSON": b64(&self.client_data("webauthn.create", options)),
            "attestationObject": b64(&bytes),
        }))
    }

    /// The answer to the options of a login; every login counts one up.
    pub fn get(&mut self, options: &Value) -> Value {
        self.counter += 1;
        self.sign(options, 0x05)
    }

    /// Like [`Self::get`], with flags of the caller (for example without user verification).
    pub fn sign(&self, options: &Value, flags: u8) -> Value {
        let client_data = self.client_data("webauthn.get", options);
        let auth_data = self.authenticator_data(flags, &[]);
        let mut signed = auth_data.clone();
        signed.extend(Sha256::digest(&client_data));
        let signature: Signature = self.key.sign(&signed);
        self.credential(json!({
            "clientDataJSON": b64(&client_data),
            "authenticatorData": b64(&auth_data),
            "signature": b64(signature.to_der().as_bytes()),
            "userHandle": null,
        }))
    }
}
