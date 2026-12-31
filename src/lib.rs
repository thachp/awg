//! AWG's initial read-only, synthetic-data vertical slice.
//! No patient registration or health-data submission is enabled.
use serde_json::{json, Value};

mod assistant_client;
mod auth;
#[cfg(target_arch = "wasm32")]
mod controls;
#[cfg(target_arch = "wasm32")]
mod personal;
#[cfg(target_arch = "wasm32")]
mod personal_crypto;
mod personal_gate;
mod personal_model;
#[cfg(target_arch = "wasm32")]
mod personal_sharing;
mod preferences;
#[cfg(target_arch = "wasm32")]
mod privacy;
mod report;
#[cfg(target_arch = "wasm32")]
mod storage;
mod tracking;

const PATIENT: &str = "demo-patient";
const FHIR: &str = "http://loinc.org";

fn patient_ref() -> Value {
    json!({"reference": format!("Patient/{PATIENT}")})
}

pub fn pain(id: &str, time: &str, score: u8, site: &str) -> Result<Value, &'static str> {
    if score > 10 {
        return Err("Pain severity must be 0–10.");
    }
    Ok(json!({
        "resourceType": "Observation", "id": id, "status": "final",
        "category": [{"coding":[{"system":"http://terminology.hl7.org/CodeSystem/observation-category","code":"survey"}]}],
        "code": {"coding":[{"system":FHIR,"code":"72514-3","display":"Pain severity - 0-10 verbal numeric rating"}]},
        "subject": patient_ref(), "effectiveDateTime": time,
        "valueQuantity":{"value":score, "unit":"score", "system":"http://unitsofmeasure.org","code":"{score}"},
        "bodySite": {"text":site}
    }))
}

pub fn blood_pressure(
    id: &str,
    time: &str,
    systolic: u16,
    diastolic: u16,
) -> Result<Value, &'static str> {
    if systolic == 0 || diastolic == 0 || diastolic >= systolic {
        return Err("Check both blood pressure values.");
    }
    let component = |code: &str, value: u16| {
        json!({
            "code":{"coding":[{"system":FHIR,"code":code}]},
            "valueQuantity":{"value":value,"unit":"mmHg","system":"http://unitsofmeasure.org","code":"mm[Hg]"}
        })
    };
    Ok(json!({
        "resourceType":"Observation","id":id,"status":"final",
        "category":[{"coding":[{"system":"http://terminology.hl7.org/CodeSystem/observation-category","code":"vital-signs"}]}],
        "code":{"coding":[{"system":FHIR,"code":"85354-9"}]},
        "subject":patient_ref(),"effectiveDateTime":time,
        "component":[component("8480-6",systolic),component("8462-4",diastolic)]
    }))
}

pub fn condition(id: &str, label: &str, verification: &str) -> Result<Value, &'static str> {
    if ![
        "unconfirmed",
        "provisional",
        "differential",
        "confirmed",
        "refuted",
        "entered-in-error",
    ]
    .contains(&verification)
    {
        return Err("Unknown condition verification status.");
    }
    let mut record = json!({
        "resourceType":"Condition","id":id,"subject":patient_ref(),
        "code":{"text":label},
        "verificationStatus":{"coding":[{"system":"http://terminology.hl7.org/CodeSystem/condition-ver-status","code":verification}]}
    });
    if !["entered-in-error", "refuted"].contains(&verification) {
        record["clinicalStatus"] = json!({"coding":[{"system":"http://terminology.hl7.org/CodeSystem/condition-clinical","code":"active"}]});
    }
    Ok(record)
}

pub fn sample_bundle() -> Value {
    let records = vec![
        json!({"resourceType":"Patient","id":PATIENT,"name":[{"text":"Sample patient"}]}),
        condition("c-1", "Endometriosis", "unconfirmed").unwrap(),
        condition("c-2", "Hypertension", "confirmed").unwrap(),
        pain("p-1", "2026-12-27T14:00:00-08:00", 7, "Lower left pelvis").unwrap(),
        pain("p-2", "2026-12-28T12:00:00-08:00", 4, "Lower left pelvis").unwrap(),
        pain("p-3", "2026-12-29T09:00:00-08:00", 5, "Pelvis").unwrap(),
        blood_pressure("bp-1", "2026-12-28T09:00:00-08:00", 134, 84).unwrap(),
        blood_pressure("bp-2", "2026-12-29T08:00:00-08:00", 130, 82).unwrap(),
    ];
    json!({"resourceType":"Bundle","type":"collection","entry":records.into_iter().map(|r| json!({"resource":r})).collect::<Vec<_>>()})
}

/// Only tool calls can reach a patient-data permission gate; unsupported protocol
/// negotiation methods must be answered with JSON-RPC method errors, not chart results.
fn is_journal_tool_call(input: &Value) -> bool {
    input["method"] == "tools/call"
}

/// Stateless JSON response MCP preview for a fixed, fictional dataset.
/// Supports the 2025-era initialize handshake. No patient arguments or writes.
pub fn demo_rpc(input: &Value) -> Option<Value> {
    let id = input.get("id").cloned().unwrap_or(Value::Null);
    let error = |code: i32, message: &str| json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}});
    if input["jsonrpc"] != "2.0" || input["method"].as_str().is_none() {
        return Some(error(-32600, "Invalid request"));
    }
    let method = input["method"].as_str().unwrap();
    if input.get("id").is_none() {
        return None;
    }
    if !id.is_string() && !id.is_number() {
        return Some(error(-32600, "Invalid request id"));
    }
    let result = match method {
        "initialize" => {
            let version = input["params"]["protocolVersion"].as_str().unwrap_or("");
            let negotiated = match version {
                "2025-03-26" | "2025-06-18" | "2025-11-25" => version,
                _ => "2025-11-25",
            };
            json!({"protocolVersion":negotiated,"capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"awg-synthetic-preview","version":"0.1.0"},"instructions":"Read-only fictional examples. Never submit real health information. No clinical record writing, authentication, or patient access."})
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools":[
            {"name":"get_demo_records","description":"Return fictional AWG sample FHIR Bundle, never real patient data.","inputSchema":{"type":"object","properties":{},"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"openWorldHint":false}},
            {"name":"get_demo_summary","description":"Return a summary of the fictional AWG sample dataset; not clinical advice.","inputSchema":{"type":"object","properties":{},"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"openWorldHint":false}}
        ]}),
        "tools/call" => {
            let args = &input["params"]["arguments"];
            if !args.is_null() && !args.as_object().is_some_and(|a| a.is_empty()) {
                return Some(error(
                    -32602,
                    "This demo accepts no arguments or health information.",
                ));
            }
            let payload = match input["params"]["name"].as_str() {
                Some("get_demo_records") => json!({"synthetic":true,"bundle":sample_bundle()}),
                Some("get_demo_summary") => {
                    json!({"synthetic":true,"recordedObservations":5,"conditions":2,"latestPainScore":5,"latestBloodPressure":{"systolic":130,"diastolic":82,"unit":"mmHg"},"note":"Fictional sample; not a real patient's data."})
                }
                _ => return Some(error(-32602, "Unknown or disabled demo tool")),
            };
            json!({"content":[{"type":"text","text":payload.to_string()}],"isError":false})
        }
        _ => return Some(error(-32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn bounded_body(
    req: &mut worker::Request,
    limit: usize,
) -> worker::Result<Option<Vec<u8>>> {
    use futures_util::StreamExt;
    if req
        .headers()
        .get("Content-Length")?
        .is_some_and(|v| v.parse::<usize>().unwrap_or(usize::MAX) > limit)
    {
        return Ok(None);
    }
    let mut stream = req.stream()?;
    let mut data = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        if chunk.len() > limit.saturating_sub(data.len()) {
            return Ok(None);
        }
        data.extend_from_slice(&chunk);
    }
    Ok(Some(data))
}

#[cfg(target_arch = "wasm32")]
mod runtime {
    use super::*;
    use worker::*;
    fn response(body: &str, content_type: &str, status: u16) -> Result<Response> {
        let headers = Headers::new();
        headers.set("Content-Type", content_type)?;
        headers.set("Cache-Control", "no-store")?;
        headers.set("X-Content-Type-Options", "nosniff")?;
        headers.set("Referrer-Policy", "no-referrer")?;
        headers.set("Strict-Transport-Security", "max-age=31536000")?;
        headers.set("X-Frame-Options", "DENY")?;
        headers.set(
            "Permissions-Policy",
            "camera=(), microphone=(), geolocation=()",
        )?;
        let csp = if content_type.starts_with("text/html") {
            "default-src 'none'; script-src 'self'; connect-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'"
        } else {
            "default-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'"
        };
        headers.set("Content-Security-Policy", csp)?;
        Ok(Response::ok(body)?
            .with_status(status)
            .with_headers(headers))
    }

    fn public_page(body: &str) -> Result<Response> {
        let mut r = response(body, "text/html; charset=utf-8", 200)?;
        r.headers_mut().set("Content-Security-Policy","default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'; object-src 'none'")?;
        Ok(r)
    }

    const AUTH_ISSUER: &str = "https://awg.dev/api/auth";
    async fn verified_session(
        req: &Request,
        env: &Env,
        oauth: bool,
        identity: &mut Option<Value>,
    ) -> Result<&'static str> {
        let headers = Headers::new();
        if oauth {
            let Some(a) = req.headers().get("Authorization")? else {
                return Ok("missing_token");
            };
            if !a.starts_with("Bearer ") || a.len() > 16400 {
                return Ok("invalid_bearer");
            }
            headers.set("Authorization", &a)?;
            headers.set("X-AWG-Resource", &req.path())?;
        } else {
            // Cookie auth requires an exact Origin on every state-changing journal request.
            if req.method() != Method::Get
                && req.method() != Method::Head
                && req.headers().get("Origin")?.as_deref() != Some("https://awg.dev")
            {
                return Ok("invalid_origin");
            }
            let Some(cookie) = req.headers().get("Cookie")? else {
                return Ok("missing_session");
            };
            if cookie.len() > 16384 {
                return Ok("invalid_cookie");
            }
            headers.set("Cookie", &cookie)?;
        }
        let mut init = RequestInit::new();
        init.with_method(Method::Get).with_headers(headers);
        let mut res = env
            .service("AWG_AUTH_VERIFY")?
            .fetch("https://awg.dev/internal/verify", Some(init))
            .await?;
        if res.status_code() == 401 {
            return Ok("invalid_identity");
        }
        if res.status_code() != 200 {
            return Err(Error::RustError("Identity verification unavailable".into()));
        }
        let v = res.json::<Value>().await?;
        let actor = v["sub"].as_str().unwrap_or("");
        if !crate::auth::valid_mapped_actor(actor)
            || (oauth
                && (!v["client_id"]
                    .as_str()
                    .and_then(crate::assistant_client::Assistant::from_client)
                    .is_some_and(|a| a.available(env))
                    || !v["scope"]
                        .as_str()
                        .is_some_and(|s| s.split_whitespace().any(|x| x == "openid"))))
        {
            return Ok("invalid_identity");
        }
        *identity = Some(v);
        Ok("verified")
    }
    async fn limited(env: &Env, key: String) -> Result<bool> {
        Ok(!env.rate_limiter("AWG_RATE")?.limit(key).await?.success)
    }
    fn rate_response() -> Result<Response> {
        let mut r = response(
            r#"{"error":"Too many requests; try again shortly"}"#,
            "application/json",
            429,
        )?;
        r.headers_mut().set("Retry-After", "60")?;
        Ok(r)
    }
    fn personal_gate(env: &Env, actor: &str) -> crate::personal_gate::PersonalGate {
        let mode = env
            .var("AWG_PERSONAL_MODE")
            .ok()
            .map(|x| x.to_string())
            .unwrap_or_default();
        let mcp_mode = env
            .var("AWG_PERSONAL_MCP_MODE")
            .ok()
            .map(|x| x.to_string())
            .unwrap_or_default();
        let fixture_owner = env
            .var("AWG_PERSONAL_TEST_OWNERS")
            .ok()
            .is_some_and(|v| v.to_string().split(',').any(|id| id == actor));
        let mut gate = crate::personal_gate::PersonalGate::new(&mode, &mcp_mode, fixture_owner);
        // Missing material suspends collection and assistant use, not owner rights.
        if (gate.collect || gate.mcp) && crate::personal_crypto::KeyRing::from_env(env).is_err() {
            gate.collect = false;
            gate.mcp = false;
        }
        gate
    }
    // Consent status only; never read or decrypt journal payloads during OAuth setup.
    async fn assistant_onboarding(
        env: &Env,
        actor: &str,
        assistant: crate::assistant_client::Assistant,
    ) -> Result<Value> {
        if !assistant.available(env) {
            return Ok(
                json!({"mode":"personal","blocked":true,"ready":false,"provider":assistant.key(),"providerName":assistant.name()}),
            );
        }
        if !assistant.supports_real() {
            return Ok(
                json!({"mode":"public-demo","blocked":false,"ready":true,"provider":assistant.key(),"providerName":assistant.name(),"collection":false,"sharing":false,"preferences":{"unitSystem":"imperial","timezone":"UTC","saved":false}}),
            );
        }
        let db = env.d1("AWG_DB")?;
        let ledger = env.d1("AWG_PRIVACY")?;
        let epoch = crate::privacy::ready(&db, &ledger).await?;
        let gate = personal_gate(env, actor);
        let mut status = if gate.mcp {
            let p = crate::personal::onboarding_state(&db, &ledger, actor, gate).await?;
            let grant = &p["assistants"][assistant.key()];
            json!({"mode":p["mode"],"blocked":p["blocked"]==true||p["deleted"]==true,"collection":p["collection"]==true,"hasJournal":p["hasJournal"]==true,"sharing":grant["read"]==true||grant["write"]==true,"read":grant["read"]==true,"write":grant["write"]==true,"policyVersion":p["policyVersion"]})
        } else {
            if assistant != crate::assistant_client::Assistant::ChatGpt {
                return Ok(
                    json!({"mode":"fictional","blocked":true,"ready":false,"provider":assistant.key(),"providerName":assistant.name()}),
                );
            }
            let p = crate::privacy::consent(&db, actor).await?;
            json!({"mode":"fictional","blocked":crate::privacy::deletion(&ledger,actor).await?.is_some(),"collection":p["collection"]=="accepted","sharing":p["sharing"]=="accepted","policyVersion":p["requiredVersion"]})
        };
        let h = crate::privacy::owner_hash(actor);
        let pref=crate::storage::q(&db,"SELECT unit_system AS unitSystem,timezone FROM account_display_preferences WHERE owner_hash=?1",&[&h])?.first::<Value>(None).await?;
        status["provider"] = json!(assistant.key());
        status["providerName"] = json!(assistant.name());
        status["preferences"] = pref
            .clone()
            .unwrap_or(json!({"unitSystem":"imperial","timezone":"UTC","saved":false}));
        status["ready"] = json!(
            status["blocked"] == false
                && status["collection"] == true
                && (status["mode"] == "fictional" || status["hasJournal"] == true)
                && status["sharing"] == true
                && pref.is_some()
        );
        crate::privacy::unchanged(&db, &ledger, epoch).await?;
        Ok(status)
    }
    #[event(fetch)]
    pub async fn main(mut req: Request, env: Env, _ctx: Context) -> Result<Response> {
        let path = req.path();
        let issuer = AUTH_ISSUER;
        if path == "/api/assistant-onboarding"
            || path == "/api/auth/oauth2/consent" && req.method() == Method::Post
        {
            // A user may always decline a connection. Accept is conditional on
            // explicit, current collection/sharing and saved display choices.
            let is_consent = path == "/api/auth/oauth2/consent";
            let mut client_id = None;
            if is_consent {
                let mut copy = req.clone()?;
                let Some(b) = crate::bounded_body(&mut copy, 16384).await? else {
                    return response("{\"error\":\"Request too large\"}", "application/json", 413);
                };
                let v: Value = match serde_json::from_slice(&b) {
                    Ok(v) => v,
                    Err(_) => {
                        return response(
                            "{\"error\":\"Expected JSON consent\"}",
                            "application/json",
                            400,
                        )
                    }
                };
                if v["accept"] == false {
                    return env.service("AWG_AUTH")?.fetch_request(req).await;
                }
                if v["accept"] != true {
                    return response(
                        "{\"error\":\"Expected explicit consent\"}",
                        "application/json",
                        400,
                    );
                }
                if let Some(raw) = v["oauth_query"].as_str() {
                    if let Ok(url) = worker::Url::parse(&format!("https://awg.dev/?{}", raw)) {
                        let values: Vec<_> = url
                            .query_pairs()
                            .filter(|(k, _)| k == "client_id")
                            .map(|(_, v)| v.into_owned())
                            .collect();
                        if values.len() == 1 {
                            client_id = values.into_iter().next();
                        }
                    }
                }
                if client_id.is_none() {
                    return response(
                        "{\"error\":\"Missing OAuth client\"}",
                        "application/json",
                        400,
                    );
                }
            } else if req.method() != Method::Get {
                return response(
                    "{\"error\":\"Method not allowed\"}",
                    "application/json",
                    405,
                );
            }
            let mut identity = None;
            if verified_session(&req, &env, false, &mut identity).await? != "verified" {
                return response("{\"error\":\"Sign in required\"}", "application/json", 401);
            }
            let actor = identity
                .as_ref()
                .and_then(|v| v["sub"].as_str())
                .ok_or_else(|| Error::RustError("Missing identity".into()))?;
            if limited(
                &env,
                format!("onboarding:{}", crate::privacy::owner_hash(actor)),
            )
            .await?
            {
                return rate_response();
            }
            if !is_consent {
                let values: Vec<_> = req
                    .url()?
                    .query_pairs()
                    .filter(|(k, _)| k == "client_id")
                    .map(|(_, v)| v.into_owned())
                    .collect();
                if values.len() > 1 {
                    return response(
                        "{\"error\":\"Invalid OAuth client\"}",
                        "application/json",
                        400,
                    );
                }
                client_id = values.into_iter().next();
            }
            let Some(assistant) = crate::assistant_client::Assistant::from_client(
                client_id
                    .as_deref()
                    .unwrap_or(crate::assistant_client::CHATGPT),
            ) else {
                return response(
                    "{\"error\":\"Unsupported OAuth client\"}",
                    "application/json",
                    403,
                );
            };
            let status = assistant_onboarding(&env, actor, assistant).await?;
            if is_consent {
                if status["ready"] != true {
                    return response(
                        "{\"error\":\"Review privacy choices and display preferences first\"}",
                        "application/json",
                        403,
                    );
                }
                return env.service("AWG_AUTH")?.fetch_request(req).await;
            }
            return response(&status.to_string(), "application/json", 200);
        }
        if path.starts_with("/api/auth/")
            || path == "/.well-known/oauth-authorization-server/api/auth"
        {
            // Public auth API only. Never proxy the internal verification path.
            return env.service("AWG_AUTH")?.fetch_request(req).await;
        }
        if matches!(
            path.as_str(),
            "/api/session"
                | "/api/pilot"
                | "/api/personal"
                | "/api/sharing"
                | "/api/preferences"
                | "/mcp"
                | "/mcp/demo"
                | "/mcp/connection-check"
                | "/mcp/journal"
                | "/mcp/journal-v2"
                | "/health/crypto"
        ) {
            // Coarse pre-auth flood budget, route-isolated so the public demo cannot throttle private access.
            let ip = req
                .headers()
                .get("CF-Connecting-IP")?
                .unwrap_or_else(|| "unknown".into());
            if limited(
                &env,
                format!("edge:{path}:{}", crate::privacy::owner_hash(&ip)),
            )
            .await?
            {
                return rate_response();
            }
        }
        if path == "/api/session" {
            if req.method() != Method::Get {
                return response(r#"{"error":"Method not allowed"}"#, "application/json", 405);
            }
            if req
                .headers()
                .get("Origin")?
                .is_some_and(|origin| origin != "https://awg.dev")
            {
                return response(r#"{"error":"Origin rejected"}"#, "application/json", 403);
            }
            return match verified_session(&req, &env, false, &mut None).await {
                Ok("verified") => response(
                    r#"{"authenticated":true,"clinicalAccess":false}"#,
                    "application/json",
                    200,
                ),
                Ok(code) => response(
                    &json!({"authenticated":false,"code":code}).to_string(),
                    "application/json",
                    401,
                ),
                Err(_) => response(
                    r#"{"error":"Identity verification unavailable"}"#,
                    "application/json",
                    503,
                ),
            };
        }
        if path == "/.well-known/oauth-protected-resource/mcp/journal"
            || path == "/.well-known/oauth-protected-resource/mcp/journal-v2"
        {
            if req.method() != Method::Get && req.method() != Method::Head {
                return response("Method not allowed", "text/plain", 405);
            }
            return response(&json!({"resource":if path.ends_with("-v2") {"https://awg.dev/mcp/journal-v2"} else {"https://awg.dev/mcp/journal"},"authorization_servers":[issuer],"scopes_supported":["openid"],"bearer_methods_supported":["header"]}).to_string(),"application/json",200);
        }
        if path == "/.well-known/oauth-protected-resource/mcp/connection-check" {
            if req.method() != Method::Get && req.method() != Method::Head {
                return response("Method not allowed", "text/plain", 405);
            }
            return response(&json!({"resource":"https://awg.dev/mcp/connection-check","authorization_servers":[issuer],"scopes_supported":["openid"],"bearer_methods_supported":["header"]}).to_string(),"application/json",200);
        }
        if path == "/.well-known/oauth-protected-resource/mcp"
            || path == "/.well-known/oauth-protected-resource"
        {
            if req.method() != Method::Get && req.method() != Method::Head {
                return response("Method not allowed", "text/plain", 405);
            }
            return response(&json!({"resource":"https://awg.dev/mcp","authorization_servers":[issuer],"scopes_supported":["openid"],"bearer_methods_supported":["header"]}).to_string(),"application/json",200);
        }
        if path == "/api/preferences" {
            if req
                .headers()
                .get("Origin")?
                .is_some_and(|o| o != "https://awg.dev")
                || (req.method() == Method::Post
                    && req.headers().get("Origin")?.as_deref() != Some("https://awg.dev"))
            {
                return response("{\"error\":\"Origin rejected\"}", "application/json", 403);
            }
            let mut identity = None;
            match verified_session(&req, &env, false, &mut identity).await {
                Ok("verified") => {
                    let actor = identity
                        .as_ref()
                        .and_then(|i| i["sub"].as_str())
                        .ok_or_else(|| Error::RustError("Missing identity".into()))?;
                    if limited(&env, format!("prefs:{}", crate::privacy::owner_hash(actor))).await?
                    {
                        return rate_response();
                    }
                    let db = env.d1("AWG_DB")?;
                    let (status, v) = crate::preferences::web(&mut req, &db, actor).await?;
                    return response(&v.to_string(), "application/json", status);
                }
                Ok(_) => {
                    return response("{\"error\":\"Sign in required\"}", "application/json", 401)
                }
                Err(_) => {
                    return response(
                        "{\"error\":\"Identity verification unavailable\"}",
                        "application/json",
                        503,
                    )
                }
            }
        }
        if path == "/api/pilot" || path == "/api/personal" || path == "/api/sharing" {
            if req
                .headers()
                .get("Origin")?
                .is_some_and(|o| o != "https://awg.dev")
            {
                return response("{\"error\":\"Origin rejected\"}", "application/json", 403);
            }
            let mut identity = None;
            match verified_session(&req, &env, false, &mut identity).await {
                Ok("verified") => {
                    let actor = identity.as_ref().unwrap()["sub"].as_str().unwrap();
                    if limited(
                        &env,
                        format!("account:{}", crate::privacy::owner_hash(actor)),
                    )
                    .await?
                    {
                        return rate_response();
                    }
                    let db = env.d1("AWG_DB")?;
                    let ledger = env.d1("AWG_PRIVACY")?;
                    let outcome = if path == "/api/sharing" {
                        crate::personal_sharing::web(
                            &mut req,
                            &env,
                            &db,
                            &ledger,
                            actor,
                            identity.as_ref().and_then(|v| v["verified_email"].as_str()),
                            personal_gate(&env, actor),
                        )
                        .await
                    } else if path == "/api/personal" {
                        crate::personal::web(
                            &mut req,
                            &env,
                            &db,
                            &ledger,
                            actor,
                            personal_gate(&env, actor),
                        )
                        .await
                    } else {
                        storage::web(&mut req, &db, &ledger, actor).await
                    };
                    return match outcome {
                        Ok((status, body)) => {
                            response(&body.to_string(), "application/json", status)
                        }
                        Err(_) => response(
                            "{\"error\":\"Workspace unavailable\"}",
                            "application/json",
                            503,
                        ),
                    };
                }
                Ok(_) => {
                    return response("{\"error\":\"Sign in required\"}", "application/json", 401)
                }
                Err(_) => {
                    return response(
                        "{\"error\":\"Identity verification unavailable\"}",
                        "application/json",
                        503,
                    )
                }
            }
        }
        if path == "/mcp"
            || path == "/mcp/demo"
            || path == "/mcp/connection-check"
            || path == "/mcp/journal"
            || path == "/mcp/journal-v2"
        {
            if req
                .headers()
                .get("Origin")?
                .is_some_and(|origin| origin != "https://awg.dev")
            {
                return response("{\"error\":\"Origin rejected\"}", "application/json", 403);
            }
            let mut identity = None;
            if path == "/mcp"
                || path == "/mcp/connection-check"
                || path == "/mcp/journal"
                || path == "/mcp/journal-v2"
            {
                match verified_session(&req, &env, true, &mut identity).await {
                    Ok("verified") => {}
                    Ok(_) => {
                        let mut res = response(
                            "{\"error\":\"OAuth authorization required\"}",
                            "application/json",
                            401,
                        )?;
                        let challenge = if path == "/mcp/connection-check" {
                            r#"Bearer resource_metadata="https://awg.dev/.well-known/oauth-protected-resource/mcp/connection-check", scope="openid""#
                        } else if path == "/mcp/journal-v2" {
                            r#"Bearer resource_metadata="https://awg.dev/.well-known/oauth-protected-resource/mcp/journal-v2", scope="openid""#
                        } else if path == "/mcp/journal" {
                            r#"Bearer resource_metadata="https://awg.dev/.well-known/oauth-protected-resource/mcp/journal", scope="openid""#
                        } else {
                            r#"Bearer resource_metadata="https://awg.dev/.well-known/oauth-protected-resource/mcp", scope="openid""#
                        };
                        // A presented but rejected token is distinguishable from
                        // an initial unauthenticated request. Clients can refresh
                        // it instead of restarting interactive OAuth.
                        let challenge = if req.headers().get("Authorization")?.is_some() {
                            format!("{challenge}, error=\"invalid_token\"")
                        } else {
                            challenge.to_string()
                        };
                        res.headers_mut().set("WWW-Authenticate", &challenge)?;
                        return Ok(res);
                    }
                    Err(_) => {
                        return response(
                            "{\"error\":\"Identity verification unavailable\"}",
                            "application/json",
                            503,
                        )
                    }
                }
            }
            if req.method() != Method::Post {
                return response(
                    "{\"error\":\"Use JSON-RPC POST; SSE and sessions disabled\"}",
                    "application/json",
                    405,
                );
            }
            if !req.headers().get("Content-Type")?.is_some_and(|s| {
                s.split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .eq_ignore_ascii_case("application/json")
            }) {
                return response(
                    "{\"error\":\"Expected application/json\"}",
                    "application/json",
                    415,
                );
            }
            if req
                .headers()
                .get("Content-Length")?
                .is_some_and(|s| s.parse::<usize>().unwrap_or(usize::MAX) > 65536)
            {
                return response("{\"error\":\"Request too large\"}", "application/json", 413);
            }
            let Some(body) = bounded_body(&mut req, 65536).await? else {
                return response("{\"error\":\"Request too large\"}", "application/json", 413);
            };
            let input=match serde_json::from_slice::<Value>(&body) {
                Ok(v)=>v,
                Err(_)=>return response("{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{\"code\":-32700,\"message\":\"Parse error\"}}","application/json",400),
            };
            // Isolated diagnostic resource: fixed fictional data only. The token audience has
            // already been checked against this exact connection-check URL. Never touch D1 journals.
            if path == "/mcp/connection-check" {
                return match demo_rpc(&input) {
                    Some(mut v) => {
                        if input["method"] == "initialize" && v.get("result").is_some() {
                            v["result"]["serverInfo"]["name"] = json!("awg-connection-check");
                            v["result"]["instructions"] = json!("Authenticated connectivity check. Fixed fictional examples only; no journal access or record writing.");
                        }
                        response(&v.to_string(), "application/json", 200)
                    }
                    None => Ok(Response::empty()?.with_status(202)),
                };
            }
            if identity
                .as_ref()
                .and_then(|v| v["client_id"].as_str())
                .and_then(crate::assistant_client::Assistant::from_client)
                .is_some_and(|a| !a.supports_real())
            {
                // Grok's consumer privacy policy asks users not to submit sensitive
                // health information. OAuth can connect only the immutable fictional
                // sample tools. Never consult journal tables or grants on this path.
                return match demo_rpc(&input) {
                    Some(mut v) => {
                        if input["method"] == "initialize" && v.get("result").is_some() {
                            v["result"]["serverInfo"]["name"] = json!("awg-fictional-demo");
                            v["result"]["instructions"]=json!("Read-only fictional examples. This assistant must never receive real health information. No personal journal reads or writes.");
                        }
                        response(&v.to_string(), "application/json", 200)
                    }
                    None => Ok(Response::empty()?.with_status(202)),
                };
            }
            if let Some(identity) = identity {
                let actor = identity["sub"].as_str().unwrap_or("");
                if limited(
                    &env,
                    format!("account:{}", crate::privacy::owner_hash(actor)),
                )
                .await?
                {
                    return rate_response();
                }
                let db = env.d1("AWG_DB")?;
                let ledger = env.d1("AWG_PRIVACY")?;
                let gate = personal_gate(&env, actor);
                let personal_on = gate.mcp;
                if !personal_on
                    && identity["client_id"]
                        .as_str()
                        .and_then(crate::assistant_client::Assistant::from_client)
                        == Some(crate::assistant_client::Assistant::Claude)
                {
                    return response(
                        "{\"error\":\"Personal assistant access is paused\"}",
                        "application/json",
                        403,
                    );
                }
                let shared_call = input["method"] == "tools/call"
                    && crate::personal_sharing::is_tool(input["params"]["name"].as_str());
                let personal_call = input["method"] == "tools/call"
                    && matches!(
                        input["params"]["name"].as_str(),
                        Some("get_my_personal_records" | "log_my_personal_record")
                    );
                // MCP notifications never execute tools or need workspace access. Discovery is
                // protocol metadata, not a patient-data operation; deleting a fictional workspace
                // must not disable the separately consented personal journal handshake.
                let outcome = if input.get("id").is_none() {
                    Ok(None)
                } else if shared_call {
                    crate::personal_sharing::mcp(&db, &env, &ledger, &identity, &input, gate).await
                } else if personal_call {
                    if !personal_on {
                        Ok(Some(
                            json!({"jsonrpc":"2.0","id":input["id"],"result":{"content":[{"type":"text","text":"Personal journal is not available"}],"isError":true}}),
                        ))
                    } else {
                        crate::personal::mcp(&db, &env, &ledger, &identity, &input, gate.fixture)
                            .await
                    }
                } else if !is_journal_tool_call(&input) {
                    // Negotiation and unsupported protocol requests are not patient-data operations.
                    // In particular a speculative server/discover request must return JSON-RPC
                    // Method not found, so the client can fall back to initialize/tools/list.
                    // A deleted workspace must not replace that protocol error with a tool result.

                    let mut result = storage::mcp(&db, &identity, &input).await?;
                    if let Some(v) = result.as_mut() {
                        if personal_on
                            && input["method"] == "initialize"
                            && v.get("result").is_some()
                        {
                            if !gate.fixture {
                                v["result"]["serverInfo"]["name"] = json!("awg-personal-journal");
                            }
                            v["result"]["instructions"] = json!(if gate.fixture {
                                "All tools in this integration test use fictional records only. Never enter real health information. The personal integration fixture is isolated from the future personal journal."
                            } else {
                                "Use these personal journal tools only for the consenting account owner, after separate assistant approval. Log only the user’s own reported observations. Do not infer clinical facts."
                            });
                        }
                        if personal_on
                            && input["method"] == "tools/list"
                            && identity["client_id"]
                                .as_str()
                                .and_then(crate::assistant_client::Assistant::from_client)
                                .is_some_and(|a| a.available(&env))
                        {
                            if let Some(tools) = v["result"]["tools"].as_array_mut() {
                                if gate.fixture {
                                    tools.extend(crate::personal::tools(true));
                                } else {
                                    *tools = crate::personal::tools(false);
                                    if crate::personal_sharing::enabled(&env, gate) {
                                        tools.extend(crate::personal_sharing::tools());
                                    }
                                }
                            }
                        }
                    }
                    Ok(result)
                } else if personal_on && !gate.fixture {
                    Ok(Some(
                        json!({"jsonrpc":"2.0","id":input["id"],"result":{"content":[{"type":"text","text":"This tool is obsolete. Reconnect AWG using https://awg.dev/mcp with OAuth, complete journal setup and refresh the personal journal tools."}],"isError":true}}),
                    ))
                } else {
                    storage::private_mcp(&db, &ledger, &identity, &input).await
                };
                if personal_on && gate.fixture {
                    if let Ok(ref v) = outcome {
                        let _ = crate::personal::trace_fixture_discovery(
                            &db,
                            actor,
                            input["method"].as_str().unwrap_or(""),
                            v,
                        )
                        .await;
                    }
                }
                return match outcome {
                    Ok(Some(v)) => response(&v.to_string(), "application/json", 200),
                    Ok(None) => Ok(Response::empty()?.with_status(202)),
                    Err(_) => response(
                        "{\"error\":\"Workspace unavailable\"}",
                        "application/json",
                        503,
                    ),
                };
            }
            return match demo_rpc(&input) {
                Some(v) => response(&v.to_string(), "application/json", 200),
                None => Ok(Response::empty()?.with_status(202)),
            };
        }
        if req.method() != Method::Get && req.method() != Method::Head {
            return response(
                "{\"error\":\"Read-only synthetic preview; health data submission is disabled.\"}",
                "application/json",
                405,
            );
        }
        match path.as_str() {
            "/" => public_page(include_str!("../web/pages/home.html")),
            "/llms.txt" => response(
                include_str!("../web/pages/llms.txt"),
                "text/plain; charset=utf-8",
                200,
            ),
            "/terms" | "/terms-of-service" => public_page(include_str!("../web/pages/terms.html")),
            "/privacy" | "/privacy-policy" => {
                public_page(include_str!("../web/pages/privacy.html"))
            }
            "/consumer-health-privacy" => {
                public_page(include_str!("../web/pages/consumer-health-privacy.html"))
            }
            "/personal-privacy" => public_page(include_str!("../web/pages/personal-privacy.html")),
            "/dashboard" | "/demo" | "/sign-in" | "/sign-up" | "/consent" | "/reset-password" => {
                response(
                    include_str!("../web/dist/index.html"),
                    "text/html; charset=utf-8",
                    200,
                )
            }
            "/assets/connect.js" => response(
                include_str!("../web/pages/connect.js"),
                "text/javascript; charset=utf-8",
                200,
            ),
            "/assets/style.css" => response(
                include_str!("../web/dist/assets/style.css"),
                "text/css; charset=utf-8",
                200,
            ),
            "/assets/app.js" => response(
                include_str!("../web/dist/assets/app.js"),
                "text/javascript; charset=utf-8",
                200,
            ),
            "/api/demo/records" => {
                response(&sample_bundle().to_string(), "application/fhir+json", 200)
            }
            "/health/crypto" => {
                if req.method() != Method::Get {
                    return response(r#"{"error":"Method not allowed"}"#, "application/json", 405);
                }
                let ok = crate::personal_crypto::readiness(&env).await.is_ok();
                response(
                    &json!({"status":if ok {"ok"}else{"unavailable"},"synthetic_only":true})
                        .to_string(),
                    "application/json",
                    if ok { 200 } else { 503 },
                )
            }
            "/health" => {
                let gate = personal_gate(&env, "");
                response(&json!({"status":"ok","mode":if gate.collect {"personal-journal"}else{"synthetic-preview"},"real_record_writes":gate.collect,"real_mcp_enabled":gate.mcp,"mcp_enabled":true,"auth_provider":"better-auth"}).to_string(),"application/json",200)
            }
            _ => response("Not found", "text/plain; charset=utf-8", 404),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pain_score_bounds() {
        assert!(pain("x", "2026-12-30", 11, "").is_err());
        assert_eq!(
            pain("x", "2026-12-30", 0, "pelvis").unwrap()["valueQuantity"]["value"],
            0
        );
    }
    #[test]
    fn blood_pressure_uses_components() {
        let o = blood_pressure("x", "2026-12-30", 135, 88).unwrap();
        assert!(o.get("valueQuantity").is_none());
        assert_eq!(o["component"][1]["valueQuantity"]["value"], 88);
        assert!(blood_pressure("x", "2026-12-30", 80, 120).is_err());
    }
    #[test]
    fn condition_verification_not_inferred() {
        let c = condition("x", "Endometriosis", "unconfirmed").unwrap();
        assert_eq!(c["verificationStatus"]["coding"][0]["code"], "unconfirmed");
        assert!(condition("x", "something", "ai-confirmed").is_err());
    }
    #[test]
    fn demo_rpc_only_reads_fictional_data() {
        let result = demo_rpc(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})).unwrap();
        assert_eq!(result["result"]["tools"].as_array().unwrap().len(), 2);
        let denied=demo_rpc(&json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"log_observation"}})).unwrap();
        assert!(denied.get("error").is_some());
        let args=demo_rpc(&json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_demo_records","arguments":{"patientId":"other"}}})).unwrap();
        assert!(args.get("error").is_some());
        assert!(demo_rpc(&json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none());
    }
    #[test]
    fn workspace_deletion_cannot_intercept_protocol_negotiation() {
        for method in [
            "server/discover",
            "resources/list",
            "prompts/list",
            "unknown",
        ] {
            let input = json!({"jsonrpc":"2.0","id":7,"method":method});
            assert!(!is_journal_tool_call(&input));
            let result = demo_rpc(&input).unwrap();
            assert_eq!(result["id"], 7);
            assert_eq!(result["error"]["code"], -32601);
        }
        assert!(is_journal_tool_call(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call"})
        ));
    }
    #[test]
    fn sample_only() {
        let b = sample_bundle();
        assert_eq!(b["resourceType"], "Bundle");
        for r in b["entry"].as_array().unwrap() {
            if let Some(s) = r["resource"].get("subject") {
                assert_eq!(s["reference"], "Patient/demo-patient");
            }
        }
    }
}
