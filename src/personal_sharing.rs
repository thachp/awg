//! Owner-controlled, recipient-bound adult personal-journal sharing.
//! Never expose an owner hash, recipient hash, email or journal key over MCP.
use crate::{
    assistant_client::Assistant,
    personal::{self, GATE, VERSION},
    personal_gate::PersonalGate,
    privacy,
    storage::q,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::{json, Value};
use worker::{d1::D1Database, Env, Error, Method, Request, Result};
const POLICY: &str = "caregiver-2026-12-31-v1";
const META_TIME: &str = "caregiver-metadata-v1";
fn err(s: &str) -> Value {
    json!({"error":s})
}
fn fail() -> Error {
    Error::RustError("Authorized sharing unavailable".into())
}
pub fn enabled(env: &Env, gate: PersonalGate) -> bool {
    gate.collect
        && !gate.fixture
        && env
            .var("AWG_CAREGIVER_MODE")
            .ok()
            .is_some_and(|v| v.to_string() == "enabled")
}
fn random(bytes: usize) -> Result<String> {
    let mut b = vec![0u8; bytes];
    getrandom::getrandom(&mut b).map_err(|_| fail())?;
    Ok(URL_SAFE_NO_PAD.encode(b))
}
fn valid_id(v: &str) -> bool {
    v.len() == 22
        && v.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}
fn valid_code(v: &str) -> bool {
    v.len() == 43
        && v.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}
fn email(v: &str) -> Option<String> {
    let s = v.trim().to_ascii_lowercase();
    let (a, b) = s.split_once('@')?;
    if s.len() > 254
        || a.is_empty()
        || b.is_empty()
        || b.contains('@')
        || !b.contains('.')
        || s.bytes().any(|c| !c.is_ascii_graphic())
    {
        None
    } else {
        Some(s)
    }
}
fn label(v: &Value) -> Option<String> {
    let a = v.as_str()?.trim();
    if a.is_empty() || a.chars().count() > 64 || a.chars().any(|c| c.is_control()) {
        None
    } else {
        Some(a.to_owned())
    }
}
fn hash_code(code: &str) -> String {
    privacy::owner_hash(&format!("caregiver-code-v1:{code}"))
}
fn bind_email(code: &str, email: &str) -> String {
    privacy::owner_hash(&format!("caregiver-email-v1:{code}:{email}"))
}
pub(crate) struct ShareContext {
    pub share_id: String,
    pub caregiver_label: String,
    pub assistant: Option<Assistant>,
    owner_hash: String,
}
/// The caller first checks the exact authenticated recipient and both deletion
/// tombstones. This second, SQL-level gate is re-evaluated on every read/write,
/// including the insert/audit and idempotent read-back. Grant identity is immutable.
pub(crate) fn operation_gate(write: bool, assistant: Option<Assistant>) -> String {
    let permission = if write { "can_write" } else { "can_read" };
    let extra = match assistant {
        Some(a @ (Assistant::ChatGpt | Assistant::Claude)) => {
            let p = a.key();
            // Both the owner's provider-specific authorization and the caregiver's explicit
            // opt-in and current own assistant grant must permit this operation.
            format!(" AND g.owner_{p}=1 AND g.recipient_{p}=1 AND EXISTS(SELECT 1 FROM personal_assistant_grants ag JOIN personal_journals pj ON pj.owner_hash=ag.owner_hash WHERE ag.owner_hash=g.recipient_hash AND ag.client_id='{}' AND ag.{permission}=1 AND pj.collection=1 AND pj.deleting=0 AND pj.policy_version=?2)",a.grant_id())
        }
        Some(Assistant::Grok) => " AND 0=1".into(),
        None => String::new(),
    };
    format!("{GATE} AND EXISTS(SELECT 1 FROM personal_caregiver_access g WHERE g.owner_hash=?1 AND g.share_id=?3 AND g.status='accepted' AND g.policy_version='{POLICY}' AND g.{permission}=1{extra})")
}
async fn decode_meta(
    db: &D1Database,
    env: &Env,
    owner: &str,
    share: &str,
    envelope: &str,
) -> Result<Value> {
    let j = q(
        db,
        "SELECT journal_id FROM personal_journals WHERE owner_hash=?1 AND deleting=0",
        &[owner],
    )?
    .first::<String>(Some("journal_id"))
    .await?
    .ok_or_else(fail)?;
    personal::journal_key(db, env, owner, &j)
        .await?
        .open_record(share, META_TIME, envelope)
        .await
}
async fn accepted(
    db: &D1Database,
    ledger: &D1Database,
    env: &Env,
    actor: &str,
    id: &str,
    write: bool,
    a: Option<Assistant>,
) -> Result<Option<ShareContext>> {
    if !valid_id(id) || a.is_some_and(|a| !a.supports_real() || !a.available(env)) {
        return Ok(None);
    }
    let h = privacy::owner_hash(actor);
    if personal::tombstone(ledger, &h).await?.is_some() {
        return Ok(None);
    }
    let row=q(db,"SELECT owner_hash,encrypted_meta FROM personal_caregiver_access WHERE share_id=?1 AND recipient_hash=?2 AND status='accepted' AND policy_version=?3",&[id,&h,POLICY])?.first::<Value>(None).await?;
    let Some(r) = row else { return Ok(None) };
    let owner = r["owner_hash"].as_str().ok_or_else(fail)?;
    if personal::tombstone(ledger, owner).await?.is_some() {
        return Ok(None);
    }
    let gate = operation_gate(write, a);
    if q(
        db,
        &format!("SELECT 1 AS present WHERE {gate}"),
        &[owner, VERSION, id],
    )?
    .first::<i64>(Some("present"))
    .await?
    .is_none()
    {
        return Ok(None);
    }
    let meta = decode_meta(
        db,
        env,
        owner,
        id,
        r["encrypted_meta"].as_str().ok_or_else(fail)?,
    )
    .await?;
    Ok(Some(ShareContext {
        share_id: id.into(),
        owner_hash: owner.into(),
        caregiver_label: meta["caregiverLabel"].as_str().ok_or_else(fail)?.into(),
        assistant: a,
    }))
}
async fn listing(
    db: &D1Database,
    ledger: &D1Database,
    env: &Env,
    actor: &str,
    on: bool,
) -> Result<Value> {
    let h = privacy::owner_hash(actor);
    if personal::tombstone(ledger, &h).await?.is_some() {
        return Ok(json!({"enabled":false,"owned":[],"shared":[]}));
    }
    let owner_rows=q(db,"SELECT share_id,status,recipient_hash,include_history,can_read,can_write,owner_chatgpt,owner_claude,recipient_chatgpt,recipient_claude,expires_at,encrypted_meta FROM personal_caregiver_access WHERE owner_hash=?1 ORDER BY created_at DESC LIMIT 50",&[&h])?.all().await?.results::<Value>()?;
    let mut owned = vec![];
    for mut r in owner_rows {
        let id = r["share_id"].as_str().ok_or_else(fail)?;
        // Privacy controls remain available if encrypted metadata is unavailable.
        if let Ok(meta) = decode_meta(
            db,
            env,
            &h,
            id,
            r["encrypted_meta"].as_str().ok_or_else(fail)?,
        )
        .await
        {
            r["journalLabel"] = meta["journalLabel"].clone();
            r["caregiverLabel"] = meta["caregiverLabel"].clone();
            r["email"] = meta["email"].clone();
        }
        let o = r.as_object_mut().ok_or_else(fail)?;
        o.remove("encrypted_meta");
        o.remove("recipient_hash");
        owned.push(r);
    }
    let mut shared = vec![];
    if on {
        for r in q(db,"SELECT g.share_id,g.owner_hash,g.include_history,g.can_read,g.can_write,g.owner_chatgpt,g.owner_claude,g.recipient_chatgpt,g.recipient_claude,g.encrypted_meta FROM personal_caregiver_access g JOIN personal_journals j ON j.owner_hash=g.owner_hash WHERE g.recipient_hash=?1 AND g.status='accepted' AND g.policy_version=?2 AND j.collection=1 AND j.deleting=0 AND j.policy_version=?3 ORDER BY g.accepted_at DESC LIMIT 50",&[&h,POLICY,VERSION])?.all().await?.results::<Value>()?{
  let owner=r["owner_hash"].as_str().ok_or_else(fail)?;let id=r["share_id"].as_str().ok_or_else(fail)?;
  if personal::tombstone(ledger,owner).await?.is_some(){continue}
  let meta=decode_meta(db,env,owner,id,r["encrypted_meta"].as_str().ok_or_else(fail)?).await?;
  shared.push(json!({"share_id":id,"journalLabel":meta["journalLabel"],"include_history":r["include_history"],"can_read":r["can_read"],"can_write":r["can_write"],"chatgpt":r["owner_chatgpt"]==1&&r["recipient_chatgpt"]==1,"claude":r["owner_claude"]==1&&r["recipient_claude"]==1}));
 }
    }
    Ok(json!({"enabled":on,"policyVersion":POLICY,"owned":owned,"shared":shared}))
}
pub async fn web(
    req: &mut Request,
    env: &Env,
    db: &D1Database,
    ledger: &D1Database,
    actor: &str,
    verified_email: Option<&str>,
    gate: PersonalGate,
) -> Result<(u16, Value)> {
    let epoch = privacy::ready(db, ledger).await?;
    let h = privacy::owner_hash(actor);
    let on = enabled(env, gate);
    if gate.fixture {
        return Ok((404, err("Sharing unavailable for integration fixtures")));
    }
    if req.method() == Method::Get {
        let value = listing(db, ledger, env, actor, on).await?;
        privacy::unchanged(db, ledger, epoch).await?;
        return Ok((200, value));
    }
    if req.method() != Method::Post {
        return Ok((405, err("Method not allowed")));
    }
    if req.headers().get("Origin")?.as_deref() != Some("https://awg.dev") {
        return Ok((403, err("Origin rejected")));
    }
    if !req
        .headers()
        .get("Content-Type")?
        .is_some_and(|s| s.split(';').next() == Some("application/json"))
    {
        return Ok((415, err("Expected JSON")));
    }
    let Some(bytes) = crate::bounded_body(req, 8192).await? else {
        return Ok((413, err("Request too large")));
    };
    let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
        return Ok((400, err("Invalid JSON")));
    };
    let action = v["action"].as_str().unwrap_or("");
    if personal::tombstone(ledger, &h).await?.is_some() {
        return Ok((403, err("Journal deletion requested")));
    }
    if !on && !matches!(action, "revoke" | "leave") {
        return Ok((403, err("Authorized sharing is paused")));
    }
    let outcome = match action {
        "invite" => {
            let (Some(to), Some(jlabel), Some(clabel)) = (
                v["email"].as_str().and_then(email),
                label(&v["journalLabel"]),
                label(&v["caregiverLabel"]),
            ) else {
                return Ok((
                    400,
                    err("A valid recipient email and journal/caregiver labels are required"),
                ));
            };
            let Some(own) = verified_email.and_then(email) else {
                return Ok((403, err("Verified email required")));
            };
            if own == to {
                return Ok((400, err("Choose a different verified account")));
            }
            let (r, w) = (v["read"] == true, v["write"] == true);
            let include_history = r && v["includeHistory"] == true;
            let (cg, cl) = (v["chatgpt"] == true, v["claude"] == true);
            if (!r && !w)
                || v["policyVersion"] != POLICY
                || v["acknowledged"] != true
                || (cg || cl) && v["providerAcknowledged"] != true
            {
                return Ok((400,err("Approve recipient and selected permissions, including any assistant sharing, explicitly")));
            }
            let j = q(
                db,
                &format!("SELECT journal_id FROM personal_journals WHERE owner_hash=?1 AND {GATE}"),
                &[&h, VERSION],
            )?
            .first::<String>(Some("journal_id"))
            .await?;
            let Some(j) = j else {
                return Ok((
                    403,
                    err("Enable your journal before inviting an authorized user"),
                ));
            };
            if q(
                db,
                "SELECT COUNT(*) n FROM personal_caregiver_access WHERE owner_hash=?1",
                &[&h],
            )?
            .first::<i64>(Some("n"))
            .await?
            .unwrap_or(0)
                >= 48
            {
                return Ok((
                    429,
                    err("Invitation limit reached; contact privacy support"),
                ));
            }
            let id = random(16)?;
            let code = random(32)?;
            let k =
                personal::ensure_key(db, env, &h, &j, "", &format!("{GATE} AND (?3='')")).await?;
            let meta = k
                .seal_record(
                    &id,
                    META_TIME,
                    &json!({"id":id,"journalLabel":jlabel,"caregiverLabel":clabel,"email":to}),
                )
                .await?;
            let n = privacy::begin(ledger, epoch, actor, "caregiver_invite").await?;
            db.batch(vec![q(db,"INSERT INTO personal_caregiver_access(share_id,owner_hash,code_hash,email_binding,encrypted_meta,policy_version,can_read,can_write,owner_chatgpt,owner_claude,include_history) VALUES (?1,?2,?3,?4,?5,?6,CAST(?7 AS INTEGER),CAST(?8 AS INTEGER),CAST(?9 AS INTEGER),CAST(?10 AS INTEGER),CAST(?11 AS INTEGER))",&[&id,&h,&hash_code(&code),&bind_email(&code,&to),&meta,POLICY,bit(r),bit(w),bit(cg),bit(cl),bit(include_history)])?,q(db,"INSERT INTO personal_audit(owner_hash,source,operation,caregiver_ref) VALUES (?1,'web','caregiver.invite',?2)",&[&h,&id])?]).await?;
            privacy::finish(db, ledger, n).await?;
            return Ok((
                200,
                json!({"inviteUrl":format!("https://awg.dev/dashboard#invite={code}"),"share_id":id,"expiresInHours":24}),
            ));
        }
        "inspect_invite" | "accept_invite" => {
            let code = v["code"].as_str().unwrap_or("");
            let Some(own) = verified_email.and_then(email) else {
                return Ok((403, err("Verified email required")));
            };
            if !valid_code(code) {
                return Ok((404, err("Invitation is unavailable for this account")));
            }
            let binding = bind_email(code, &own);
            let row=q(db,"SELECT g.share_id,g.owner_hash,g.encrypted_meta,g.include_history,g.can_read,g.can_write,g.owner_chatgpt,g.owner_claude FROM personal_caregiver_access g JOIN personal_journals j ON j.owner_hash=g.owner_hash WHERE g.code_hash=?1 AND g.email_binding=?2 AND g.status='pending' AND julianday(g.expires_at)>julianday('now') AND g.policy_version=?3 AND j.collection=1 AND j.policy_version=?4 AND j.deleting=0",&[&hash_code(code),&binding,POLICY,VERSION])?.first::<Value>(None).await?;
            let Some(row) = row else {
                return Ok((404, err("Invitation is unavailable for this account")));
            };
            let owner = row["owner_hash"].as_str().ok_or_else(fail)?;
            let id = row["share_id"].as_str().ok_or_else(fail)?;
            if owner == h || personal::tombstone(ledger, owner).await?.is_some() {
                return Ok((404, err("Invitation is unavailable for this account")));
            }
            let meta = decode_meta(
                db,
                env,
                owner,
                id,
                row["encrypted_meta"].as_str().ok_or_else(fail)?,
            )
            .await?;
            if action == "inspect_invite" {
                json!({"journalLabel":meta["journalLabel"],"includeHistory":row["include_history"]==1,"read":row["can_read"]==1,"write":row["can_write"]==1,"chatgpt":row["owner_chatgpt"]==1,"claude":row["owner_claude"]==1,"policyVersion":POLICY})
            } else {
                let cg = v["chatgpt"] == true;
                let cl = v["claude"] == true;
                if v["policyVersion"] != POLICY
                    || v["acknowledged"] != true
                    || v["adult"] != true
                    || (cg || cl) && v["providerAcknowledged"] != true
                    || cg && row["owner_chatgpt"] != 1
                    || cl && row["owner_claude"] != 1
                {
                    return Ok((
                        400,
                        err("Review your role and optional provider permissions explicitly"),
                    ));
                }
                if q(db,"SELECT 1 AS present FROM personal_caregiver_access WHERE owner_hash=?1 AND recipient_hash=?2 AND status='accepted'",&[owner,&h])?.first::<i64>(Some("present")).await?.is_some(){return Ok((409,err("You already have an active invitation for this journal")))}
                let n = privacy::begin(ledger, epoch, actor, "caregiver_accept").await?;
                let updates=db.batch(vec![q(db,"UPDATE personal_caregiver_access SET recipient_hash=?2,recipient_chatgpt=CAST(?3 AS INTEGER),recipient_claude=CAST(?4 AS INTEGER),status='accepted',accepted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),code_hash=NULL,email_binding=NULL WHERE share_id=?1 AND status='pending' AND email_binding=?5 AND julianday(expires_at)>julianday('now') RETURNING share_id",&[id,&h,bit(cg),bit(cl),&binding])?,q(db,"INSERT INTO personal_audit(owner_hash,source,operation,caregiver_ref) SELECT ?1,'web','caregiver.accept',?2 WHERE changes()=1",&[owner,id])?]).await?;
                privacy::finish(db, ledger, n).await?;
                if updates[0].results::<Value>()?.is_empty() {
                    return Ok((404, err("Invitation expired")));
                }
                return Ok((200, json!({"accepted":true,"share_id":id})));
            }
        }
        "revoke" | "leave" => {
            let id = v["share_id"].as_str().unwrap_or("");
            if !valid_id(id) {
                return Ok((400, err("Invalid invitation")));
            }
            let query = if action == "revoke" {
                "SELECT owner_hash FROM personal_caregiver_access WHERE share_id=?1 AND owner_hash=?2 AND status<>'revoked'"
            } else {
                "SELECT owner_hash FROM personal_caregiver_access WHERE share_id=?1 AND recipient_hash=?2 AND status='accepted'"
            };
            let owner = q(db, query, &[id, &h])?
                .first::<String>(Some("owner_hash"))
                .await?;
            let Some(owner) = owner else {
                return Ok((404, err("Invitation unavailable")));
            };
            let n = privacy::begin(ledger, epoch, actor, "caregiver_revoke").await?;
            db.batch(vec![q(db,"UPDATE personal_caregiver_access SET status='revoked',code_hash=NULL,email_binding=NULL,revoked_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE share_id=?1 AND owner_hash=?2 AND status<>'revoked'",&[id,&owner])?,q(db,"INSERT INTO personal_audit(owner_hash,source,operation,caregiver_ref) SELECT ?1,'web','caregiver.revoke',?2 WHERE changes()=1",&[&owner,id])?]).await?;
            privacy::finish(db, ledger, n).await?;
            return Ok((200, json!({"revoked":true})));
        }
        "read" | "log" => {
            let write = action == "log";
            let id = v["share_id"].as_str().unwrap_or("");
            let Some(s) = accepted(db, ledger, env, actor, id, write, None).await? else {
                return Ok((403, err("Shared journal permission unavailable")));
            };
            if write {
                personal::log_with(db, env, &s.owner_hash, None, &v["entry"], false, Some(&s))
                    .await?
            } else {
                let off = v["offset"].as_u64().unwrap_or(0);
                if off > 1_000_000 {
                    return Ok((400, err("Invalid page offset")));
                }
                personal::page_with(db, env, &s.owner_hash, None, off, false, Some(&s)).await?
            }
        }
        _ => return Ok((400, err("Unknown sharing action"))),
    };
    privacy::unchanged(db, ledger, epoch).await?;
    Ok((
        if outcome.get("error").is_some() {
            403
        } else {
            200
        },
        outcome,
    ))
}
fn bit(v: bool) -> &'static str {
    if v {
        "1"
    } else {
        "0"
    }
}
pub fn tools() -> Vec<Value> {
    let mut schema = personal::tools(false)[1]["inputSchema"].clone();
    schema["properties"]["shareId"] = json!({"type":"string","description":"Exact shared-journal ID returned by list_my_shared_journals. Never guess or use your own journal ID."});
    schema["required"]
        .as_array_mut()
        .unwrap()
        .push(json!("shareId"));
    schema["properties"]["reportedBy"] = json!({"type":"string","enum":["observed","owner_reported"],"description":"Whether caregiver personally observed the event or the journal owner reported it to them."});
    schema["required"]
        .as_array_mut()
        .unwrap()
        .push(json!("reportedBy"));
    vec![
        json!({"name":"list_my_shared_journals","description":"List adult personal journals explicitly shared with you and permitted for this authenticated assistant. Returns opaque IDs and independent read/write capabilities, not health records.","inputSchema":{"type":"object","properties":{},"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false}}),
        json!({"name":"get_shared_journal_records","description":"Read a specifically selected authorized journal. Ask the user which journal if unclear. Never access or reveal another person's data without the owner's and caregiver's separate permission.","inputSchema":{"type":"object","properties":{"shareId":{"type":"string","description":"Exact shared journal ID"},"offset":{"type":"integer","minimum":0}},"required":["shareId"],"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false}}),
        json!({"name":"log_shared_journal_record","description":"Append an explicitly reported caregiver observation to a specifically selected shared journal. Confirm the person, actual observation, time and measurement; never infer a diagnosis, claim the owner reported it, or log a hypothetical example.","inputSchema":schema,"annotations":{"readOnlyHint":false,"destructiveHint":false,"idempotentHint":true}}),
    ]
}
pub fn is_tool(name: Option<&str>) -> bool {
    matches!(
        name,
        Some(
            "list_my_shared_journals" | "get_shared_journal_records" | "log_shared_journal_record"
        )
    )
}
pub async fn mcp(
    db: &D1Database,
    env: &Env,
    ledger: &D1Database,
    identity: &Value,
    input: &Value,
    gate: PersonalGate,
) -> Result<Option<Value>> {
    let id = &input["id"];
    let actor = identity["sub"].as_str().ok_or_else(fail)?;
    let Some(assistant) = identity["client_id"]
        .as_str()
        .and_then(Assistant::from_client)
    else {
        return Ok(rpc(id, err("Assistant not authorized")));
    };
    if !enabled(env, gate) || !gate.mcp || !assistant.supports_real() || !assistant.available(env) {
        return Ok(rpc(id, err("Authorized sharing unavailable")));
    }
    let epoch = privacy::ready(db, ledger).await?;
    let args = &input["params"]["arguments"];
    let v = match input["params"]["name"].as_str() {
        Some("list_my_shared_journals")
            if args.is_null() || args.as_object().is_some_and(|o| o.is_empty()) =>
        {
            let listed = listing(db, ledger, env, actor, true).await?;
            let mut shares = vec![];
            if let Some(rs) = listed["shared"].as_array() {
                for r in rs {
                    let share_id = r["share_id"].as_str().ok_or_else(fail)?;
                    let r_ok = accepted(db, ledger, env, actor, share_id, false, Some(assistant))
                        .await?
                        .is_some();
                    let w_ok = accepted(db, ledger, env, actor, share_id, true, Some(assistant))
                        .await?
                        .is_some();
                    if r_ok || w_ok {
                        shares.push(json!({"shareId":share_id,"journalLabel":r["journalLabel"],"canRead":r_ok,"canWrite":w_ok}))
                    }
                }
            }
            json!({"sharedJournals":shares})
        }
        Some("get_shared_journal_records" | "log_shared_journal_record") => {
            let write = input["params"]["name"] == "log_shared_journal_record";
            let share_id = args["shareId"].as_str().unwrap_or("");
            let Some(s) =
                accepted(db, ledger, env, actor, share_id, write, Some(assistant)).await?
            else {
                return Ok(rpc(id, err("Shared journal permission unavailable")));
            };
            if write {
                let mut entry = args.clone();
                if let Some(o) = entry.as_object_mut() {
                    o.remove("shareId");
                }
                personal::log_with(
                    db,
                    env,
                    &s.owner_hash,
                    Some(assistant.grant_id()),
                    &entry,
                    false,
                    Some(&s),
                )
                .await?
            } else {
                if !args
                    .as_object()
                    .is_some_and(|o| o.keys().all(|k| k == "shareId" || k == "offset"))
                {
                    return Ok(rpc(id, err("Invalid arguments")));
                }
                let off = args["offset"].as_u64().unwrap_or(0);
                if off > 1_000_000 {
                    return Ok(rpc(id, err("Invalid page offset")));
                }
                personal::page_with(
                    db,
                    env,
                    &s.owner_hash,
                    Some(assistant.grant_id()),
                    off,
                    false,
                    Some(&s),
                )
                .await?
            }
        }
        _ => err("Unknown sharing tool"),
    };
    privacy::unchanged(db, ledger, epoch).await?;
    Ok(rpc(id, v))
}
fn rpc(id: &Value, v: Value) -> Option<Value> {
    Some(
        json!({"jsonrpc":"2.0","id":id,"result":{"content":[{"type":"text","text":v.to_string()}],"isError":v.get("error").is_some()}}),
    )
}
