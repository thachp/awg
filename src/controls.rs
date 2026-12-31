//! Synthetic workspace data controls. Patient access is always rechecked in SQL.
use crate::{
    storage::{q, read, valid_key},
    tracking,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use worker::{d1::D1Database, Result};
const READ:&str="EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND role='owner' AND can_read=1 AND revoked_at IS NULL) AND (?3='' OR EXISTS(SELECT 1 FROM agent_grants WHERE patient_id=?2 AND actor_subject=?1 AND client_id=?3 AND can_read=1 AND approved_at IS NOT NULL AND revoked_at IS NULL))";
const EXPORT:&str="EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND role='owner' AND can_read=1 AND revoked_at IS NULL) AND (?3='' OR EXISTS(SELECT 1 FROM agent_grants WHERE patient_id=?2 AND actor_subject=?1 AND client_id=?3 AND can_read=1 AND can_export=1 AND approved_at IS NOT NULL AND revoked_at IS NULL))";
const WRITE:&str="EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND role='owner' AND can_record=1 AND revoked_at IS NULL) AND (?3='' OR EXISTS(SELECT 1 FROM agent_grants WHERE patient_id=?2 AND actor_subject=?1 AND client_id=?3 AND can_record=1 AND can_revise=1 AND approved_at IS NOT NULL AND revoked_at IS NULL))";
fn error(msg: &str) -> Value {
    json!({"error":msg})
}
fn safe_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'.')
}
fn account_ref(s: &str) -> bool {
    s.starts_with("user_")
        && s.len() <= 100
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}
pub fn tools() -> Vec<Value> {
    vec![
        json!({"name":"export_test_records","description":"Export the owner's fictional active records as FHIR Bundle and CSV and include version history. No external sharing.","inputSchema":{"type":"object","properties":{},"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false}}),
        json!({"name":"get_test_record_history","description":"Read the full immutable revision history of a fictional record owned by this workspace.","inputSchema":{"type":"object","properties":{"recordId":{"type":"string"}},"required":["recordId"],"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false}}),
        json!({"name":"correct_test_record","description":"Append a fixed fictional replacement of the same FHIR resource type. Supply the latest version and unique UUID; preserves prior history. Do not use for real health information.","inputSchema":{"type":"object","properties":{"recordId":{"type":"string"},"expectedVersion":{"type":"integer","minimum":1},"kind":{"type":"string","enum":tracking::ALL},"idempotencyKey":{"type":"string"}},"required":["recordId","expectedVersion","kind","idempotencyKey"],"additionalProperties":false},"annotations":{"readOnlyHint":false,"destructiveHint":false,"idempotentHint":true}}),
        json!({"name":"void_test_record","description":"Mark one erroneous fictional entry void using current version and UUID. It disappears from active views but remains in history. No physical deletion.","inputSchema":{"type":"object","properties":{"recordId":{"type":"string"},"expectedVersion":{"type":"integer","minimum":1},"idempotencyKey":{"type":"string"}},"required":["recordId","expectedVersion","idempotencyKey"],"additionalProperties":false},"annotations":{"readOnlyHint":false,"destructiveHint":true,"idempotentHint":true}}),
    ]
}
fn with_version(row: &Value) -> Value {
    let mut r = serde_json::from_str::<Value>(row["resource_json"].as_str().unwrap_or("{}"))
        .unwrap_or(json!({}));
    r["meta"]["versionId"] = json!(row["version"].as_u64().unwrap_or(0).to_string());
    r
}
pub async fn revise(
    db: &D1Database,
    actor: &str,
    p: &str,
    client: Option<&str>,
    v: &Value,
    void: bool,
) -> Result<Value> {
    let allowed = if void {
        vec!["recordId", "expectedVersion", "idempotencyKey"]
    } else {
        vec!["recordId", "expectedVersion", "kind", "idempotencyKey"]
    };
    if !v.as_object().is_some_and(|o| {
        o.keys()
            .all(|k| allowed.contains(&k.as_str()) || (client.is_none() && k == "action"))
            && allowed.iter().all(|k| o.contains_key(*k))
    }) {
        return Ok(error("Unexpected or missing parameters"));
    }
    let c = client.unwrap_or("");
    let src = if client.is_some() { "mcp" } else { "web" };
    let rid = v["recordId"].as_str().unwrap_or("");
    let key = v["idempotencyKey"].as_str().unwrap_or("");
    let Some(version) = v["expectedVersion"]
        .as_u64()
        .filter(|n| *n > 0 && *n <= i32::MAX as u64)
    else {
        return Ok(error("Current version required"));
    };
    let op = if void { "void" } else { "correct" };
    if !safe_id(rid) || !valid_key(key) {
        return Ok(error("Invalid record ID or UUID"));
    }
    let Some(old)=q(db,&format!("SELECT resource_json,version,resource_type,effective_at,operation FROM resource_versions WHERE patient_id=?2 AND resource_id=?4 AND {WRITE} ORDER BY version DESC LIMIT 1"),&[actor,p,c,rid])?.first::<Value>(None).await? else{return Ok(error("Record not found or access denied"))};
    // Replay is bound to the same record, operation, actor, and prior version.
    let prior=q(db,&format!("SELECT resource_json,version,resource_id,operation,actor_subject FROM resource_versions WHERE patient_id=?2 AND idempotency_key=?4 AND {WRITE}"),&[actor,p,c,key])?.first::<Value>(None).await?;
    if let Some(row) = prior {
        if row["resource_id"] == rid
            && row["operation"] == op
            && row["actor_subject"] == actor
            && row["version"].as_u64() == Some(version + 1)
        {
            return Ok(
                json!({"synthetic":true,"record":with_version(&row),"operation":op,"duplicate":true}),
            );
        }
        return Ok(error("Idempotency key already used"));
    }
    if old["version"].as_u64() != Some(version) || old["operation"] == "void" {
        return Ok(error(
            "Version conflict or record already voided; refresh first",
        ));
    }
    let typ = old["resource_type"].as_str().unwrap_or("");
    let at = old["effective_at"].as_str().unwrap_or("");
    let mut r = if void {
        let mut r = with_version(&old);
        if typ == "Condition" {
            r["verificationStatus"] = json!({"coding":[{"system":"http://terminology.hl7.org/CodeSystem/condition-ver-status","code":"entered-in-error"}]});
            r.as_object_mut().unwrap().remove("clinicalStatus");
        } else {
            r["status"] = json!("entered-in-error");
        }
        r
    } else {
        let kind = v["kind"].as_str().unwrap_or("");
        let Ok(mut r) = tracking::sample(kind, rid, at, p) else {
            return Ok(error("Select a valid fictional replacement"));
        };
        if r["resourceType"] != typ {
            return Ok(error("Replacement must have the same FHIR resource type"));
        }
        // A correction to an example pain reading provides a visibly different score.
        if kind == "pain" {
            r["valueQuantity"]["value"] = json!(3)
        }
        r
    };
    let prior = with_version(&old);
    if let Some(identifier) = prior.get("identifier") {
        r["identifier"] = identifier.clone();
    }
    r["meta"]["versionId"] = json!((version + 1).to_string());
    let raw = r.to_string();
    let ver = version.to_string();
    let next = (version + 1).to_string();
    let gate=format!("{WRITE} AND EXISTS(SELECT 1 FROM resource_versions r WHERE r.patient_id=?2 AND r.resource_id=?4 AND r.version=CAST(?5 AS INTEGER) AND r.operation!='void' AND r.version=(SELECT max(v.version) FROM resource_versions v WHERE v.patient_id=r.patient_id AND v.resource_id=r.resource_id))");
    let rows=db.batch(vec![
 q(db,&format!("INSERT INTO resource_versions(patient_id,resource_id,version,resource_type,effective_at,actor_subject,operation,idempotency_key,resource_json) SELECT ?2,?4,CAST(?6 AS INTEGER),?7,?8,?1,?9,?10,?11 WHERE {gate} ON CONFLICT DO NOTHING"),&[actor,p,c,rid,&ver,&next,typ,at,op,key,&raw])?,
 q(db,"INSERT INTO record_control_events(patient_id,actor_subject,resource_id,operation,source,outcome) SELECT ?2,?1,?3,?4,?5,'success' WHERE changes()=1",&[actor,p,rid,op,src])?,
 q(db,&format!("SELECT resource_json,version FROM resource_versions WHERE patient_id=?2 AND resource_id=?4 AND idempotency_key=?5 AND actor_subject=?1 AND operation=?6 AND version=CAST(?7 AS INTEGER) AND {WRITE}"),&[actor,p,c,rid,key,op,&next])?
 ]).await?;
    let data = rows[2].results::<Value>()?;
    let Some(row) = data.first() else {
        return Ok(error("Version conflict or access denied"));
    };
    Ok(json!({"synthetic":true,"record":with_version(row),"operation":op}))
}
pub async fn history(
    db: &D1Database,
    actor: &str,
    p: &str,
    client: Option<&str>,
    rid: &str,
) -> Result<Value> {
    if !safe_id(rid) {
        return Ok(error("Invalid record ID"));
    }
    let c = client.unwrap_or("");
    let src = if client.is_some() { "mcp" } else { "web" };
    let results=db.batch(vec![
 q(db,&format!("INSERT INTO record_control_events(patient_id,actor_subject,resource_id,operation,source,outcome) SELECT ?2,?1,?4,'history.read',?5,'success' WHERE {READ} AND EXISTS(SELECT 1 FROM resource_versions WHERE patient_id=?2 AND resource_id=?4)"),&[actor,p,c,rid,src])?,
 q(db,&format!("SELECT resource_json,version,operation,recorded_at FROM resource_versions WHERE patient_id=?2 AND resource_id=?4 AND {READ} ORDER BY version DESC"),&[actor,p,c,rid])?
 ]).await?;
    let rows = results[1].results::<Value>()?;
    if rows.is_empty() {
        return Ok(error("Record not found or access denied"));
    }
    Ok(
        json!({"synthetic":true,"recordId":rid,"versions":rows.iter().map(|r|json!({"record":with_version(r),"operation":r["operation"],"recordedAt":r["recorded_at"],"version":r["version"]})).collect::<Vec<_>>() }),
    )
}
fn csv_cell(s: &str) -> String {
    let safe = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{}", s)
    } else {
        s.to_string()
    };
    format!("\"{}\"", safe.replace('"', "\"\""))
}
pub async fn export(db: &D1Database, actor: &str, p: &str, client: Option<&str>) -> Result<Value> {
    let c = client.unwrap_or("");
    let src = if client.is_some() { "mcp" } else { "web" };
    let results=db.batch(vec![
 q(db,&format!("SELECT 1 AS permitted WHERE {EXPORT}"),&[actor,p,c])?,
 q(db,&format!("SELECT resource_json,resource_id,version,resource_type,effective_at,operation,recorded_at FROM resource_versions WHERE patient_id=?2 AND {EXPORT} ORDER BY resource_id,version LIMIT 1001"),&[actor,p,c])?,
 q(db,&format!("INSERT INTO record_control_events(patient_id,actor_subject,operation,source,outcome) SELECT ?2,?1,'export',?4,'success' WHERE {EXPORT}"),&[actor,p,c,src])?
 ]).await?;
    if results[0].results::<Value>()?.is_empty() {
        return Ok(error("Access denied"));
    }
    let rows = results[1].results::<Value>()?;
    if rows.len() > 1000 {
        return Ok(error(
            "Export exceeds this preview's limit; no truncated export returned",
        ));
    }
    let mut latest = std::collections::BTreeMap::new();
    let mut history = vec![];
    for row in &rows {
        latest.insert(row["resource_id"].as_str().unwrap_or(""), row);
        history.push(json!({"record":with_version(row),"operation":row["operation"],"recordedAt":row["recorded_at"]}));
    }
    let mut active = vec![
        json!({"resource":{"resourceType":"Patient","id":p,"name":[{"text":"Fictional test workspace"}]}}),
    ];
    let mut csv = String::from(
        "resource_id,version,resource_type,effective_at,operation,recorded_at,fhir_json\r\n",
    );
    for row in latest.values() {
        if row["operation"] != "void" {
            active.push(json!({"resource":with_version(row)}));
        }
    }
    for row in &rows {
        let record = with_version(row).to_string();
        let values = [
            row["resource_id"].as_str().unwrap_or("").to_string(),
            row["version"].to_string(),
            row["resource_type"].as_str().unwrap_or("").into(),
            row["effective_at"].as_str().unwrap_or("").into(),
            row["operation"].as_str().unwrap_or("").into(),
            row["recorded_at"].as_str().unwrap_or("").into(),
            record,
        ];
        csv.push_str(
            &values
                .iter()
                .map(|s| csv_cell(s))
                .collect::<Vec<_>>()
                .join(","),
        );
        csv.push_str("\r\n");
    }
    Ok(
        json!({"synthetic":true,"activeRecordCount":active.len()-1,"versionCount":history.len(),"bundle":{"resourceType":"Bundle","type":"collection","entry":active},"history":history,"csv":csv}),
    )
}
fn hash(s: &str) -> String {
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
pub async fn shared_workspaces(db: &D1Database, actor: &str) -> Result<Vec<Value>> {
    q(db,"SELECT p.id AS patientId FROM patients p JOIN patient_grants g ON p.id=g.patient_id WHERE g.actor_subject=?1 AND g.role='caregiver' AND g.can_read=1 AND g.revoked_at IS NULL AND p.mode='synthetic'",&[actor])?.all().await?.results::<Value>()
}
pub async fn caregivers(db: &D1Database, actor: &str, p: &str) -> Result<Value> {
    let grants=q(db,"SELECT actor_subject AS recipient,revoked_at FROM patient_grants WHERE patient_id=?2 AND role='caregiver' AND EXISTS(SELECT 1 FROM patients p JOIN patient_grants g ON g.patient_id=p.id WHERE p.id=?2 AND p.owner_subject=?1 AND g.actor_subject=?1 AND g.revoked_at IS NULL)",&[actor,p])?.all().await?.results::<Value>()?;
    let invites=q(db,"SELECT recipient_subject AS recipient,status,expires_at FROM caregiver_invites WHERE patient_id=?2 AND owner_subject=?1 AND EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND role='owner' AND revoked_at IS NULL) ORDER BY created_at DESC LIMIT 30",&[actor,p])?.all().await?.results::<Value>()?;
    Ok(json!({"grants":grants,"invites":invites}))
}
pub async fn invite(db: &D1Database, actor: &str, p: &str, recipient: &str) -> Result<Value> {
    if !account_ref(recipient) || recipient == actor {
        return Ok(error("Enter another signed-in test account's reference"));
    }
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes)
        .map_err(|_| worker::Error::RustError("Random generator unavailable".into()))?;
    let code = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let h = hash(&code);
    let r=db.batch(vec![
 q(db,"INSERT INTO caregiver_invites(patient_id,owner_subject,recipient_subject,token_hash,status) SELECT ?2,?1,?3,?4,'pending' WHERE EXISTS(SELECT 1 FROM patients p JOIN patient_grants g ON g.patient_id=p.id WHERE p.id=?2 AND p.owner_subject=?1 AND g.actor_subject=?1 AND g.role='owner' AND g.can_record=1 AND g.revoked_at IS NULL)",&[actor,p,recipient,&h])?,
 q(db,"INSERT INTO caregiver_events(patient_id,actor_subject,recipient_subject,operation,outcome) SELECT ?2,?1,?3,'invite','success' WHERE changes()=1",&[actor,p,recipient])?,
 q(db,"SELECT expires_at FROM caregiver_invites WHERE token_hash=?1 AND owner_subject=?2",&[&h,actor])?
 ]).await?;
    let rows = r[2].results::<Value>()?;
    let Some(row) = rows.first() else {
        return Ok(error("Access denied"));
    };
    Ok(
        json!({"synthetic":true,"inviteCode":code,"expiresAt":row["expires_at"],"permission":"read-only","note":"Share privately only with the specified test account. No email has been sent."}),
    )
}
pub async fn accept_invite(db: &D1Database, actor: &str, code: &str) -> Result<Value> {
    if code.len() != 64 || !code.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Ok(error("Invalid or expired invitation"));
    }
    let h = hash(code);
    let owner=q(db,"SELECT owner_subject FROM caregiver_invites WHERE token_hash=?1 AND recipient_subject=?2 AND status='pending'",&[&h,actor])?.first::<String>(Some("owner_subject")).await?;
    let Some(owner) = owner else {
        return Ok(error("Invalid, expired or revoked invitation"));
    };
    let c = crate::privacy::consent(db, &owner).await?;
    if c["sharing"] != "accepted" && c["sharing"] != "legacy_preview" {
        return Ok(error("Sharing consent is not active"));
    }
    let gate="i.token_hash=?2 AND i.recipient_subject=?1 AND i.status='pending' AND julianday(i.expires_at)>julianday('now') AND EXISTS(SELECT 1 FROM patients p JOIN patient_grants g ON p.id=g.patient_id WHERE p.id=i.patient_id AND p.owner_subject=i.owner_subject AND g.actor_subject=i.owner_subject AND g.role='owner' AND g.revoked_at IS NULL)";
    let result=db.batch(vec![
 q(db,&format!("INSERT INTO patient_grants(patient_id,actor_subject,role,can_read,can_record) SELECT i.patient_id,?1,'caregiver',1,0 FROM caregiver_invites i WHERE {gate} ON CONFLICT(patient_id,actor_subject) DO UPDATE SET role='caregiver',can_read=1,can_record=0,revoked_at=NULL WHERE patient_grants.role='caregiver'"),&[actor,&h])?,
 q(db,&format!("INSERT INTO caregiver_events(patient_id,actor_subject,recipient_subject,operation,outcome) SELECT i.patient_id,?1,?1,'accept','success' FROM caregiver_invites i WHERE {gate} AND changes()=1"),&[actor,&h])?,
 q(db,&format!("UPDATE caregiver_invites AS i SET status='accepted',accepted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE {gate} AND changes()=1"),&[actor,&h])?,
 q(db,"SELECT 1 AS accepted FROM caregiver_invites WHERE token_hash=?2 AND recipient_subject=?1 AND status='accepted' AND EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=caregiver_invites.patient_id AND actor_subject=?1 AND role='caregiver' AND revoked_at IS NULL)",&[actor,&h])?
 ]).await?;
    if result[3].results::<Value>()?.is_empty() {
        return Ok(error("Invalid, expired or revoked invitation"));
    }
    Ok(json!({"synthetic":true,"accepted":true}))
}
pub async fn revoke_caregiver(
    db: &D1Database,
    actor: &str,
    p: &str,
    recipient: &str,
) -> Result<()> {
    if !account_ref(recipient) || recipient == actor {
        return Ok(());
    }
    let gate="EXISTS(SELECT 1 FROM patients p JOIN patient_grants g ON g.patient_id=p.id WHERE p.id=?2 AND p.owner_subject=?1 AND g.actor_subject=?1 AND g.role='owner' AND g.revoked_at IS NULL)";
    db.batch(vec![
 q(db,&format!("UPDATE patient_grants SET revoked_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),can_read=0,can_record=0 WHERE patient_id=?2 AND actor_subject=?3 AND role='caregiver' AND {gate}"),&[actor,p,recipient])?,
 q(db,"INSERT INTO caregiver_events(patient_id,actor_subject,recipient_subject,operation,outcome) SELECT ?2,?1,?3,'revoke','success' WHERE changes()=1",&[actor,p,recipient])?,
 q(db,&format!("UPDATE caregiver_invites SET status='revoked' WHERE patient_id=?2 AND owner_subject=?1 AND recipient_subject=?3 AND status='pending' AND {gate}"),&[actor,p,recipient])?,
 q(db,"INSERT INTO caregiver_events(patient_id,actor_subject,recipient_subject,operation,outcome) SELECT ?2,?1,?3,'cancel','success' WHERE changes()>0",&[actor,p,recipient])?
 ]).await?;
    Ok(())
}
pub async fn read_shared(db: &D1Database, actor: &str, p: &str) -> Result<Value> {
    if !safe_id(p) {
        return Ok(error("Access denied"));
    }
    // read() checks the current patient grant in its own batch; there is no
    // caregiver write route and no assistant access to shared workspaces.
    let check=q(db,"SELECT 1 AS permitted FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND role='caregiver' AND can_read=1 AND revoked_at IS NULL",&[actor,p])?.first::<Value>(None).await?;
    if check.is_none() {
        return Ok(error("Access denied"));
    }
    let owner = q(db, "SELECT owner_subject FROM patients WHERE id=?1", &[p])?
        .first::<String>(Some("owner_subject"))
        .await?;
    let Some(owner) = owner else {
        return Ok(error("Access denied"));
    };
    let c = crate::privacy::consent(db, &owner).await?;
    if c["sharing"] != "accepted" && c["sharing"] != "legacy_preview" {
        return Ok(error("Sharing consent is not active"));
    }
    read(db, actor, p, None).await
}
