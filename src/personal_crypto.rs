//! App-level encryption. Only an authorized Worker with the KEK ring can unwrap
//! per-journal keys. Never log inputs, keys or crypto errors.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use web_sys::{AesGcmParams, Crypto, CryptoKey, SubtleCrypto};
use worker::{
    js_sys::{Array, Object, Reflect, Uint8Array},
    wasm_bindgen::{JsCast, JsValue},
    wasm_bindgen_futures::JsFuture,
    Env, Error, Result,
};

fn fail() -> Error {
    Error::RustError("Personal journal encryption unavailable or invalid".into())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ring {
    active: String,
    keys: BTreeMap<String, String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wrapped {
    v: String,
    nonce: String,
    ct: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    id: String,
    schema: String,
    nonce: String,
    ct: String,
}
const SCHEMA: &str = "awg-personal-a256gcm-v1";
pub struct KeyRing {
    active: String,
    keys: BTreeMap<String, [u8; 32]>,
}
impl KeyRing {
    fn parse(raw: &str) -> Result<Self> {
        let ring: Ring = serde_json::from_str(raw).map_err(|_| fail())?;
        if ring.keys.is_empty() || ring.keys.len() > 16 {
            return Err(fail());
        }
        let keys = ring
            .keys
            .iter()
            .map(|(v, k)| {
                if v.is_empty()
                    || v.len() > 32
                    || !v
                        .bytes()
                        .all(|x| x.is_ascii_alphanumeric() || x == b'-' || x == b'_')
                {
                    return Err(fail());
                }
                let b = URL_SAFE_NO_PAD.decode(k).map_err(|_| fail())?;
                let array: [u8; 32] = b.try_into().map_err(|_| fail())?;
                Ok((v.clone(), array))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        if !keys.contains_key(&ring.active) {
            return Err(fail());
        }
        Ok(Self {
            active: ring.active,
            keys,
        })
    }
    pub fn from_env(env: &Env) -> Result<Self> {
        Self::parse(
            &env.secret("AWG_PERSONAL_KEK_RING")
                .map_err(|_| fail())?
                .to_string(),
        )
    }
    pub async fn create(&self, owner: &str, journal: &str) -> Result<String> {
        let mut raw = [0u8; 32];
        getrandom::getrandom(&mut raw).map_err(|_| fail())?;
        let aad = wrap_aad(owner, journal, &self.active);
        let (nonce, ct) = seal(self.keys.get(&self.active).ok_or_else(fail)?, &aad, &raw).await?;
        serde_json::to_string(&Wrapped {
            v: self.active.clone(),
            nonce,
            ct,
        })
        .map_err(|_| fail())
    }
    pub async fn open(&self, owner: &str, journal: &str, wrapped: &str) -> Result<JournalKey> {
        let w: Wrapped = serde_json::from_str(wrapped).map_err(|_| fail())?;
        let key = self.keys.get(&w.v).ok_or_else(fail)?;
        let raw = open(key, &wrap_aad(owner, journal, &w.v), &w.nonce, &w.ct).await?;
        let dek: [u8; 32] = raw.try_into().map_err(|_| fail())?;
        Ok(JournalKey {
            owner: owner.to_owned(),
            journal: journal.to_owned(),
            dek,
        })
    }
}
/// Ephemeral, fabricated-only runtime readiness exercise. No database access,
/// key bytes, wrapped material, or ciphertext escapes this function.
pub async fn readiness(env: &Env) -> Result<()> {
    let ring = KeyRing::from_env(env)?;
    let owner = "awg-crypto-readiness-fictional";
    let journal = "ephemeral";
    let id = "example";
    let time = "2026-12-31T00:00:00Z";
    let fixture = json!({"id":id,"fixture":"fictional readiness check"});
    let wrapped = ring.create(owner, journal).await?;
    let key = ring.open(owner, journal, &wrapped).await?;
    let envelope = key.seal_record(id, time, &fixture).await?;
    if key.open_record(id, time, &envelope).await? != fixture
        || ring.open("wrong-owner", journal, &wrapped).await.is_ok()
        || key.open_record(id, "wrong-time", &envelope).await.is_ok()
    {
        return Err(fail());
    }
    Ok(())
}
fn wrap_aad(owner: &str, journal: &str, v: &str) -> Vec<u8> {
    json!(["awg-personal-dek-wrap-v1", owner, journal, v])
        .to_string()
        .into_bytes()
}
pub struct JournalKey {
    owner: String,
    journal: String,
    dek: [u8; 32],
}
impl JournalKey {
    fn aad(&self, id: &str, time: &str) -> Vec<u8> {
        json!([SCHEMA, self.owner, self.journal, id, time])
            .to_string()
            .into_bytes()
    }
    pub async fn seal_record(&self, id: &str, time: &str, value: &Value) -> Result<String> {
        if value["id"] != id {
            return Err(fail());
        }
        let (nonce, ct) =
            seal(&self.dek, &self.aad(id, time), value.to_string().as_bytes()).await?;
        serde_json::to_string(&Envelope {
            id: id.to_owned(),
            schema: SCHEMA.to_owned(),
            nonce,
            ct,
        })
        .map_err(|_| fail())
    }
    pub async fn open_record(&self, id: &str, time: &str, wire: &str) -> Result<Value> {
        let e: Envelope = serde_json::from_str(wire).map_err(|_| fail())?;
        if e.id != id || e.schema != SCHEMA {
            return Err(fail());
        }
        let bytes = open(&self.dek, &self.aad(id, time), &e.nonce, &e.ct).await?;
        let v: Value = serde_json::from_slice(&bytes).map_err(|_| fail())?;
        if v["id"] != id {
            return Err(fail());
        }
        Ok(v)
    }
    pub async fn digest(&self, id: &str, canonical: &Value) -> Result<String> {
        // Domain-separated HMAC-derived key, not the AES key itself. Bind digest
        // to owner/journal/record to avoid correlation of equal health values.
        let mac_key = hmac(&self.dek, b"awg-personal-idempotency-key-v1").await?;
        let bytes = json!([
            "awg-personal-idempotency-v1",
            self.owner,
            self.journal,
            id,
            canonical
        ])
        .to_string();
        Ok(URL_SAFE_NO_PAD.encode(hmac(&mac_key, bytes.as_bytes()).await?))
    }
}
fn subtle() -> Result<SubtleCrypto> {
    let global = worker::js_sys::global();
    let crypto: Crypto = Reflect::get(&global, &JsValue::from_str("crypto"))
        .map_err(|_| fail())?
        .dyn_into()
        .map_err(|_| fail())?;
    Ok(crypto.subtle())
}
async fn aes(raw: &[u8], usage: &str) -> Result<CryptoKey> {
    let s = subtle()?;
    let key = Uint8Array::from(raw);
    let usages = Array::new();
    usages.push(&JsValue::from_str(usage));
    JsFuture::from(
        s.import_key_with_str("raw", key.unchecked_ref(), "AES-GCM", false, &usages)
            .map_err(|_| fail())?,
    )
    .await
    .map_err(|_| fail())?
    .dyn_into()
    .map_err(|_| fail())
}
fn params(nonce: &[u8], aad: &[u8]) -> Result<AesGcmParams> {
    if nonce.len() != 12 {
        return Err(fail());
    }
    let iv = Uint8Array::from(nonce);
    let associated = Uint8Array::from(aad);
    let p = AesGcmParams::new("AES-GCM", iv.unchecked_ref());
    p.set_additional_data(associated.unchecked_ref());
    p.set_tag_length(128);
    Ok(p)
}
async fn seal(key: &[u8], aad: &[u8], value: &[u8]) -> Result<(String, String)> {
    let mut nonce = [0u8; 12];
    getrandom::getrandom(&mut nonce).map_err(|_| fail())?;
    let s = subtle()?;
    let k = aes(key, "encrypt").await?;
    let out = JsFuture::from(
        s.encrypt_with_object_and_u8_array(&params(&nonce, aad)?.into(), &k, value)
            .map_err(|_| fail())?,
    )
    .await
    .map_err(|_| fail())?;
    Ok((
        URL_SAFE_NO_PAD.encode(nonce),
        URL_SAFE_NO_PAD.encode(Uint8Array::new(&out).to_vec()),
    ))
}
async fn open(key: &[u8], aad: &[u8], nonce: &str, ct: &str) -> Result<Vec<u8>> {
    let nonce = URL_SAFE_NO_PAD.decode(nonce).map_err(|_| fail())?;
    let ct = URL_SAFE_NO_PAD.decode(ct).map_err(|_| fail())?;
    if ct.len() < 16 || ct.len() > 65536 {
        return Err(fail());
    }
    let s = subtle()?;
    let k = aes(key, "decrypt").await?;
    let out = JsFuture::from(
        s.decrypt_with_object_and_u8_array(&params(&nonce, aad)?.into(), &k, &ct)
            .map_err(|_| fail())?,
    )
    .await
    .map_err(|_| fail())?;
    Ok(Uint8Array::new(&out).to_vec())
}
async fn hmac(raw: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    let s = subtle()?;
    let k = Uint8Array::from(raw);
    let alg = Object::new();
    Reflect::set(&alg, &"name".into(), &"HMAC".into()).map_err(|_| fail())?;
    Reflect::set(&alg, &"hash".into(), &"SHA-256".into()).map_err(|_| fail())?;
    let usages = Array::new();
    usages.push(&"sign".into());
    let key: CryptoKey = JsFuture::from(
        s.import_key_with_object("raw", k.unchecked_ref(), &alg, false, &usages)
            .map_err(|_| fail())?,
    )
    .await
    .map_err(|_| fail())?
    .dyn_into()
    .map_err(|_| fail())?;
    let out = JsFuture::from(
        s.sign_with_str_and_u8_array("HMAC", &key, data)
            .map_err(|_| fail())?,
    )
    .await
    .map_err(|_| fail())?;
    Ok(Uint8Array::new(&out).to_vec())
}
#[cfg(test)]
mod tests {
    use super::*;
    use wasm_bindgen_test::*;
    fn ring(byte: u8) -> KeyRing {
        KeyRing::parse(
            &json!({"active":"v1","keys":{"v1":URL_SAFE_NO_PAD.encode([byte;32])}}).to_string(),
        )
        .unwrap()
    }
    #[wasm_bindgen_test]
    async fn platform_crypto_roundtrip_tamper_and_context() {
        let ring1 = ring(7);
        let wrapped = ring1.create("owner-a", "journal-a").await.unwrap();
        assert!(ring(8)
            .open("owner-a", "journal-a", &wrapped)
            .await
            .is_err());
        assert!(ring1.open("owner-b", "journal-a", &wrapped).await.is_err());
        assert!(ring1.open("owner-a", "journal-b", &wrapped).await.is_err());
        let key = ring1.open("owner-a", "journal-a", &wrapped).await.unwrap();
        let payload =
            json!({"id":"r","resourceType":"Observation","valueString":"private health example"});
        let ct = key
            .seal_record("r", "2026-12-30T00:00:00Z", &payload)
            .await
            .unwrap();
        assert!(!ct.contains("private health example") && !ct.contains("Observation"));
        assert_ne!(
            ct,
            key.seal_record("r", "2026-12-30T00:00:00Z", &payload)
                .await
                .unwrap()
        );
        assert_eq!(
            key.open_record("r", "2026-12-30T00:00:00Z", &ct)
                .await
                .unwrap(),
            payload
        );
        assert!(key
            .open_record("r", "2026-12-31T00:00:00Z", &ct)
            .await
            .is_err());
        assert!(key
            .open_record("other", "2026-12-30T00:00:00Z", &ct)
            .await
            .is_err());
        let wrapped_b = ring1.create("owner-b", "journal-b").await.unwrap();
        let key_b = ring1
            .open("owner-b", "journal-b", &wrapped_b)
            .await
            .unwrap();
        assert!(key_b
            .open_record("r", "2026-12-30T00:00:00Z", &ct)
            .await
            .is_err());
        let mut e: Envelope = serde_json::from_str(&ct).unwrap();
        let mut bytes = URL_SAFE_NO_PAD.decode(&e.ct).unwrap();
        bytes[0] ^= 1;
        e.ct = URL_SAFE_NO_PAD.encode(bytes);
        assert!(key
            .open_record(
                "r",
                "2026-12-30T00:00:00Z",
                &serde_json::to_string(&e).unwrap()
            )
            .await
            .is_err());
        assert!(key
            .open_record("r", "2026-12-30T00:00:00Z", &payload.to_string())
            .await
            .is_err());
        assert_eq!(
            key.digest("r", &payload).await.unwrap(),
            key.digest("r", &payload).await.unwrap()
        );
        assert_ne!(
            key.digest("r", &payload).await.unwrap(),
            key_b.digest("r", &payload).await.unwrap()
        );
        assert_ne!(
            key.digest("r", &payload).await.unwrap(),
            key.digest("r2", &payload).await.unwrap()
        );
        assert_ne!(
            key.digest("r", &payload).await.unwrap(),
            key.digest("r", &json!({"id":"r","value":"other"}))
                .await
                .unwrap()
        );
        let rotated=KeyRing::parse(&json!({"active":"v2","keys":{"v1":URL_SAFE_NO_PAD.encode([7;32]),"v2":URL_SAFE_NO_PAD.encode([9;32])}}).to_string()).unwrap();
        let old_key = rotated
            .open("owner-a", "journal-a", &wrapped)
            .await
            .unwrap();
        assert_eq!(
            old_key
                .open_record("r", "2026-12-30T00:00:00Z", &ct)
                .await
                .unwrap(),
            payload
        );
        let new_wrapped = rotated.create("owner-new", "journal-new").await.unwrap();
        assert_eq!(
            serde_json::from_str::<Wrapped>(&new_wrapped).unwrap().v,
            "v2"
        );
        assert!(ring1
            .open("owner-new", "journal-new", &new_wrapped)
            .await
            .is_err());
        assert!(KeyRing::parse("{}").is_err());
    }
}
