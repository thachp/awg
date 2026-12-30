//! Non-diagnostic descriptive summaries of recorded fictional observations.
use serde_json::{json, Value};
pub const TRACKERS: &[&str] = &[
    "pain",
    "bp",
    "weight",
    "height",
    "heart_rate",
    "temperature",
    "oxygen_saturation",
    "blood_glucose",
    "symptoms",
    "medications",
    "conditions",
    "daily",
];
pub const NUMERIC: &[(&str, &str, &str)] = &[
    ("pain", "72514-3", "Pain"),
    ("weight", "29463-7", "Weight"),
    ("height", "8302-2", "Height"),
    ("heart_rate", "8867-4", "Heart rate"),
    ("temperature", "8310-5", "Temperature"),
    ("oxygen_saturation", "2708-6", "Oxygen saturation"),
    ("blood_glucose", "2339-0", "Blood glucose"),
];
fn date(r: &Value) -> &str {
    r["effectiveDateTime"]
        .as_str()
        .or_else(|| r["recordedDate"].as_str())
        .unwrap_or("")
}
fn code(r: &Value) -> &str {
    r["code"]["coding"][0]["code"].as_str().unwrap_or("")
}
pub fn summarize(records: &[Value]) -> Value {
    let mut sorted = records.iter().collect::<Vec<_>>();
    sorted.sort_by_key(|r| {
        chrono::DateTime::parse_from_rfc3339(date(r))
            .ok()
            .map(|d| d.timestamp_millis())
            .unwrap_or(i64::MIN)
    });
    let mut metrics = Vec::new();
    for (key, loinc, label) in NUMERIC {
        let points=sorted.iter().filter(|r|code(r)==*loinc).filter_map(|r|Some(json!({"at":date(r),"value":r["valueQuantity"]["value"].as_f64()?,"unit":r["valueQuantity"]["code"].as_str()?}))).collect::<Vec<_>>();
        metrics.push(json!({"key":key,"label":label,"points":points,"count":points.len(),"latest":points.last()}));
    }
    let bp=sorted.iter().filter(|r|code(r)=="85354-9").filter_map(|r|Some(json!({"at":date(r),"systolic":r["component"][0]["valueQuantity"]["value"].as_f64()?,"diastolic":r["component"][1]["valueQuantity"]["value"].as_f64()?,"unit":"mmHg"}))).collect::<Vec<_>>();
    let conditions=sorted.iter().filter(|r|r["resourceType"]=="Condition").map(|r|json!({"name":r["code"]["text"],"verification":r["verificationStatus"]["coding"][0]["code"],"recordedAt":date(r)})).collect::<Vec<_>>();
    let count = |typ: &str, status: &str| {
        records
            .iter()
            .filter(|r| r["resourceType"] == typ && (status.is_empty() || r["status"] == status))
            .count()
    };
    json!({"synthetic":true,"recordCount":records.len(),"range":{"first":sorted.first().map(|r|date(r)),"last":sorted.last().map(|r|date(r))},"metrics":metrics,"bloodPressure":{"points":bp,"count":bp.len(),"latest":bp.last()},"conditions":conditions,"medications":{"regimens":count("MedicationStatement",""),"taken":count("MedicationAdministration","completed"),"missed":count("MedicationAdministration","not-done")},"timeline":sorted.into_iter().rev().collect::<Vec<_>>(),"limitations":["Fictional test records only, not medical advice.","At most the latest 100 stored records are included.","Missing entries do not imply a symptom, measurement, or medication dose was absent. No causal conclusions."]})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reported_not_inferred() {
        let r =
            crate::tracking::sample("medication_missed", "x", "2026-12-19T09:00:00Z", "p").unwrap();
        let s = summarize(&[r]);
        assert_eq!(s["medications"]["missed"], 1);
        assert_eq!(s["medications"]["taken"], 0);
        assert!(s["bloodPressure"]["latest"].is_null());
    }
}
