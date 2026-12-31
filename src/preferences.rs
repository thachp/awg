use serde_json::{json, Value};
pub fn valid(p: &Value) -> bool {
    p.as_object().is_some_and(|o| o.len() == 2)
        && matches!(p["unitSystem"].as_str(), Some("metric" | "imperial"))
        && p["timezone"]
            .as_str()
            .is_some_and(|s| s.len() <= 80 && s.parse::<chrono_tz::Tz>().is_ok())
}
#[cfg(target_arch = "wasm32")]
pub async fn web(
    req: &mut worker::Request,
    db: &worker::d1::D1Database,
    actor: &str,
) -> worker::Result<(u16, Value)> {
    use crate::{privacy::owner_hash, storage::q};
    use worker::Method;
    let h = owner_hash(actor);
    match req.method() {
        Method::Get => {
            let row = q(db,"SELECT unit_system AS unitSystem, timezone FROM account_display_preferences WHERE owner_hash=?1",&[&h])?.first::<Value>(None).await?;
            Ok((
                200,
                row.unwrap_or(json!({"unitSystem":"imperial","timezone":"UTC","saved":false})),
            ))
        }
        Method::Post => {
            if !req
                .headers()
                .get("Content-Type")?
                .is_some_and(|s| s.split(';').next() == Some("application/json"))
            {
                return Ok((415, json!({"error":"Expected JSON"})));
            }
            let Some(b) = crate::bounded_body(req, 512).await? else {
                return Ok((413, json!({"error":"Request too large"})));
            };
            let p: Value = match serde_json::from_slice(&b) {
                Ok(p) => p,
                Err(_) => return Ok((400, json!({"error":"Invalid JSON"}))),
            };
            if !valid(&p) {
                return Ok((
                    400,
                    json!({"error":"Choose metric or imperial and a valid IANA timezone"}),
                ));
            }
            q(db,"INSERT INTO account_display_preferences(owner_hash,unit_system,timezone) VALUES (?1,?2,?3) ON CONFLICT(owner_hash) DO UPDATE SET unit_system=excluded.unit_system,timezone=excluded.timezone",&[&h,p["unitSystem"].as_str().unwrap(),p["timezone"].as_str().unwrap()])?.run().await?;
            Ok((200, p))
        }
        _ => Ok((405, json!({"error":"Method not allowed"}))),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_exact_scope() {
        assert!(valid(
            &json!({"unitSystem":"imperial","timezone":"America/Los_Angeles"})
        ));
        assert!(!valid(
            &json!({"unitSystem":"imperial","timezone":"+08:00"})
        ));
        assert!(!valid(
            &json!({"unitSystem":"metric","timezone":"UTC","ownerHash":"other"})
        ));
    }
}
