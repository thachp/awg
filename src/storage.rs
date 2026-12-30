//! Account-isolated fictional workspace. No free-form health input.
use crate::{blood_pressure, demo_rpc, pain};
use serde_json::{json, Value};
use worker::{
    d1::{D1Database, D1PreparedStatement},
    wasm_bindgen::JsValue,
    Method, Request, Result,
};
fn q(db: &D1Database, sql: &str, args: &[&str]) -> Result<D1PreparedStatement> {
    db.prepare(sql).bind(
        &args
            .iter()
            .map(|v| JsValue::from_str(v))
            .collect::<Vec<_>>(),
    )
}
const OWNER:&str="SELECT p.id FROM patients p JOIN patient_grants g ON g.patient_id=p.id WHERE p.owner_subject=?1 AND g.actor_subject=?1 AND g.role='owner' AND g.can_read=1 AND g.revoked_at IS NULL AND p.mode='synthetic'";
async fn patient(db: &D1Database, actor: &str) -> Result<Option<String>> {
    q(db, OWNER, &[actor])?.first(Some("id")).await
}
async fn audit(
    db: &D1Database,
    actor: &str,
    p: &str,
    source: &str,
    op: &str,
    outcome: &str,
) -> Result<()> {
    q(db,"INSERT INTO audit_events(actor_subject,patient_id,source,operation,outcome) VALUES (?1,?2,?3,?4,?5)",&[actor,p,source,op,outcome])?.run().await?;
    Ok(())
}
fn denied(msg: &str) -> (u16, Value) {
    (403, json!({"error":msg}))
}
fn valid_key(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
async fn create(db: &D1Database, actor: &str) -> Result<()> {
    db.batch(vec![
 q(db,"INSERT INTO patients(owner_subject) VALUES (?1) ON CONFLICT(owner_subject) DO NOTHING",&[actor])?,
 q(db,"INSERT INTO patient_grants(patient_id,actor_subject,role,can_read,can_record) SELECT id,?1,'owner',1,1 FROM patients WHERE owner_subject=?1 ON CONFLICT(patient_id,actor_subject) DO NOTHING",&[actor])?,
 q(db,"INSERT INTO audit_events(actor_subject,patient_id,source,operation,outcome) SELECT ?1,p.id,'web','profile.create','success' FROM patients p JOIN patient_grants g ON g.patient_id=p.id WHERE p.owner_subject=?1 AND g.actor_subject=?1 AND g.revoked_at IS NULL",&[actor])?
 ]).await?;
    Ok(())
}
async fn read(db: &D1Database, actor: &str, p: &str, client: Option<&str>) -> Result<Value> {
    let c = client.unwrap_or("");
    let gate="EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND can_read=1 AND revoked_at IS NULL) AND (?3='' OR EXISTS(SELECT 1 FROM agent_grants WHERE patient_id=?2 AND actor_subject=?1 AND client_id=?3 AND can_read=1 AND approved_at IS NOT NULL AND revoked_at IS NULL))";
    let source = if client.is_some() { "mcp" } else { "web" };
    let results=db.batch(vec![
 q(db,&format!("INSERT INTO audit_events(actor_subject,patient_id,source,operation,outcome) SELECT ?1,?2,?4,'resource.read','success' WHERE {gate}"),&[actor,p,c,source])?,
 q(db,&format!("SELECT resource_json FROM resource_versions WHERE patient_id=?2 AND {gate} ORDER BY effective_at DESC LIMIT 100"),&[actor,p,c])?,
 q(db,&format!("SELECT 1 AS permitted WHERE {gate}"),&[actor,p,c])?
 ]).await?;
    if results[2].results::<Value>()?.is_empty() {
        return Ok(json!({"error":"Access denied"}));
    }
    let records = results[1]
        .results::<Value>()?
        .into_iter()
        .filter_map(|r| serde_json::from_str::<Value>(r["resource_json"].as_str()?).ok())
        .collect::<Vec<_>>();
    Ok(json!({"synthetic":true,"records":records}))
}
async fn log(
    db: &D1Database,
    actor: &str,
    p: &str,
    client: Option<&str>,
    kind: &str,
    key: &str,
) -> Result<Value> {
    if !valid_key(key) || !["pain", "bp"].contains(&kind) {
        return Ok(json!({"error":"Use a sample type and random UUID, not personal information"}));
    }
    let when = worker::js_sys::Date::new_0()
        .to_iso_string()
        .as_string()
        .unwrap_or_default();
    // Use a generated record ID, never arbitrary clinical input.
    let mut r = if kind == "pain" {
        pain(key, &when, 5, "Sample location").unwrap()
    } else {
        blood_pressure(key, &when, 130, 82).unwrap()
    };
    r["subject"] = json!({"reference":format!("Patient/{p}")});
    let raw = r.to_string();
    let c = client.unwrap_or("");
    let source = if client.is_some() { "mcp" } else { "web" };
    let gate="EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND can_record=1 AND revoked_at IS NULL) AND (?3='' OR EXISTS(SELECT 1 FROM agent_grants WHERE patient_id=?2 AND actor_subject=?1 AND client_id=?3 AND can_record=1 AND approved_at IS NOT NULL AND revoked_at IS NULL))";
    let results=db.batch(vec![
 q(db,&format!("INSERT INTO resource_versions(patient_id,resource_id,version,resource_type,effective_at,actor_subject,operation,idempotency_key,resource_json) SELECT ?2,?4,1,'Observation',?5,?1,'create',?4,?6 WHERE {gate} ON CONFLICT(patient_id,idempotency_key) DO NOTHING"),&[actor,p,c,key,&when,&raw])?,
 q(db,&format!("INSERT INTO audit_events(actor_subject,patient_id,source,operation,outcome,resource_id) SELECT ?1,?2,?5,'resource.create',CASE WHEN changes()=1 THEN 'success' ELSE 'duplicate' END,?4 WHERE {gate}"),&[actor,p,c,key,source])?,
 q(db,&format!("SELECT resource_json FROM resource_versions WHERE patient_id=?2 AND idempotency_key=?4 AND {gate}"),&[actor,p,c,key])?
 ]).await?;
    let rows = results[2].results::<Value>()?;
    if rows.is_empty() {
        return Ok(json!({"error":"Access denied"}));
    }
    let stored = serde_json::from_str::<Value>(rows[0]["resource_json"].as_str().unwrap_or("{}"))
        .unwrap_or(json!({}));
    if stored["code"] != r["code"] {
        return Ok(json!({"error":"Idempotency key already used for a different sample type"}));
    }
    Ok(json!({"synthetic":true,"record":stored}))
}
async fn workspace(db: &D1Database, actor: &str) -> Result<Value> {
    let Some(p) = patient(db, actor).await? else {
        return Ok(json!({"profile":false,"synthetic":true}));
    };
    let r = read(db, actor, &p, None).await?;
    audit(db, actor, &p, "web", "audit.read", "success").await?;
    let audit=q(db,"SELECT at,source,operation,outcome FROM audit_events WHERE patient_id=?2 AND EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND can_read=1 AND revoked_at IS NULL) ORDER BY id DESC LIMIT 30",&[actor,&p])?.all().await?.results::<Value>()?;
    let clients=q(db,"SELECT client_id,can_read,can_record,approved_at,revoked_at FROM agent_grants WHERE patient_id=?2 AND actor_subject=?1 AND EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND can_read=1 AND revoked_at IS NULL)",&[actor,&p])?.all().await?.results::<Value>()?;
    Ok(
        json!({"profile":true,"synthetic":true,"records":r["records"],"audit":audit,"clients":clients}),
    )
}
pub async fn web(req: &mut Request, db: &D1Database, actor: &str) -> Result<(u16, Value)> {
    if req.method() == Method::Get {
        return Ok((200, workspace(db, actor).await?));
    }
    if req.method() != Method::Post {
        return Ok((405, json!({"error":"Method not allowed"})));
    }
    // Bound body length and accept JSON only; browser token is required above.
    if !req
        .headers()
        .get("Content-Type")?
        .is_some_and(|s| s.split(';').next() == Some("application/json"))
    {
        return Ok((415, json!({"error":"Use JSON"})));
    }
    if req
        .headers()
        .get("Content-Length")?
        .is_some_and(|s| s.parse::<usize>().unwrap_or(usize::MAX) > 4096)
    {
        return Ok((413, json!({"error":"Request too large"})));
    }
    let body = req.text().await?;
    if body.len() > 4096 {
        return Ok((413, json!({"error":"Request too large"})));
    }
    let Ok(v) = serde_json::from_str::<Value>(&body) else {
        return Ok((400, json!({"error":"Invalid JSON"})));
    };
    let action = v["action"].as_str().unwrap_or("");
    if action == "create_profile" && v.as_object().is_some_and(|o| o.len() == 1) {
        create(db, actor).await?;
        return Ok((200, workspace(db, actor).await?));
    }
    let Some(p) = patient(db, actor).await? else {
        return Ok(denied("Create a test workspace first"));
    };
    match action {
        "log_sample" if v.as_object().is_some_and(|o| o.len() == 3) => {
            let r = log(
                db,
                actor,
                &p,
                None,
                v["kind"].as_str().unwrap_or(""),
                v["idempotencyKey"].as_str().unwrap_or(""),
            )
            .await?;
            if r.get("error").is_some() {
                return Ok((400, r));
            }
        }
        "approve_client" | "revoke_client" if v.as_object().is_some_and(|o| o.len() == 2) => {
            let client = v["clientId"].as_str().unwrap_or("");
            if client.is_empty() || client.len() > 512 {
                return Ok((400, json!({"error":"Invalid client"})));
            }
            let sql = if action == "approve_client" {
                "UPDATE agent_grants SET can_read=1, can_record=1, approved_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),revoked_at=NULL WHERE patient_id=?2 AND actor_subject=?1 AND client_id=?3 AND revoked_at IS NULL AND EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND role='owner' AND revoked_at IS NULL)"
            } else {
                "UPDATE agent_grants SET can_read=0,can_record=0,revoked_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE patient_id=?2 AND actor_subject=?1 AND client_id=?3 AND EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND role='owner' AND revoked_at IS NULL)"
            };
            let operation = if action == "approve_client" {
                "approved"
            } else {
                "revoked"
            };
            db.batch(vec![q(db,sql,&[actor,&p,client])?,q(db,"INSERT INTO agent_access_events(actor_subject,patient_id,client_id,operation,outcome) SELECT ?1,?2,?3,?4,'success' WHERE changes()=1",&[actor,&p,client,operation])?]).await?;
        }
        _ => {
            return Ok((
                400,
                json!({"error":"Only fictional sample actions are allowed"}),
            ))
        }
    }
    Ok((200, workspace(db, actor).await?))
}
pub async fn mcp(db: &D1Database, identity: &Value, input: &Value) -> Result<Option<Value>> {
    let actor = identity["sub"].as_str().unwrap_or("");
    let client = identity["client_id"].as_str().unwrap_or("");
    let id = input["id"].clone();
    if input["method"] == "initialize" {
        let mut reply = demo_rpc(input);
        if let Some(ref mut v) = reply {
            if v.get("result").is_some() {
                v["result"]["serverInfo"]["name"] = json!("awg-synthetic-private");
                v["result"]["instructions"]=json!("Private test workspace. Fictional samples only. Create a workspace and approve this assistant at https://awg.dev/dashboard. Never enter real health data.");
            }
        }
        return Ok(reply);
    }
    if input["jsonrpc"] != "2.0"
        || input.get("id").is_none()
        || (!id.is_string() && !id.is_number())
    {
        return Ok(demo_rpc(input));
    }
    if input["method"] == "tools/list" {
        return Ok(Some(json!({"jsonrpc":"2.0","id":id,"result":{"tools":[
 {"name":"get_my_test_records","description":"Read fictional records from your approved private test workspace.","inputSchema":{"type":"object","properties":{},"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false}},
 {"name":"log_sample_event","description":"Add a fixed fictional pain or blood pressure sample, never actual health information.","inputSchema":{"type":"object","properties":{"kind":{"type":"string","enum":["pain","bp"]},"idempotencyKey":{"type":"string","description":"A new random UUID; reuse on retry."}},"required":["kind","idempotencyKey"],"additionalProperties":false},"annotations":{"readOnlyHint":false,"destructiveHint":false,"idempotentHint":true}}]}})));
    }
    if input["method"] != "tools/call" {
        return Ok(demo_rpc(input));
    }
    let result = |v: Value| {
        Some(
            json!({"jsonrpc":"2.0","id":id,"result":{"content":[{"type":"text","text":v.to_string()}],"isError":v.get("error").is_some()}}),
        )
    };
    let Some(p) = patient(db, actor).await? else {
        return Ok(result(
            json!({"error":"Create a private synthetic workspace at https://awg.dev/dashboard first."}),
        ));
    };
    db.batch(vec![q(db,"INSERT INTO agent_grants(patient_id,actor_subject,client_id) VALUES (?2,?1,?3) ON CONFLICT DO NOTHING",&[actor,&p,client])?,q(db,"INSERT INTO agent_access_events(actor_subject,patient_id,client_id,operation,outcome) SELECT ?1,?2,?3,'requested','success' WHERE changes()=1",&[actor,&p,client])?]).await?;
    let args = &input["params"]["arguments"];
    let v = match input["params"]["name"].as_str() {
        Some("get_my_test_records")
            if args.is_null() || args.as_object().is_some_and(|o| o.is_empty()) =>
        {
            read(db, actor, &p, Some(client)).await?
        }
        Some("log_sample_event") if args.as_object().is_some_and(|o| o.len() == 2) => {
            log(
                db,
                actor,
                &p,
                Some(client),
                args["kind"].as_str().unwrap_or(""),
                args["idempotencyKey"].as_str().unwrap_or(""),
            )
            .await?
        }
        _ => json!({"error":"Unknown tool or invalid sample arguments"}),
    };
    if v.get("error").is_some() {
        audit(db, actor, &p, "mcp", "access.denied", "denied").await?;
        return Ok(result(
            json!({"error":"Action not completed. Review the assistant permissions in your dashboard. Only fixed fictional samples are accepted."}),
        ));
    }
    Ok(result(v))
}
