//! Account-isolated fictional workspace. No free-form health input.
use crate::{demo_rpc, report, tracking};
use serde_json::{json, Value};
use worker::{
    d1::{D1Database, D1PreparedStatement},
    wasm_bindgen::JsValue,
    Method, Request, Result,
};
pub(crate) fn q(db: &D1Database, sql: &str, args: &[&str]) -> Result<D1PreparedStatement> {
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
pub(crate) fn valid_key(s: &str) -> bool {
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
pub(crate) async fn read(
    db: &D1Database,
    actor: &str,
    p: &str,
    client: Option<&str>,
) -> Result<Value> {
    let c = client.unwrap_or("");
    let gate="EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND can_read=1 AND revoked_at IS NULL) AND (?3='' OR EXISTS(SELECT 1 FROM agent_grants WHERE patient_id=?2 AND actor_subject=?1 AND client_id=?3 AND can_read=1 AND approved_at IS NOT NULL AND revoked_at IS NULL))";
    let source = if client.is_some() { "mcp" } else { "web" };
    let results=db.batch(vec![
 q(db,&format!("INSERT INTO audit_events(actor_subject,patient_id,source,operation,outcome) SELECT ?1,?2,?4,'resource.read','success' WHERE {gate}"),&[actor,p,c,source])?,
 q(db,&format!("SELECT r.resource_json,r.version FROM resource_versions r WHERE patient_id=?2 AND {gate} AND r.version=(SELECT max(v.version) FROM resource_versions v WHERE v.patient_id=r.patient_id AND v.resource_id=r.resource_id) AND r.operation!='void' ORDER BY julianday(r.effective_at) DESC, r.recorded_at DESC LIMIT 100"),&[actor,p,c])?,
 q(db,&format!("SELECT 1 AS permitted WHERE {gate}"),&[actor,p,c])?
 ]).await?;
    if results[2].results::<Value>()?.is_empty() {
        return Ok(json!({"error":"Access denied"}));
    }
    let records = results[1]
        .results::<Value>()?
        .into_iter()
        .filter_map(|r| {
            let mut v = serde_json::from_str::<Value>(r["resource_json"].as_str()?).ok()?;
            v["meta"]["versionId"] = json!(r["version"].as_u64()?.to_string());
            Some(v)
        })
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
    if !valid_key(key) || !tracking::ALL.contains(&kind) {
        return Ok(json!({"error":"Use a sample type and random UUID, not personal information"}));
    }
    let when = worker::js_sys::Date::new_0()
        .to_iso_string()
        .as_string()
        .unwrap_or_default();
    // Use a generated record ID, never arbitrary clinical input.
    let r =
        tracking::sample(kind, key, &when, p).map_err(|e| worker::Error::RustError(e.into()))?;
    let resource_type = r["resourceType"].as_str().unwrap();
    let raw = r.to_string();
    let c = client.unwrap_or("");
    let source = if client.is_some() { "mcp" } else { "web" };
    let gate="EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND can_record=1 AND revoked_at IS NULL) AND (?3='' OR EXISTS(SELECT 1 FROM agent_grants WHERE patient_id=?2 AND actor_subject=?1 AND client_id=?3 AND can_record=1 AND approved_at IS NOT NULL AND revoked_at IS NULL))";
    let results=db.batch(vec![
 q(db,&format!("INSERT INTO resource_versions(patient_id,resource_id,version,resource_type,effective_at,actor_subject,operation,idempotency_key,resource_json) SELECT ?2,?4,1,?7,?5,?1,'create',?4,?6 WHERE {gate} ON CONFLICT(patient_id,idempotency_key) DO NOTHING"),&[actor,p,c,key,&when,&raw,resource_type])?,
 q(db,&format!("INSERT INTO audit_events(actor_subject,patient_id,source,operation,outcome,resource_id) SELECT ?1,?2,?5,'resource.create',CASE WHEN changes()=1 THEN 'success' ELSE 'duplicate' END,?4 WHERE {gate}"),&[actor,p,c,key,source])?,
 q(db,&format!("SELECT resource_json FROM resource_versions WHERE patient_id=?2 AND idempotency_key=?4 AND {gate}"),&[actor,p,c,key])?
 ]).await?;
    let rows = results[2].results::<Value>()?;
    if rows.is_empty() {
        return Ok(json!({"error":"Access denied"}));
    }
    let stored = serde_json::from_str::<Value>(rows[0]["resource_json"].as_str().unwrap_or("{}"))
        .unwrap_or(json!({}));
    if [
        "resourceType",
        "code",
        "status",
        "verificationStatus",
        "medicationCodeableConcept",
    ]
    .iter()
    .any(|k| stored[*k] != r[*k])
    {
        return Ok(json!({"error":"Idempotency key already used for a different sample type"}));
    }
    Ok(json!({"synthetic":true,"record":stored}))
}
async fn workspace(db: &D1Database, actor: &str) -> Result<Value> {
    let shared = crate::controls::shared_workspaces(db, actor).await?;
    let consent = crate::privacy::consent(db, actor).await?;
    let Some(p) = patient(db, actor).await? else {
        return Ok(
            json!({"profile":false,"synthetic":true,"accountRef":actor,"shared":shared,"privacyConsent":consent}),
        );
    };
    let r = read(db, actor, &p, None).await?;
    audit(db, actor, &p, "web", "audit.read", "success").await?;
    // D1 limits compound SELECT terms. Batch scoped queries and merge the
    // small, bounded audit slices instead of one large UNION.
    let gate="WHERE patient_id=?2 AND EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND can_read=1 AND revoked_at IS NULL) ORDER BY at DESC LIMIT 30";
    let streams=[
      "SELECT at,source,operation,outcome FROM audit_events",
      "SELECT at,source,'record.'||operation AS operation,outcome FROM record_control_events",
      "SELECT at,'web' AS source,'assistant.permission' AS operation,'success' AS outcome FROM agent_scope_events",
      "SELECT at,'web' AS source,'caregiver.'||operation AS operation,outcome FROM caregiver_events",
      "SELECT at,source,'import.'||operation AS operation,outcome FROM import_events",
      "SELECT at,'web' AS source,'import.auto_setting' AS operation,'success' AS outcome FROM import_setting_events",
      "SELECT at,'web' AS source,'tracker.preference' AS operation,'success' AS outcome FROM tracker_preference_events",
      "SELECT at,'web' AS source,'assistant.'||operation AS operation,outcome FROM agent_access_events"
    ];
    let statements = streams
        .into_iter()
        .map(|s| q(db, &format!("{s} {gate}"), &[actor, &p]))
        .collect::<Result<Vec<_>>>()?;
    let mut audit = vec![];
    for result in db.batch(statements).await? {
        audit.extend(result.results::<Value>()?);
    }
    audit.sort_by(|a, b| b["at"].as_str().cmp(&a["at"].as_str()));
    audit.truncate(30);
    let clients=q(db,"SELECT client_id,can_read,can_record,can_export,can_revise,can_import,approved_at,revoked_at FROM agent_grants WHERE patient_id=?2 AND actor_subject=?1 AND EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND can_read=1 AND revoked_at IS NULL)",&[actor,&p])?.all().await?.results::<Value>()?;
    let mut imports=q(db,"SELECT batch_id,status,requester_client_id,inserted_count,created_at,approval_mode,variant FROM import_batches WHERE patient_id=?2 AND actor_subject=?1 AND EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND can_read=1 AND revoked_at IS NULL) ORDER BY created_at DESC LIMIT 20",&[actor,&p])?.all().await?.results::<Value>()?;
    let known = r["records"].as_array().cloned().unwrap_or_default();
    let ids=q(db,"SELECT resource_id FROM resource_versions WHERE patient_id=?2 AND (resource_id LIKE 'fixture-history-v1-%' OR resource_id LIKE 'fixture-messy-v1-%') AND EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND can_read=1 AND revoked_at IS NULL)",&[actor,&p])?.all().await?.results::<Value>()?;
    for batch in &mut imports {
        let (mut candidates, flagged) =
            tracking::fixture_candidates(&p, batch["variant"].as_str().unwrap_or("basic"));
        for candidate in &mut candidates {
            let id = candidate["record"]["id"].as_str().unwrap();
            candidate["duplicate"] = json!(ids.iter().any(|r| r["resource_id"] == id));
        }
        batch["candidates"] = json!(candidates);
        batch["flagged"] = json!(flagged);
    }
    let preferences=q(db,"SELECT tracker,visible FROM tracker_preferences WHERE patient_id=?2 AND EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND can_read=1 AND revoked_at IS NULL)",&[actor,&p])?.all().await?.results::<Value>()?;
    let report = report::summarize(&known);
    let caregivers = crate::controls::caregivers(db, actor, &p).await?;
    let voided=q(db,"SELECT r.resource_id,r.version,r.resource_type,r.effective_at FROM resource_versions r WHERE r.patient_id=?2 AND r.operation='void' AND r.version=(SELECT max(v.version) FROM resource_versions v WHERE v.patient_id=r.patient_id AND v.resource_id=r.resource_id) AND EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND role='owner' AND can_read=1 AND revoked_at IS NULL) ORDER BY r.recorded_at DESC LIMIT 100",&[actor,&p])?.all().await?.results::<Value>()?;

    let auto_import=q(db,"SELECT auto_import FROM patient_import_settings WHERE patient_id=?2 AND EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND role='owner' AND can_read=1 AND revoked_at IS NULL)",&[actor,&p])?.first::<i64>(Some("auto_import")).await?.unwrap_or(1)==1;
    Ok(
        json!({"profile":true,"synthetic":true,"records":r["records"],"audit":audit,"clients":clients,"imports":imports,"autoImport":auto_import,"report":report,"trackerPreferences":preferences,"accountRef":actor,"shared":shared,"caregivers":caregivers,"voided":voided,"privacyConsent":consent}),
    )
}
pub async fn web(
    req: &mut Request,
    db: &D1Database,
    ledger: &D1Database,
    actor: &str,
) -> Result<(u16, Value)> {
    let epoch = crate::privacy::ready(db, ledger).await?;
    if let Some(status) = crate::privacy::deletion(ledger, actor).await? {
        crate::privacy::unchanged(db, ledger, epoch).await?;
        return Ok((200, status));
    }
    if req.method() == Method::Get {
        let result = workspace(db, actor).await?;
        crate::privacy::unchanged(db, ledger, epoch).await?;
        return Ok((200, result));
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
    let Some(body) = crate::bounded_body(req, 4096).await? else {
        return Ok((413, json!({"error":"Request too large"})));
    };
    let Ok(v) = serde_json::from_slice::<Value>(&body) else {
        return Ok((400, json!({"error":"Invalid JSON"})));
    };
    let action = v["action"].as_str().unwrap_or("");
    // Reads have a before/after fence; permission and consent mutations advance it.
    let changes_authority = matches!(
        action,
        "create_profile"
            | "accept_caregiver_invite"
            | "create_caregiver_invite"
            | "revoke_caregiver"
            | "approve_client"
            | "revoke_client"
            | "set_auto_import"
            | "approve_import"
            | "reject_import"
            | "request_deletion"
            | "set_client_permission"
            | "set_consent"
    );
    if changes_authority {
        let next = crate::privacy::begin(ledger, epoch, actor, action).await?;
        let result = if action == "set_consent" {
            let (code, data) = crate::privacy::set_consent(db, actor, &v).await?;
            if code == 200 {
                (200, workspace(db, actor).await?)
            } else {
                (code, data)
            }
        } else if action == "request_deletion" {
            if v.as_object().is_some_and(|o| o.len() == 2)
                && v["confirm"] == "DELETE TEST WORKSPACE"
            {
                crate::privacy::request_deletion(db, ledger, actor, next).await?
            } else {
                (
                    400,
                    json!({"error":"Explicit deletion confirmation required"}),
                )
            }
        } else {
            web_action(db, actor, &v).await?
        };
        crate::privacy::finish(db, ledger, next).await?;
        return Ok(result);
    }
    let result = web_action(db, actor, &v).await?;
    crate::privacy::unchanged(db, ledger, epoch).await?;
    Ok(result)
}
async fn web_action(db: &D1Database, actor: &str, v: &Value) -> Result<(u16, Value)> {
    let action = v["action"].as_str().unwrap_or("");
    if action == "create_profile" && v.as_object().is_some_and(|o| o.len() == 1) {
        let c = crate::privacy::consent(db, actor).await?;
        if c["collection"] != "accepted" && c["collection"] != "legacy_preview" {
            return Ok(denied("Accept fictional collection consent first"));
        }
        create(db, actor).await?;
        return Ok((200, workspace(db, actor).await?));
    }
    if action == "accept_caregiver_invite" && v.as_object().is_some_and(|o| o.len() == 2) {
        let result =
            crate::controls::accept_invite(db, actor, v["code"].as_str().unwrap_or("")).await?;
        if result.get("error").is_some() {
            return Ok((400, result));
        }
        return Ok((200, workspace(db, actor).await?));
    }
    if action == "read_shared" && v.as_object().is_some_and(|o| o.len() == 2) {
        let p = v["patientId"].as_str().unwrap_or("");
        let records = crate::controls::read_shared(db, actor, p).await?;
        if records.get("error").is_none() {
            q(db,"INSERT INTO disclosure_events(patient_id,recipient_kind,recipient_ref,operation) VALUES (?1,'caregiver',?2,'read_shared')",&[p,actor])?.run().await?;
        }
        return Ok((
            if records.get("error").is_some() {
                403
            } else {
                200
            },
            records,
        ));
    }
    let Some(p) = patient(db, actor).await? else {
        return Ok(denied("Create a test workspace first"));
    };
    let c = crate::privacy::consent(db, actor).await?;
    if matches!(
        action,
        "approve_client" | "create_caregiver_invite" | "set_client_permission"
    ) && c["sharing"] != "accepted"
        && c["sharing"] != "legacy_preview"
    {
        return Ok(denied("Accept separate sharing consent first"));
    }
    if c["collection"] != "accepted"
        && c["collection"] != "legacy_preview"
        && matches!(
            action,
            "log_sample"
                | "correct_record"
                | "void_record"
                | "preview_import"
                | "commit_import"
                | "auto_import"
                | "approve_import"
                | "set_auto_import"
                | "set_client_permission"
                | "approve_client"
                | "create_caregiver_invite"
        )
    {
        return Ok(denied("Collection consent is not active"));
    }
    match action {
        "correct_record" | "void_record" => {
            let result =
                crate::controls::revise(db, actor, &p, None, &v, action == "void_record").await?;
            if result.get("error").is_some() {
                return Ok((409, result));
            }
        }
        "privacy_access_report" if v.as_object().is_some_and(|o| o.len() == 1) => {
            let mut exported = crate::controls::export(db, actor, &p, None).await?;
            if exported.get("error").is_some() {
                return Ok((403, exported));
            }
            let recipients=q(db,"SELECT recipient_kind,recipient_ref,min(at) AS first_disclosed,max(at) AS last_disclosed,count(*) AS events FROM disclosure_events WHERE patient_id=?1 GROUP BY recipient_kind,recipient_ref ORDER BY first_disclosed LIMIT 1001",&[&p])?.all().await?.results::<Value>()?;
            if recipients.len() > 1000 {
                return Ok((
                    409,
                    json!({"error":"Disclosure history exceeds preview export limit; contact privacy@awg.dev"}),
                ));
            }
            let hash = crate::privacy::owner_hash(actor);
            let choices=q(db,"SELECT choice,state,policy_version,at FROM consumer_consent_events WHERE owner_hash=?1 ORDER BY id LIMIT 1001",&[&hash])?.all().await?.results::<Value>()?;
            if choices.len() > 1000 {
                return Ok((
                    409,
                    json!({"error":"Consent history exceeds preview export limit; contact privacy@awg.dev"}),
                ));
            }
            exported["disclosureRecipients"] = json!(recipients);
            exported["consentHistory"] = json!(choices);
            exported["serviceProviders"] = json!([{"name":"Cloudflare","contact":"https://www.cloudflare.com/privacypolicy/"},{"name":"Google (optional sign-in)","contact":"https://policies.google.com/privacy"}]);
            exported["disclosureNote"]=json!("Only disclosures recorded after this feature launched are listed. Recipient references are account or OAuth client identifiers, not verified provider contact details. Contact privacy@awg.dev for a complete manual rights request.");
            return Ok((200, exported));
        }
        "export_records" if v.as_object().is_some_and(|o| o.len() == 1) => {
            return Ok((200, crate::controls::export(db, actor, &p, None).await?))
        }
        "record_history" if v.as_object().is_some_and(|o| o.len() == 2) => {
            return Ok((
                200,
                crate::controls::history(db, actor, &p, None, v["recordId"].as_str().unwrap_or(""))
                    .await?,
            ))
        }
        "create_caregiver_invite" if v.as_object().is_some_and(|o| o.len() == 2) => {
            let r = crate::controls::invite(db, actor, &p, v["recipient"].as_str().unwrap_or(""))
                .await?;
            return Ok((if r.get("error").is_some() { 400 } else { 200 }, r));
        }
        "revoke_caregiver" if v.as_object().is_some_and(|o| o.len() == 2) => {
            crate::controls::revoke_caregiver(db, actor, &p, v["recipient"].as_str().unwrap_or(""))
                .await?;
        }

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
        "set_tracker" if v.as_object().is_some_and(|o| o.len() == 3) => {
            let tracker = v["tracker"].as_str().unwrap_or("");
            let Some(visible) = v["visible"].as_bool() else {
                return Ok((400, json!({"error":"Explicit boolean required"})));
            };
            if !report::TRACKERS.contains(&tracker) {
                return Ok((400, json!({"error":"Unknown tracker"})));
            }
            let setting = if visible { "1" } else { "0" };
            db.batch(vec![
             q(db,"INSERT INTO tracker_preferences(patient_id,tracker,visible) SELECT ?2,?3,CAST(?4 AS INTEGER) WHERE EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND role='owner' AND can_record=1 AND revoked_at IS NULL) ON CONFLICT(patient_id,tracker) DO UPDATE SET visible=excluded.visible",&[actor,&p,tracker,setting])?,
             q(db,"INSERT INTO tracker_preference_events(patient_id,actor_subject,tracker,visible) SELECT ?2,?1,?3,CAST(?4 AS INTEGER) WHERE changes()=1",&[actor,&p,tracker,setting])?
          ]).await?;
        }
        "set_auto_import" if v.as_object().is_some_and(|o| o.len() == 2) => {
            let Some(enabled) = v["enabled"].as_bool() else {
                return Ok((400, json!({"error":"Explicit boolean required"})));
            };
            let setting = if enabled { "1" } else { "0" };
            db.batch(vec![
              q(db,"INSERT INTO patient_import_settings(patient_id,auto_import) SELECT ?2,CAST(?3 AS INTEGER) WHERE EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND role='owner' AND can_record=1 AND revoked_at IS NULL) ON CONFLICT(patient_id) DO UPDATE SET auto_import=excluded.auto_import,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",&[actor,&p,setting])?,
              q(db,"INSERT INTO import_setting_events(patient_id,actor_subject,auto_import) SELECT ?2,?1,CAST(?3 AS INTEGER) WHERE changes()=1",&[actor,&p,setting])?
            ]).await?;
        }
        "auto_import"
            if v.as_object()
                .is_some_and(|o| o.len() == 2 || (o.len() == 3 && o.contains_key("variant"))) =>
        {
            let r = auto_import(
                db,
                actor,
                &p,
                None,
                v["batchId"].as_str().unwrap_or(""),
                v["variant"].as_str().unwrap_or("basic"),
            )
            .await?;
            if r.get("error").is_some() {
                return Ok((400, r));
            }
        }
        "preview_import"
            if v.as_object()
                .is_some_and(|o| o.len() == 2 || (o.len() == 3 && o.contains_key("variant"))) =>
        {
            let r = preview_import(
                db,
                actor,
                &p,
                None,
                v["batchId"].as_str().unwrap_or(""),
                v["variant"].as_str().unwrap_or("basic"),
            )
            .await?;
            if r.get("error").is_some() {
                return Ok((400, r));
            }
        }
        "commit_import" if v.as_object().is_some_and(|o| o.len() == 2) => {
            let r = commit_import(db, actor, &p, None, v["batchId"].as_str().unwrap_or("")).await?;
            if r.get("error").is_some() {
                return Ok((400, r));
            }
        }
        "approve_import" | "reject_import" if v.as_object().is_some_and(|o| o.len() == 2) => {
            let batch = v["batchId"].as_str().unwrap_or("");
            if !valid_key(batch) {
                return Ok((400, json!({"error":"Invalid batch"})));
            }
            let status = if action == "approve_import" {
                "approved"
            } else {
                "rejected"
            };
            let operation = if action == "approve_import" {
                "approve"
            } else {
                "reject"
            };
            db.batch(vec![q(db,"UPDATE import_batches SET status=?3,approval_mode='manual',reviewed_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE patient_id=?2 AND actor_subject=?1 AND batch_id=?4 AND (status='pending' OR (status='approved' AND approval_mode='auto')) AND EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND role='owner' AND can_record=1 AND revoked_at IS NULL)",&[actor,&p,status,batch])?,q(db,"INSERT INTO import_events(patient_id,actor_subject,batch_id,source,operation,outcome) SELECT ?2,?1,?3,'web',?4,'success' WHERE changes()=1",&[actor,&p,batch,operation])?]).await?;
        }
        "set_client_permission" if v.as_object().is_some_and(|o| o.len() == 4) => {
            let client = v["clientId"].as_str().unwrap_or("");
            let permission = v["permission"].as_str().unwrap_or("");
            let Some(allowed) = v["allowed"].as_bool() else {
                return Ok((400, json!({"error":"Boolean permission required"})));
            };
            if client.is_empty()
                || client.len() > 512
                || ![
                    "can_read",
                    "can_record",
                    "can_export",
                    "can_revise",
                    "can_import",
                ]
                .contains(&permission)
            {
                return Ok((400, json!({"error":"Invalid client or permission"})));
            }
            let enabled = if allowed { "1" } else { "0" };
            db.batch(vec![
              q(db,&format!("UPDATE agent_grants SET {permission}=CAST(?4 AS INTEGER) WHERE patient_id=?2 AND actor_subject=?1 AND client_id=?3 AND approved_at IS NOT NULL AND revoked_at IS NULL AND EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND role='owner' AND can_record=1 AND revoked_at IS NULL)"),&[actor,&p,client,enabled])?,
              q(db,"INSERT INTO agent_scope_events(patient_id,actor_subject,client_id,permission,allowed) SELECT ?2,?1,?3,?4,CAST(?5 AS INTEGER) WHERE changes()=1",&[actor,&p,client,permission,enabled])?
            ]).await?;
        }
        "approve_client" | "revoke_client" if v.as_object().is_some_and(|o| o.len() == 2) => {
            let client = v["clientId"].as_str().unwrap_or("");
            if client.is_empty() || client.len() > 512 {
                return Ok((400, json!({"error":"Invalid client"})));
            }
            let sql = if action == "approve_client" {
                "UPDATE agent_grants SET can_read=1, can_record=1, approved_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),revoked_at=NULL WHERE patient_id=?2 AND actor_subject=?1 AND client_id=?3 AND revoked_at IS NULL AND EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND role='owner' AND revoked_at IS NULL)"
            } else {
                "UPDATE agent_grants SET can_read=0,can_record=0,can_export=0,can_revise=0,can_import=0,revoked_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE patient_id=?2 AND actor_subject=?1 AND client_id=?3 AND EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND role='owner' AND revoked_at IS NULL)"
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
pub async fn private_mcp(
    db: &D1Database,
    ledger: &D1Database,
    identity: &Value,
    input: &Value,
) -> Result<Option<Value>> {
    let epoch = crate::privacy::ready(db, ledger).await?;
    let actor = identity["sub"].as_str().unwrap_or("");
    if crate::privacy::deletion(ledger, actor).await?.is_some() {
        crate::privacy::unchanged(db, ledger, epoch).await?;
        return Ok(Some(
            json!({"jsonrpc":"2.0","id":input["id"],"result":{"isError":true,"content":[{"type":"text","text":"Workspace deletion requested; access blocked"}]}}),
        ));
    }
    let consent = crate::privacy::consent(db, actor).await?;
    if input["method"] == "tools/call"
        && consent["sharing"] != "accepted"
        && consent["sharing"] != "legacy_preview"
    {
        crate::privacy::unchanged(db, ledger, epoch).await?;
        return Ok(Some(
            json!({"jsonrpc":"2.0","id":input["id"],"result":{"isError":true,"content":[{"type":"text","text":"Separate sharing consent is not active"}]}}),
        ));
    }
    let result = mcp(db, identity, input).await?;
    if input["method"] == "tools/call"
        && result
            .as_ref()
            .is_some_and(|r| r["result"]["isError"] == false)
    {
        let client = identity["client_id"].as_str().unwrap_or("");
        let op = input["params"]["name"].as_str().unwrap_or("");
        if let Some(p) = patient(db, actor).await? {
            q(db,"INSERT INTO disclosure_events(patient_id,recipient_kind,recipient_ref,operation) VALUES (?1,'assistant',?2,?3)",&[&p,client,op])?.run().await?;
        }
    }
    crate::privacy::unchanged(db, ledger, epoch).await?;
    Ok(result)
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
        let mut tools = vec![
            json!({"name":"get_my_test_records","description":"Read fictional records from your approved private test workspace.","inputSchema":{"type":"object","properties":{},"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false}}),
        ];
        for (name, kinds, desc) in [
            (
                "log_sample_event",
                tracking::ALL,
                "Add any fixed fictional record.",
            ),
            (
                "log_test_symptom",
                tracking::SYMPTOMS,
                "Add a fictional symptom or pain event.",
            ),
            (
                "log_test_vital",
                tracking::VITALS,
                "Add a fictional vital sign.",
            ),
            (
                "log_test_condition",
                tracking::CONDITIONS,
                "Add a fictional suspected or confirmed condition.",
            ),
            (
                "log_test_medication",
                tracking::MEDICATIONS,
                "Add a fictional medication schedule, taken dose or missed dose.",
            ),
            (
                "log_test_daily_event",
                tracking::DAILY,
                "Add a fictional food, fluid, urine, bowel or cycle observation.",
            ),
        ] {
            tools.push(json!({"name":name,"description":format!("{desc} Never submit real health information."),"inputSchema":{"type":"object","properties":{"kind":{"type":"string","enum":kinds},"idempotencyKey":{"type":"string","description":"A new random UUID; reuse on retry."}},"required":["kind","idempotencyKey"],"additionalProperties":false},"annotations":{"readOnlyHint":false,"destructiveHint":false,"idempotentHint":true}}));
        }
        tools.push(json!({"name":"get_test_report","description":"Generate a private fictional care report with descriptive trends, recorded conditions, medication counts and full included timeline. Not medical advice.","inputSchema":{"type":"object","properties":{},"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false}}));
        tools.extend(crate::controls::tools());
        tools.extend(import_tools());
        return Ok(Some(
            json!({"jsonrpc":"2.0","id":id,"result":{"tools":tools}}),
        ));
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
        Some("export_test_records")
            if args.is_null() || args.as_object().is_some_and(|o| o.is_empty()) =>
        {
            crate::controls::export(db, actor, &p, Some(client)).await?
        }
        Some("get_test_record_history") if args.as_object().is_some_and(|o| o.len() == 1) => {
            crate::controls::history(
                db,
                actor,
                &p,
                Some(client),
                args["recordId"].as_str().unwrap_or(""),
            )
            .await?
        }
        Some("correct_test_record" | "void_test_record") => {
            crate::controls::revise(
                db,
                actor,
                &p,
                Some(client),
                args,
                input["params"]["name"] == "void_test_record",
            )
            .await?
        }
        Some("get_test_report")
            if args.is_null() || args.as_object().is_some_and(|o| o.is_empty()) =>
        {
            let r = read(db, actor, &p, Some(client)).await?;
            if r.get("error").is_some() {
                r
            } else {
                report::summarize(r["records"].as_array().map(Vec::as_slice).unwrap_or(&[]))
            }
        }
        Some("get_my_test_records")
            if args.is_null() || args.as_object().is_some_and(|o| o.is_empty()) =>
        {
            read(db, actor, &p, Some(client)).await?
        }
        Some(
            name @ ("log_sample_event"
            | "log_test_symptom"
            | "log_test_vital"
            | "log_test_condition"
            | "log_test_medication"
            | "log_test_daily_event"),
        ) if args.as_object().is_some_and(|o| o.len() == 2) => {
            let kinds = match name {
                "log_test_symptom" => tracking::SYMPTOMS,
                "log_test_vital" => tracking::VITALS,
                "log_test_condition" => tracking::CONDITIONS,
                "log_test_medication" => tracking::MEDICATIONS,
                "log_test_daily_event" => tracking::DAILY,
                _ => tracking::ALL,
            };
            let kind = args["kind"].as_str().unwrap_or("");
            if !kinds.contains(&kind) {
                json!({"error":"Invalid sample type"})
            } else {
                log(
                    db,
                    actor,
                    &p,
                    Some(client),
                    kind,
                    args["idempotencyKey"].as_str().unwrap_or(""),
                )
                .await?
            }
        }
        Some("import_test_journal")
            if args
                .as_object()
                .is_some_and(|o| o.len() == 1 || (o.len() == 2 && o.contains_key("variant"))) =>
        {
            auto_import(
                db,
                actor,
                &p,
                Some(client),
                args["batchId"].as_str().unwrap_or(""),
                args["variant"].as_str().unwrap_or("basic"),
            )
            .await?
        }
        Some("preview_test_import")
            if args
                .as_object()
                .is_some_and(|o| o.len() == 1 || (o.len() == 2 && o.contains_key("variant"))) =>
        {
            preview_import(
                db,
                actor,
                &p,
                Some(client),
                args["batchId"].as_str().unwrap_or(""),
                args["variant"].as_str().unwrap_or("basic"),
            )
            .await?
        }
        Some("commit_test_import") if args.as_object().is_some_and(|o| o.len() == 1) => {
            commit_import(
                db,
                actor,
                &p,
                Some(client),
                args["batchId"].as_str().unwrap_or(""),
            )
            .await?
        }
        _ => json!({"error":"Unknown tool or invalid sample arguments"}),
    };
    if v.get("error").is_some() {
        audit(db, actor, &p, "mcp", "access.denied", "denied").await?;
        return Ok(result(
            json!({"error":format!("{} Review assistant permissions or import approval in the dashboard. Only fixed fictional samples are accepted.",v["error"].as_str().unwrap_or("Action not completed."))}),
        ));
    }
    Ok(result(v))
}

fn import_tools() -> Vec<Value> {
    ["preview_test_import","commit_test_import","import_test_journal"].into_iter().map(|name|{
 let mut properties=json!({"batchId":{"type":"string","description":"Random UUID for a new preview; reuse the same UUID to commit."}});
 if name!="commit_test_import"{properties["variant"]=json!({"type":"string","enum":["basic","messy"],"description":"Choose a fixed fictional history; messy includes invalid dates, conflicting readings and unit conversions.","default":"basic"});}
 json!({"name":name,"description":if name=="preview_test_import"{"Preview a fixed fictional historical journal. Exclude uncertain rows; no health records are written."}else if name=="import_test_journal"{"Import the fictional journal in one step when auto-import is enabled; otherwise preview. Skip duplicates and exclude invalid or conflicting rows."}else{"Commit the reviewed fictional import after owner approval. Repeated imports do not duplicate records."},"inputSchema":{"type":"object","properties":properties,"required":["batchId"],"additionalProperties":false},"annotations":{"readOnlyHint":false,"destructiveHint":false,"idempotentHint":true}})
 }).collect()
}
const IMPORT_GATE:&str="EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND can_read=1 AND can_record=1 AND role='owner' AND revoked_at IS NULL) AND (?3='' OR EXISTS(SELECT 1 FROM agent_grants WHERE patient_id=?2 AND actor_subject=?1 AND client_id=?3 AND can_read=1 AND can_record=1 AND can_import=1 AND approved_at IS NOT NULL AND revoked_at IS NULL))";
async fn preview_import(
    db: &D1Database,
    actor: &str,
    p: &str,
    client: Option<&str>,
    batch: &str,
    variant: &str,
) -> Result<Value> {
    if !valid_key(batch) || !["basic", "messy"].contains(&variant) {
        return Ok(json!({"error":"A random UUID is required"}));
    }
    let c = client.unwrap_or("");
    let source = if client.is_some() { "mcp" } else { "web" };
    let rows=db.batch(vec![
 q(db,&format!("INSERT INTO import_batches(patient_id,actor_subject,requester_client_id,batch_id,fixture,status,variant) SELECT ?2,?1,?3,?4,'sample-history-v1','pending',?5 WHERE {IMPORT_GATE} ON CONFLICT DO NOTHING"),&[actor,p,c,batch,variant])?,
 q(db,&format!("INSERT INTO import_events(patient_id,actor_subject,batch_id,source,operation,outcome) SELECT ?2,?1,?4,?5,'preview','success' WHERE changes()=1 AND {IMPORT_GATE}"),&[actor,p,c,batch,source])?,
 q(db,&format!("SELECT status,variant FROM import_batches WHERE patient_id=?2 AND actor_subject=?1 AND requester_client_id=?3 AND batch_id=?4 AND {IMPORT_GATE}"),&[actor,p,c,batch])?
 ]).await?;
    let status = rows[2].results::<Value>()?;
    if status.is_empty() {
        return Ok(json!({"error":"Access denied"}));
    }
    if status[0]["variant"] != variant {
        return Ok(json!({"error":"Batch ID belongs to a different fixture"}));
    }
    let (mut candidates, flagged) = tracking::fixture_candidates(p, variant);
    for entry in &mut candidates {
        let id = entry["record"]["id"].as_str().unwrap();
        let exists=q(db,&format!("SELECT 1 AS found FROM resource_versions WHERE patient_id=?2 AND resource_id=?4 AND {IMPORT_GATE}"),&[actor,p,c,id])?.first::<Value>(None).await?.is_some();
        entry["duplicate"] = json!(exists);
    }
    Ok(
        json!({"synthetic":true,"batchId":batch,"status":status[0]["status"],"variant":variant,"candidates":candidates,"flagged":flagged,"next":"Review and approve this batch on https://awg.dev/dashboard before committing."}),
    )
}
async fn commit_import(
    db: &D1Database,
    actor: &str,
    p: &str,
    client: Option<&str>,
    batch: &str,
) -> Result<Value> {
    if !valid_key(batch) {
        return Ok(json!({"error":"Invalid batch"}));
    }
    let c = client.unwrap_or("");
    let source = if client.is_some() { "mcp" } else { "web" };
    let gate=format!("{IMPORT_GATE} AND EXISTS(SELECT 1 FROM import_batches WHERE patient_id=?2 AND actor_subject=?1 AND batch_id=?4 AND requester_client_id=?3 AND status='approved' AND (approval_mode='manual' OR COALESCE((SELECT auto_import FROM patient_import_settings WHERE patient_id=?2),1)=1))");
    let Some(batch_row)=q(db,&format!("SELECT variant FROM import_batches WHERE patient_id=?2 AND actor_subject=?1 AND requester_client_id=?3 AND batch_id=?4 AND {IMPORT_GATE}"),&[actor,p,c,batch])?.first::<Value>(None).await? else{return Ok(json!({"error":"Import not found or access denied"}))};
    let variant = batch_row["variant"].as_str().unwrap_or("basic");
    let (candidates, flagged) = tracking::fixture_candidates(p, variant);
    let mut statements = vec![];
    // In the same D1 batch as authorization and writes. Existing fixture IDs are
    // stable across previews, so replaying even a new batch cannot duplicate rows.
    for v in &candidates {
        let r = &v["record"];
        let id = r["id"].as_str().unwrap();
        let typ = r["resourceType"].as_str().unwrap();
        let date = v["effective_at"].as_str().unwrap();
        let raw = r.to_string();
        statements.push(q(db,&format!("INSERT INTO resource_versions(patient_id,resource_id,version,resource_type,effective_at,actor_subject,operation,idempotency_key,resource_json) SELECT ?2,?5,1,?6,?7,?1,'create',?5,?8 WHERE {gate} ON CONFLICT DO NOTHING"),&[actor,p,c,batch,id,typ,date,&raw])?);
        // Record insert versus duplicate immediately, then use that audit row to update the batch count.
        statements.push(q(db,&format!("INSERT INTO audit_events(actor_subject,patient_id,source,operation,outcome,resource_id) SELECT ?1,?2,?6,'resource.create',CASE WHEN changes()=1 THEN 'success' ELSE 'duplicate' END,?5 WHERE {gate}"),&[actor,p,c,batch,id,source])?);
        statements.push(q(db,&format!("UPDATE import_batches SET inserted_count=inserted_count+COALESCE((SELECT CASE WHEN outcome='success' THEN 1 ELSE 0 END FROM audit_events WHERE patient_id=?2 AND actor_subject=?1 AND resource_id=?5 ORDER BY id DESC LIMIT 1),0) WHERE patient_id=?2 AND batch_id=?4 AND {gate}"),&[actor,p,c,batch,id])?);
    }
    statements.push(q(db,&format!("UPDATE import_batches SET status='committed',committed_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE patient_id=?2 AND batch_id=?4 AND {gate}"),&[actor,p,c,batch])?);
    statements.push(q(db,&format!("INSERT INTO import_events(patient_id,actor_subject,batch_id,source,operation,outcome) SELECT ?2,?1,?4,?5,'commit','success' WHERE changes()=1 AND {IMPORT_GATE}"),&[actor,p,c,batch,source])?);
    statements.push(q(db,&format!("SELECT status,inserted_count FROM import_batches WHERE patient_id=?2 AND actor_subject=?1 AND requester_client_id=?3 AND batch_id=?4 AND {IMPORT_GATE}"),&[actor,p,c,batch])?);
    let result = db.batch(statements).await?;
    let rows = result.last().unwrap().results::<Value>()?;
    if rows.first().is_none_or(|r| r["status"] != "committed") {
        return Ok(json!({"error":"Import requires explicit owner approval"}));
    }
    let count = rows[0]["inserted_count"].as_u64().unwrap_or(0);
    Ok(
        json!({"synthetic":true,"batchId":batch,"status":"committed","saved":count,"skipped_existing":candidates.len() as u64-count.min(candidates.len() as u64),"flagged":flagged}),
    )
}

// The patient-owned setting (on by default for fictional workspaces) is checked in the database, not in the AI tool.
// A preview request remains non-writing regardless of this setting.
async fn auto_import(
    db: &D1Database,
    actor: &str,
    p: &str,
    client: Option<&str>,
    batch: &str,
    variant: &str,
) -> Result<Value> {
    let preview = preview_import(db, actor, p, client, batch, variant).await?;
    if preview.get("error").is_some() {
        return Ok(preview);
    }
    if preview["status"] == "committed" {
        return commit_import(db, actor, p, client, batch).await;
    }
    if preview["status"] == "rejected" {
        return Ok(json!({"error":"The owner rejected this import."}));
    }
    let c = client.unwrap_or("");
    let source = if client.is_some() { "mcp" } else { "web" };
    let rows=db.batch(vec![
 q(db,&format!("UPDATE import_batches SET status='approved',approval_mode='auto',reviewed_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE patient_id=?2 AND actor_subject=?1 AND requester_client_id=?3 AND batch_id=?4 AND status='pending' AND {IMPORT_GATE} AND COALESCE((SELECT auto_import FROM patient_import_settings WHERE patient_id=?2),1)=1"),&[actor,p,c,batch])?,
 q(db,&format!("INSERT INTO import_events(patient_id,actor_subject,batch_id,source,operation,outcome) SELECT ?2,?1,?4,?5,'approve','success' WHERE changes()=1 AND {IMPORT_GATE}"),&[actor,p,c,batch,source])?,
 q(db,&format!("SELECT status,approval_mode FROM import_batches WHERE patient_id=?2 AND actor_subject=?1 AND requester_client_id=?3 AND batch_id=?4 AND {IMPORT_GATE}"),&[actor,p,c,batch])?
 ]).await?;
    let status = rows[2].results::<Value>()?;
    if status.first().is_some_and(|r| r["status"] == "approved") {
        return commit_import(db, actor, p, client, batch).await;
    }
    Ok(preview)
}
