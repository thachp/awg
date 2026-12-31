//! Strict compact JWT parsing and claims validation. Signature checking is performed
//! by the platform Web Crypto API with fixed RS256 and a pinned issuer's JWKS.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::Deserialize;
use serde_json::Value;
pub const ISSUER: &str = "https://clerk.awg.dev";
#[derive(Deserialize)]
pub struct Header {
    pub alg: String,
    pub kid: String,
    pub typ: Option<String>,
    crit: Option<Vec<String>>,
    enc: Option<String>,
    b64: Option<bool>,
}
pub fn parts(token: &str) -> Result<(&str, &str, &str), &'static str> {
    if token.len() > 16384 {
        return Err("invalid_token");
    }
    let mut p = token.split('.');
    match (p.next(), p.next(), p.next(), p.next()) {
        (Some(a), Some(b), Some(c), None) if !a.is_empty() && !b.is_empty() && !c.is_empty() => {
            Ok((a, b, c))
        }
        _ => Err("invalid_token"),
    }
}
pub fn header(token: &str) -> Result<Header, &'static str> {
    let (a, _, _) = parts(token)?;
    let bytes = URL_SAFE_NO_PAD
        .decode(a)
        .map_err(|_| "invalid_token_header")?;
    let h: Header = serde_json::from_slice(&bytes).map_err(|_| "invalid_token_header")?;
    if h.alg != "RS256"
        || h.kid.is_empty()
        || h.kid.len() >= 256
        || h.enc.is_some()
        || h.crit.as_ref().is_some_and(|v| !v.is_empty())
        || h.b64 == Some(false)
    {
        return Err("invalid_token_header");
    }
    Ok(h)
}
#[derive(Deserialize)]
struct Claims {
    exp: u64,
    iss: String,
    sub: String,
    nbf: Option<u64>,
    aud: Option<Value>,
    azp: Option<String>,
    sid: Option<String>,
    sts: Option<String>,
    client_id: Option<String>,
    scope: Option<String>,
}
fn sub_ok(s: &str, prefix: &str) -> bool {
    s.starts_with(prefix)
        && s.len() > prefix.len()
        && s.len() <= 128
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}
fn audience(v: &Value, want: &str) -> bool {
    v == want
        || v.as_array()
            .is_some_and(|a| a.iter().all(Value::is_string) && a.iter().any(|x| x == want))
}
pub fn claims_after_signature(token: &str, oauth: bool, now: u64) -> Result<Value, &'static str> {
    claims_after_signature_for_resource(token, oauth, now, "https://awg.dev/mcp")
}

pub fn claims_after_signature_for_resource(
    token: &str,
    oauth: bool,
    now: u64,
    resource: &str,
) -> Result<Value, &'static str> {
    if oauth
        && !matches!(
            resource,
            "https://awg.dev/mcp"
                | "https://awg.dev/mcp/connection-check"
                | "https://awg.dev/mcp/journal"
        )
    {
        return Err("invalid_audience");
    }
    let (_, payload, _) = parts(token)?;
    let bytes = URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|_| "invalid_token")?;
    // Typed fields reject duplicate security claims and wrong types.
    let c: Claims = serde_json::from_slice(&bytes).map_err(|_| "invalid_token")?;
    let raw: Value = serde_json::from_slice(&bytes).map_err(|_| "invalid_token")?;
    if c.iss != ISSUER {
        return Err("invalid_issuer");
    }
    if c.exp < now.saturating_sub(5) {
        return Err("expired_token");
    }
    if raw.get("nbf").is_some() && c.nbf.is_none() {
        return Err("invalid_token");
    }
    if c.nbf.is_some_and(|n| n > now.saturating_add(5)) {
        return Err("not_yet_valid");
    }
    if !sub_ok(&c.sub, "user_") {
        return Err("missing_user_identity");
    }
    if oauth {
        if !c.aud.as_ref().is_some_and(|a| audience(a, resource)) {
            return Err("invalid_audience");
        }
        if !c
            .client_id
            .as_ref()
            .is_some_and(|s| !s.is_empty() && s.len() <= 512)
            || !c
                .scope
                .as_ref()
                .is_some_and(|s| s.split_whitespace().any(|v| v == "openid"))
        {
            return Err("missing_oauth_identity_or_scope");
        }
    } else {
        if c.nbf.is_none() {
            return Err("missing_nbf");
        }
        if raw.get("aud").is_some()
            && !c
                .aud
                .as_ref()
                .is_some_and(|a| audience(a, "https://awg.dev"))
        {
            return Err("invalid_audience");
        }
        if c.azp.as_deref() != Some("https://awg.dev") {
            return Err("invalid_authorized_party");
        }
        if c.sts.as_deref() == Some("pending") {
            return Err("pending_account");
        }
        if !c.sid.as_ref().is_some_and(|s| sub_ok(s, "sess_")) {
            return Err("missing_session_identity");
        }
    }
    Ok(raw)
}
#[cfg(target_arch = "wasm32")]
pub async fn verify_rs256(token: &str, n: &str, e: &str) -> Result<bool, worker::Error> {
    use worker::{
        js_sys::{self, Array, Object},
        wasm_bindgen::{JsCast, JsValue},
        wasm_bindgen_futures::JsFuture,
        web_sys::{CryptoKey, WorkerGlobalScope},
    };
    let err = |_| worker::Error::RustError("Platform signature verification unavailable".into());
    let (a, b, c) = match parts(token) {
        Ok(v) => v,
        Err(_) => return Ok(false),
    };
    let sig = match URL_SAFE_NO_PAD.decode(c) {
        Ok(v) => v,
        Err(_) => return Ok(false),
    };
    let modulus = match URL_SAFE_NO_PAD.decode(n) {
        Ok(v) if v.len() >= 256 && v.len() <= 1024 => v,
        _ => return Ok(false),
    };
    if sig.len() != modulus.len() || URL_SAFE_NO_PAD.decode(e).is_err() {
        return Ok(false);
    }
    let global: WorkerGlobalScope = js_sys::global().unchecked_into();
    let subtle = global.crypto().map_err(err)?.subtle();
    let jwk:Object=js_sys::JSON::parse(&serde_json::json!({"kty":"RSA","n":n,"e":e,"alg":"RS256","ext":false,"key_ops":["verify"]}).to_string()).map_err(err)?.unchecked_into();
    let alg: Object = js_sys::JSON::parse(r#"{"name":"RSASSA-PKCS1-v1_5","hash":"SHA-256"}"#)
        .map_err(err)?
        .unchecked_into();
    let usage = Array::new();
    usage.push(&JsValue::from_str("verify"));
    let promise = subtle
        .import_key_with_object("jwk", &jwk, &alg, false, &usage)
        .map_err(err)?;
    let key: CryptoKey = JsFuture::from(promise).await.map_err(err)?.unchecked_into();
    let message = format!("{a}.{b}");
    let promise = subtle
        .verify_with_str_and_u8_array_and_u8_array(
            "RSASSA-PKCS1-v1_5",
            &key,
            &sig,
            message.as_bytes(),
        )
        .map_err(err)?;
    Ok(JsFuture::from(promise).await.map_err(err)?.as_bool() == Some(true))
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn jwt(h: Value, c: Value) -> String {
        format!(
            "{}.{}.eA",
            URL_SAFE_NO_PAD.encode(h.to_string()),
            URL_SAFE_NO_PAD.encode(c.to_string())
        )
    }
    fn web() -> Value {
        json!({"iss":ISSUER,"sub":"user_test","sid":"sess_test","azp":"https://awg.dev","exp":1050,"nbf":999})
    }
    fn hdr() -> Value {
        json!({"alg":"RS256","kid":"key","typ":"JWT","oiat":1000})
    }
    #[test]
    fn strict_header() {
        assert!(header(&jwt(hdr(), web())).is_ok());
        let mut h = hdr();
        h["alg"] = json!("none");
        assert!(header(&jwt(h, web())).is_err());
        let mut h = hdr();
        h["crit"] = json!(["foo"]);
        assert!(header(&jwt(h, web())).is_err());
        assert!(header("a.b.c.d").is_err());
    }
    #[test]
    fn web_claims() {
        assert!(claims_after_signature(&jwt(hdr(), web()), false, 1000).is_ok());
        for (k, v) in [
            ("iss", json!("other")),
            ("azp", json!("https://evil.invalid")),
            ("sid", json!("")),
            ("exp", json!(900)),
            ("nbf", json!(2000)),
            ("aud", json!("wrong")),
            ("sts", json!("pending")),
        ] {
            let mut c = web();
            c[k] = v;
            assert!(
                claims_after_signature(&jwt(hdr(), c), false, 1000).is_err(),
                "{k}"
            );
        }
    }
    #[test]
    fn new_journal_resource_requires_its_own_audience() {
        for (issued, wanted, expect) in [
            (
                "https://awg.dev/mcp/journal",
                "https://awg.dev/mcp/journal",
                true,
            ),
            ("https://awg.dev/mcp/journal", "https://awg.dev/mcp", false),
            ("https://awg.dev/mcp", "https://awg.dev/mcp/journal", false),
            (
                "https://awg.dev/mcp/connection-check",
                "https://awg.dev/mcp/journal",
                false,
            ),
            (
                "https://awg.dev/mcp/journal",
                "https://awg.dev/mcp/connection-check",
                false,
            ),
        ] {
            let c = json!({"iss":ISSUER,"sub":"user_test","aud":issued,"exp":1050,"client_id":"client","scope":"openid"});
            assert_eq!(
                claims_after_signature_for_resource(&jwt(hdr(), c), true, 1000, wanted).is_ok(),
                expect
            );
        }
    }
    #[test]
    fn diagnostic_resource_audience_is_separate() {
        let c = json!({"iss":ISSUER,"sub":"user_test","aud":"https://awg.dev/mcp/connection-check","exp":1050,"client_id":"client","scope":"openid"});
        let token = jwt(hdr(), c);
        assert!(claims_after_signature_for_resource(
            &token,
            true,
            1000,
            "https://awg.dev/mcp/connection-check"
        )
        .is_ok());
        assert!(claims_after_signature(&token, true, 1000).is_err());
        let c = json!({"iss":ISSUER,"sub":"user_test","aud":"https://awg.dev/mcp","exp":1050,"client_id":"client","scope":"openid"});
        assert!(claims_after_signature_for_resource(
            &jwt(hdr(), c),
            true,
            1000,
            "https://awg.dev/mcp/connection-check"
        )
        .is_err());
    }
    #[test]
    fn oauth_claims() {
        let c = json!({"iss":ISSUER,"sub":"user_test","aud":["https://awg.dev/mcp"],"exp":1050,"client_id":"client","scope":"openid"});
        assert!(claims_after_signature(&jwt(hdr(), c.clone()), true, 1000).is_ok());
        let mut bad = c;
        bad["scope"] = json!("other");
        assert!(claims_after_signature(&jwt(hdr(), bad), true, 1000).is_err());
    }
    #[test]
    fn duplicate_claim_rejected() {
        let token=format!("{}.{}.eA",URL_SAFE_NO_PAD.encode(hdr().to_string()),URL_SAFE_NO_PAD.encode(format!(r#"{{"iss":"{}","sub":"user_test","exp":2000,"exp":999,"nbf":1,"sid":"sess_x","azp":"https://awg.dev"}}"#,ISSUER)));
        assert!(claims_after_signature(&token, false, 1000).is_err());
    }
}
