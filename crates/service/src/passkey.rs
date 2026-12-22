//! WebAuthn for one purpose: an operator signs in with a passkey (ES256, user verification
//! required). Pure functions, no database: they build the options a browser needs and check
//! what the browser answers. Only the format "none" is accepted for a registration, because
//! nothing is asked about the make of the device.

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD as B64};
use ciborium::Value as Cbor;
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// The page the operator signs in on: the origin as the browser writes it, and its host as the
/// relying party id.
#[derive(Debug, Clone)]
pub struct Origin {
    pub origin: String,
    pub rp_id: String,
}

impl Origin {
    /// `https://host[:port]`, or `http://localhost[:port]` to try it out on one machine.
    pub fn parse(origin: &str) -> Result<Self, String> {
        let fail = || {
            format!(
                "TORWACHE_ADMIN_ORIGIN \"{origin}\" must look like https://torwache.example.org \
                 (a host, no path; http only for localhost)"
            )
        };
        let (scheme, rest) = origin.split_once("://").ok_or_else(fail)?;
        let (host, port) = match rest.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (rest, None),
        };
        let host_ok = !host.is_empty()
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
        let port_ok = port.is_none_or(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
        let scheme_ok = scheme == "https" || (scheme == "http" && host == "localhost");
        if !(host_ok && port_ok && scheme_ok) {
            return Err(fail());
        }
        Ok(Self {
            origin: origin.to_string(),
            rp_id: host.to_ascii_lowercase(),
        })
    }

    pub fn secure(&self) -> bool {
        self.origin.starts_with("https://")
    }
}

pub fn b64(bytes: &[u8]) -> String {
    B64.encode(bytes)
}

pub(crate) fn unb64(text: &str) -> Result<Vec<u8>, String> {
    B64.decode(text).map_err(|_| "not base64url".to_string())
}

/// What a browser takes for `navigator.credentials.create`, in the JSON form of
/// `PublicKeyCredential.parseCreationOptionsFromJSON`.
pub fn creation_options(
    origin: &Origin,
    label: &str,
    user_id: &[u8],
    challenge: &[u8],
    existing: &[String],
) -> Value {
    json!({
        "rp": {"id": origin.rp_id, "name": "torwache"},
        "user": {"id": b64(user_id), "name": label, "displayName": label},
        "challenge": b64(challenge),
        "pubKeyCredParams": [{"type": "public-key", "alg": -7}],
        "timeout": 300_000,
        "attestation": "none",
        "excludeCredentials": existing.iter()
            .map(|id| json!({"type": "public-key", "id": id}))
            .collect::<Vec<_>>(),
        "authenticatorSelection": {
            "residentKey": "required",
            "requireResidentKey": true,
            "userVerification": "required",
        },
    })
}

/// What a browser takes for `navigator.credentials.get`; any passkey of this site may answer.
pub fn request_options(origin: &Origin, challenge: &[u8]) -> Value {
    json!({
        "rpId": origin.rp_id,
        "challenge": b64(challenge),
        "timeout": 300_000,
        "userVerification": "required",
        "allowCredentials": [],
    })
}

/// A passkey as a registration hands it over.
#[derive(Debug)]
pub struct Registered {
    /// Credential id, base64url.
    pub id: String,
    /// SEC1, uncompressed.
    pub public_key: Vec<u8>,
    pub sign_count: u32,
}

const USER_PRESENT: u8 = 0x01;
const USER_VERIFIED: u8 = 0x04;
const ATTESTED: u8 = 0x40;

fn text<'a>(value: &'a Value, path: &[&str]) -> Result<&'a str, String> {
    let mut at = value;
    for key in path {
        at = &at[key];
    }
    at.as_str()
        .ok_or_else(|| format!("{} is missing", path.join(".")))
}

/// Checks the part every answer has: type, challenge and origin of the signed client data.
fn client_data(
    origin: &Origin,
    credential: &Value,
    kind: &str,
    challenge: &[u8],
) -> Result<Vec<u8>, String> {
    let raw = unb64(text(credential, &["response", "clientDataJSON"])?)?;
    let data: Value = serde_json::from_slice(&raw).map_err(|_| "client data is not JSON")?;
    if data["type"] != kind {
        return Err("wrong type of answer".into());
    }
    if data["challenge"] != b64(challenge).as_str() {
        return Err("wrong challenge".into());
    }
    if data["origin"] != origin.origin.as_str() {
        return Err("answer from another page".into());
    }
    if data["crossOrigin"] == true {
        return Err("answer from a frame".into());
    }
    Ok(raw)
}

/// The fixed part of authenticator data: checks the site hash and the flags, gives the counter.
fn authenticator_data<'a>(
    origin: &Origin,
    data: &'a [u8],
    must_have: u8,
) -> Result<(u32, &'a [u8]), String> {
    if data.len() < 37 {
        return Err("authenticator data is too short".into());
    }
    if data[..32] != Sha256::digest(origin.rp_id.as_bytes())[..] {
        return Err("answer for another site".into());
    }
    if data[32] & must_have != must_have {
        return Err("the person was not verified at the device".into());
    }
    let count = u32::from_be_bytes([data[33], data[34], data[35], data[36]]);
    Ok((count, &data[37..]))
}

fn cose_key(item: &Cbor) -> Result<Vec<u8>, String> {
    let Cbor::Map(entries) = item else {
        return Err("the key is not a map".into());
    };
    let field = |label: i64| {
        entries
            .iter()
            .find(|(k, _)| matches!(k, Cbor::Integer(i) if i128::from(*i) == i128::from(label)))
            .map(|(_, v)| v)
    };
    let number = |label| match field(label) {
        Some(Cbor::Integer(i)) => i64::try_from(i128::from(*i)).ok(),
        _ => None,
    };
    let bytes = |label| match field(label) {
        Some(Cbor::Bytes(b)) if b.len() == 32 => Some(b.clone()),
        _ => None,
    };
    // EC2, ES256, P-256
    if (number(1), number(3), number(-1)) != (Some(2), Some(-7), Some(1)) {
        return Err("only ES256 passkeys are supported".into());
    }
    let (Some(x), Some(y)) = (bytes(-2), bytes(-3)) else {
        return Err("the key is incomplete".into());
    };
    let mut point = vec![4];
    point.extend(x);
    point.extend(y);
    VerifyingKey::from_sec1_bytes(&point).map_err(|_| "the key is not on the curve")?;
    Ok(point)
}

pub fn verify_registration(
    origin: &Origin,
    challenge: &[u8],
    credential: &Value,
) -> Result<Registered, String> {
    client_data(origin, credential, "webauthn.create", challenge)?;
    let object = unb64(text(credential, &["response", "attestationObject"])?)?;
    let object: Cbor =
        ciborium::from_reader(object.as_slice()).map_err(|_| "attestation is not CBOR")?;
    let Cbor::Map(entries) = object else {
        return Err("attestation is not a map".into());
    };
    let get = |name: &str| {
        entries
            .iter()
            .find(|(k, _)| matches!(k, Cbor::Text(t) if t == name))
            .map(|(_, v)| v)
    };
    if !matches!(get("fmt"), Some(Cbor::Text(f)) if f == "none") {
        return Err("only attestation \"none\" is accepted".into());
    }
    let Some(Cbor::Bytes(data)) = get("authData") else {
        return Err("authData is missing".into());
    };
    let (sign_count, attested) =
        authenticator_data(origin, data, USER_PRESENT | USER_VERIFIED | ATTESTED)?;
    // aaguid (16), length of the id (2), id, key
    if attested.len() < 18 {
        return Err("no credential in the answer".into());
    }
    let id_length = usize::from(u16::from_be_bytes([attested[16], attested[17]]));
    let rest = &attested[18..];
    if !(16..=1023).contains(&id_length) || rest.len() < id_length {
        return Err("the credential id has a wrong length".into());
    }
    let (id, key) = rest.split_at(id_length);
    // the key is the first item; extensions may follow
    let key: Cbor = ciborium::from_reader(key).map_err(|_| "the key is not CBOR")?;
    let id = b64(id);
    if id != text(credential, &["id"])? {
        return Err("the credential id does not match".into());
    }
    Ok(Registered {
        id,
        public_key: cose_key(&key)?,
        sign_count,
    })
}

/// Checks a login. `stored_count` is what the passkey said last time; a counter that does not
/// grow means a copy of the passkey (some passkeys always say 0, those are let through).
pub fn verify_assertion(
    origin: &Origin,
    challenge: &[u8],
    credential: &Value,
    public_key: &[u8],
    stored_count: u32,
) -> Result<u32, String> {
    let client = client_data(origin, credential, "webauthn.get", challenge)?;
    let data = unb64(text(credential, &["response", "authenticatorData"])?)?;
    let (count, _) = authenticator_data(origin, &data, USER_PRESENT | USER_VERIFIED)?;
    if (count != 0 || stored_count != 0) && count <= stored_count {
        return Err("the counter did not grow".into());
    }
    let key = VerifyingKey::from_sec1_bytes(public_key).map_err(|_| "stored key is damaged")?;
    let signature = unb64(text(credential, &["response", "signature"])?)?;
    let signature = Signature::from_der(&signature).map_err(|_| "the signature is damaged")?;
    // some devices sign with the larger of the two equal values
    let signature = signature.normalize_s();
    let mut signed = data;
    signed.extend(Sha256::digest(&client));
    key.verify(&signed, &signature)
        .map_err(|_| "the signature does not match")?;
    Ok(count)
}
