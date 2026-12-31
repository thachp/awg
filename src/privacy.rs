//! Synthetic privacy fence: the independent authority is never rewound with patient data.
use crate::storage::q;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use worker::{d1::D1Database, Error, Result};

fn unavailable() -> Error {
    Error::RustError("Privacy authority unavailable or inconsistent".into())
}
pub fn owner_hash(actor: &str) -> String {
    Sha256::digest(format!("awg-privacy-v1:{actor}").as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
pub async fn ready(db: &D1Database, ledger: &D1Database) -> Result<i64> {
    let a = q(
        ledger,
        "SELECT epoch FROM authority WHERE singleton=1 AND pending=0",
        &[],
    )?
    .first::<i64>(Some("epoch"))
    .await?
    .ok_or_else(unavailable)?;
    let b = q(db, "SELECT epoch FROM privacy_epoch WHERE singleton=1", &[])?
        .first::<i64>(Some("epoch"))
        .await?
        .ok_or_else(unavailable)?;
    if a != b {
        return Err(unavailable());
    }
    Ok(a)
}
pub async fn unchanged(db: &D1Database, ledger: &D1Database, epoch: i64) -> Result<()> {
    if ready(db, ledger).await? != epoch {
        return Err(unavailable());
    }
    Ok(())
}
pub async fn deletion(ledger: &D1Database, actor: &str) -> Result<Option<Value>> {
    let hash = owner_hash(actor);
    let row=q(ledger,"SELECT d.requested_at,c.active_purged_at,c.backup_expiry_not_before FROM deletion_requests d LEFT JOIN deletion_completion c USING(owner_hash) WHERE d.owner_hash=?1",&[&hash])?.first::<Value>(None).await?;
    Ok(row.map(|r|json!({"synthetic":true,"profile":false,"deletionPending":true,"requestedAt":r["requested_at"],"activePurgedAt":r["active_purged_at"],"backupExpiryNotBefore":r["backup_expiry_not_before"]})))
}
// Every authorized web mutation reserves a new generation before touching the primary.
// A failed or interrupted mutation deliberately leaves the authority pending.
pub async fn begin(ledger: &D1Database, epoch: i64, actor: &str, action: &str) -> Result<i64> {
    let prior = epoch.to_string();
    let hash = owner_hash(actor);
    let next = epoch.checked_add(1).ok_or_else(unavailable)?.to_string();
    let result=ledger.batch(vec![
      q(ledger,"UPDATE authority SET epoch=CAST(?2 AS INTEGER),pending=1 WHERE singleton=1 AND epoch=CAST(?1 AS INTEGER) AND pending=0",&[&prior,&next])?,
      q(ledger,"INSERT INTO authority_events(epoch,action,owner_hash) SELECT CAST(?1 AS INTEGER),?2,?3 WHERE changes()=1",&[&next,action,&hash])?,
      q(ledger,"SELECT epoch FROM authority_events WHERE epoch=CAST(?1 AS INTEGER) AND changes()=1",&[&next])?
    ]).await?;
    let rows = result[2].results::<Value>()?;
    if rows.len() != 1 {
        return Err(unavailable());
    }
    Ok(epoch + 1)
}
pub async fn finish(db: &D1Database, ledger: &D1Database, epoch: i64) -> Result<()> {
    let next = epoch.to_string();
    let prior = (epoch - 1).to_string();
    let row=q(db,"UPDATE privacy_epoch SET epoch=CAST(?2 AS INTEGER) WHERE singleton=1 AND epoch=CAST(?1 AS INTEGER) RETURNING epoch",&[&prior,&next])?.first::<i64>(Some("epoch")).await?;
    if row != Some(epoch) {
        return Err(unavailable());
    }
    let row=q(ledger,"UPDATE authority SET pending=0 WHERE singleton=1 AND epoch=CAST(?1 AS INTEGER) AND pending=1 RETURNING epoch",&[&next])?.first::<i64>(Some("epoch")).await?;
    if row != Some(epoch) {
        return Err(unavailable());
    }
    unchanged(db, ledger, epoch).await
}
pub async fn request_deletion(
    db: &D1Database,
    ledger: &D1Database,
    actor: &str,
    epoch: i64,
) -> Result<(u16, Value)> {
    let p=q(db,"SELECT p.id FROM patients p JOIN patient_grants g ON g.patient_id=p.id WHERE p.owner_subject=?1 AND p.mode='synthetic' AND g.actor_subject=?1 AND g.role='owner' AND g.revoked_at IS NULL AND g.can_read=1",&[actor])?.first::<String>(Some("id")).await?;
    let Some(p) = p else {
        return Ok((
            403,
            json!({"error":"Only the workspace owner may request deletion"}),
        ));
    };
    let hash = owner_hash(actor);
    let e = epoch.to_string();
    // Tombstone first. If the primary update fails, the pending fence blocks all access.
    q(ledger,"INSERT INTO deletion_requests(owner_hash,patient_id,epoch) VALUES (?1,?2,CAST(?3 AS INTEGER)) ON CONFLICT(owner_hash) DO NOTHING",&[&hash,&p,&e])?.run().await?;
    db.batch(vec![
      q(db,"UPDATE patient_grants SET can_read=0,can_record=0,revoked_at=COALESCE(revoked_at,strftime('%Y-%m-%dT%H:%M:%fZ','now')) WHERE patient_id=?1",&[&p])?,
      q(db,"UPDATE agent_grants SET can_read=0,can_record=0,can_export=0,can_revise=0,can_import=0,revoked_at=COALESCE(revoked_at,strftime('%Y-%m-%dT%H:%M:%fZ','now')) WHERE patient_id=?1",&[&p])?,
      q(db,"UPDATE caregiver_invites SET status='revoked' WHERE patient_id=?1 AND status!='revoked'",&[&p])?
    ]).await?;
    Ok((200, deletion(ledger, actor).await?.ok_or_else(unavailable)?))
}

pub const POLICY_VERSION: &str = "preview-2026-12-30";
pub async fn consent(db: &D1Database, actor: &str) -> Result<Value> {
    let h = owner_hash(actor);
    let row = q(
        db,
        "SELECT collection,sharing,policy_version FROM consumer_consents WHERE owner_hash=?1",
        &[&h],
    )?
    .first::<Value>(None)
    .await?;
    if let Some(mut r) = row {
        if r["policy_version"] != POLICY_VERSION {
            // A new policy never treats old assent as current.
            if r["collection"] == "accepted" {
                r["collection"] = json!("pending")
            }
            if r["sharing"] == "accepted" {
                r["sharing"] = json!("pending")
            }
        }
        r["requiredVersion"] = json!(POLICY_VERSION);
        return Ok(r);
    }
    let existing = q(
        db,
        "SELECT 1 AS present FROM patients WHERE owner_subject=?1 AND mode='synthetic'",
        &[actor],
    )?
    .first::<i64>(Some("present"))
    .await?
    .is_some();
    Ok(
        json!({"collection":if existing{"legacy_preview"}else{"pending"},"sharing":if existing{"legacy_preview"}else{"pending"},"requiredVersion":POLICY_VERSION}),
    )
}
pub async fn set_consent(db: &D1Database, actor: &str, v: &Value) -> Result<(u16, Value)> {
    let choice = v["choice"].as_str().unwrap_or("");
    let state = v["state"].as_str().unwrap_or("");
    if !v.as_object().is_some_and(|o| o.len() == 4)
        || v["version"] != POLICY_VERSION
        || !["collection", "sharing"].contains(&choice)
        || !["accepted", "withdrawn"].contains(&state)
    {
        return Ok((
            400,
            json!({"error":"Choose the current policy and collection or sharing consent explicitly"}),
        ));
    }
    let hash = owner_hash(actor);
    let previous = consent(db, actor).await?;
    // Grandfathered synthetic settings are *not* new user consent. Preserve only the
    // untouched legacy choice in the fictional pilot; production never uses this state.
    let other = if choice == "collection" {
        "sharing"
    } else {
        "collection"
    };
    let other_state = previous[other].as_str().unwrap_or("pending");

    let (collection, sharing) = if choice == "collection" {
        (state, other_state)
    } else {
        (other_state, state)
    };
    let mut batch=vec![
      q(db,"INSERT INTO consumer_consents(owner_hash,collection,sharing,policy_version) VALUES (?1,?2,?3,?4) ON CONFLICT(owner_hash) DO UPDATE SET collection=excluded.collection,sharing=excluded.sharing,policy_version=excluded.policy_version",&[&hash,collection,sharing,POLICY_VERSION])?,
      q(db,"INSERT INTO consumer_consent_events(owner_hash,choice,state,policy_version) VALUES (?1,?2,?3,?4)",&[&hash,choice,state,POLICY_VERSION])?
    ];
    if collection != "accepted" && collection != "legacy_preview" {
        batch.push(q(db,"UPDATE patient_grants SET can_record=0 WHERE actor_subject=?1 AND role='owner' AND patient_id IN (SELECT id FROM patients WHERE owner_subject=?1)",&[actor])?);
        batch.push(q(db,"UPDATE agent_grants SET can_record=0,can_import=0,can_revise=0 WHERE patient_id IN (SELECT id FROM patients WHERE owner_subject=?1)",&[actor])?);
    } else if choice == "collection" {
        batch.push(q(db,"UPDATE patient_grants SET can_record=1 WHERE actor_subject=?1 AND role='owner' AND revoked_at IS NULL AND patient_id IN (SELECT id FROM patients WHERE owner_subject=?1)",&[actor])?);
    }
    if sharing != "accepted" && sharing != "legacy_preview" {
        batch.push(q(db,"UPDATE patient_grants SET can_read=0,can_record=0,revoked_at=COALESCE(revoked_at,strftime('%Y-%m-%dT%H:%M:%fZ','now')) WHERE role='caregiver' AND patient_id IN (SELECT id FROM patients WHERE owner_subject=?1)",&[actor])?);
        batch.push(q(db,"UPDATE agent_grants SET can_read=0,can_record=0,can_export=0,can_import=0,can_revise=0,revoked_at=COALESCE(revoked_at,strftime('%Y-%m-%dT%H:%M:%fZ','now')) WHERE approved_at IS NOT NULL AND patient_id IN (SELECT id FROM patients WHERE owner_subject=?1)",&[actor])?);
        batch.push(q(db,"UPDATE caregiver_invites SET status='revoked' WHERE patient_id IN (SELECT id FROM patients WHERE owner_subject=?1)",&[actor])?);
    }
    db.batch(batch).await?;
    Ok((200, json!({"consent":consent(db,actor).await?})))
}
