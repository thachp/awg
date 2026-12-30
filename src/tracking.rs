//! FHIR R4-compatible tracking examples. The hosted pilot accepts only these presets.
use crate::{blood_pressure, condition, pain};
use serde_json::{json, Value};

pub const VITALS: &[&str] = &[
    "bp",
    "weight",
    "height",
    "heart_rate",
    "temperature",
    "oxygen_saturation",
    "blood_glucose",
];
pub const SYMPTOMS: &[&str] = &["pain", "nausea", "fatigue"];
pub const CONDITIONS: &[&str] = &["condition_suspected", "condition_confirmed"];
pub const MEDICATIONS: &[&str] = &[
    "medication_regimen",
    "medication_taken",
    "medication_missed",
];
pub const DAILY: &[&str] = &["meal", "fluid", "urine", "bowel_movement", "cycle"];
pub const ALL: &[&str] = &[
    "pain",
    "bp",
    "weight",
    "height",
    "heart_rate",
    "temperature",
    "oxygen_saturation",
    "blood_glucose",
    "nausea",
    "fatigue",
    "condition_suspected",
    "condition_confirmed",
    "medication_regimen",
    "medication_taken",
    "medication_missed",
    "meal",
    "fluid",
    "urine",
    "bowel_movement",
    "cycle",
];

pub fn sample(kind: &str, id: &str, time: &str, patient: &str) -> Result<Value, &'static str> {
    let mut r = match kind {
        "pain" => pain(id, time, 5, "Sample lower abdomen")?,
        "bp" => blood_pressure(id, time, 130, 82)?,
        "condition_suspected" | "condition_confirmed" => {
            let mut c = condition(
                id,
                if kind == "condition_suspected" {
                    "Example suspected condition"
                } else {
                    "Example clinician-confirmed condition"
                },
                if kind == "condition_suspected" {
                    "unconfirmed"
                } else {
                    "confirmed"
                },
            )?;
            c["recordedDate"] = json!(time);
            c["note"] = json!([{"text":if kind=="condition_suspected"{"Fictional patient-reported suspicion; not a diagnosis."}else{"Fictional example of clinician-confirmed status; no real clinician confirmation."}}]);
            c
        }
        "medication_regimen" => {
            json!({"resourceType":"MedicationStatement","id":id,"status":"intended","medicationCodeableConcept":{"text":"Fictional medication A"},"effectiveDateTime":time,"dateAsserted":time,"dosage":[{"text":"Fictional schedule, not medical advice","timing":{"repeat":{"frequency":1,"period":1,"periodUnit":"d"}}}]})
        }
        "medication_taken" | "medication_missed" => {
            let mut m = json!({"resourceType":"MedicationAdministration","id":id,"status":if kind=="medication_taken"{"completed"}else{"not-done"},"medicationCodeableConcept":{"text":"Fictional medication A"},"effectiveDateTime":time});
            if kind == "medication_taken" {
                m["note"] = json!([{"text":"Fictional self-reported administration."}]);
            } else {
                m["statusReason"] = json!([{"text":"Fictional missed dose"}]);
            }
            m
        }
        "weight" => quantity(
            id,
            time,
            "29463-7",
            "Body weight",
            70.0,
            "kg",
            "vital-signs",
        ),
        "height" => quantity(
            id,
            time,
            "8302-2",
            "Body height",
            165.0,
            "cm",
            "vital-signs",
        ),
        "heart_rate" => quantity(
            id,
            time,
            "8867-4",
            "Heart rate",
            72.0,
            "/min",
            "vital-signs",
        ),
        "temperature" => quantity(
            id,
            time,
            "8310-5",
            "Body temperature",
            36.8,
            "Cel",
            "vital-signs",
        ),
        "oxygen_saturation" => quantity(
            id,
            time,
            "2708-6",
            "Oxygen saturation",
            98.0,
            "%",
            "vital-signs",
        ),
        "blood_glucose" => quantity(
            id,
            time,
            "2339-0",
            "Blood glucose",
            95.0,
            "mg/dL",
            "laboratory",
        ),
        "nausea" => symptom(id, time, "Nausea", "Moderate"),
        "fatigue" => symptom(id, time, "Fatigue", "Mild"),
        "meal" => event(id, time, "Meal", "Fictional breakfast"),
        "fluid" => event(id, time, "Fluid intake", "Fictional glass of water"),
        "urine" => event(id, time, "Urination", "Fictional normal output"),
        "bowel_movement" => event(id, time, "Bowel movement", "Fictional formed stool"),
        "cycle" => event(id, time, "Menstrual cycle", "Fictional cycle day 1"),
        _ => return Err("Unknown fictional event type"),
    };
    r["subject"] = json!({"reference":format!("Patient/{patient}")});
    r["meta"] = json!({"tag":[{"system":"https://awg.dev/codes/data-mode","code":"synthetic","display":"Fictional example"}]});
    Ok(r)
}
fn quantity(
    id: &str,
    time: &str,
    code: &str,
    label: &str,
    value: f64,
    unit: &str,
    category: &str,
) -> Value {
    json!({"resourceType":"Observation","id":id,"status":"final","category":[{"coding":[{"system":"http://terminology.hl7.org/CodeSystem/observation-category","code":category}]}],"code":{"coding":[{"system":"http://loinc.org","code":code,"display":label}],"text":label},"effectiveDateTime":time,"valueQuantity":{"value":value,"unit":unit,"system":"http://unitsofmeasure.org","code":unit}})
}
fn event(id: &str, time: &str, label: &str, value: &str) -> Value {
    json!({"resourceType":"Observation","id":id,"status":"final","category":[{"coding":[{"system":"http://terminology.hl7.org/CodeSystem/observation-category","code":"survey"}]}],"code":{"text":label},"effectiveDateTime":time,"valueString":value})
}
fn symptom(id: &str, time: &str, label: &str, value: &str) -> Value {
    event(id, time, label, value)
}

// The import fixture is immutable. Missing dates and unknown types are deliberately
// not invented. Neither arbitrary notes nor actual files are accepted by the live pilot.
const FIXTURE:&str="2026-12-20T08:00:00-08:00,bp\n2026-12-20T09:30:00-08:00,pain\n2026-12-20T12:00:00-08:00,meal\n,medication_taken\n2026-12-20T15:00:00-08:00,unknown";
pub fn import_candidates(patient: &str) -> (Vec<Value>, Vec<Value>) {
    let mut valid = vec![];
    let mut flagged = vec![];
    for (index, line) in FIXTURE.lines().enumerate() {
        let (date, kind) = line.split_once(',').unwrap();
        if date.is_empty() {
            flagged.push(json!({"row":index+1,"reason":"Missing timestamp; excluded"}));
            continue;
        }
        let id = format!("fixture-history-v1-{}", index + 1);
        match sample(kind, &id, date, patient) {
            Ok(mut r) => {
                r["identifier"] =
                    json!([{"system":"https://awg.dev/import/sample-history-v1","value":id}]);
                valid.push(json!({"row":index+1,"kind":kind,"effective_at":date,"record":r}));
            }
            Err(_) => flagged.push(json!({"row":index+1,"reason":"Unknown event type; excluded"})),
        }
    }
    (valid, flagged)
}
// A second fixed fixture exercises timestamp validation, units, conflicts and duplicates.
const MESSY: &str = "2026-12-18T08:00:00-08:00,weight,154,lb
2026-12-18T09:00:00-08:00,pain,7,score
2026-12-18T09:00:00-08:00,pain,7,score
2026-12-18T10:00:00-08:00,bp,128/80,mmHg
2026-12-18T10:00:00-08:00,bp,145/90,mmHg
2026-02-30T08:00:00-08:00,weight,70,kg
2026-12-18T12:00:00,temperature,98.6,F
2026-12-18T13:00:00-08:00,pain,15,score
2026-12-18T14:00:00-08:00,temperature,98.6,F
2026-12-18T15:00:00-08:00,weight,75,unknown
2026-12-18T16:00:00-08:00,height,65,in";
pub fn messy_candidates(patient: &str) -> (Vec<Value>, Vec<Value>) {
    use std::collections::{BTreeMap, BTreeSet};
    let mut entries: BTreeMap<(String, String), (usize, Value)> = BTreeMap::new();
    let mut conflicts = BTreeSet::new();
    let mut flagged = vec![];
    for (index, line) in MESSY.lines().enumerate() {
        let row = index + 1;
        let fields = line.split(',').collect::<Vec<_>>();
        let err = |reason: &str| json!({"row":row,"reason":reason});
        if fields.len() != 4 {
            flagged.push(err("Malformed row"));
            continue;
        }
        let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(fields[0]) else {
            flagged.push(err("Missing timezone or invalid timestamp; excluded"));
            continue;
        };
        let when = parsed.to_utc().to_rfc3339();
        let kind = fields[1];
        let val = fields[2];
        let unit = fields[3];
        let id = format!("fixture-messy-v1-{row}");
        let mut r = match kind {
            "pain" if unit == "score" => match val
                .parse::<u8>()
                .ok()
                .and_then(|v| pain(&id, &when, v, "Fictional location").ok())
            {
                Some(r) => r,
                None => {
                    flagged.push(err("Invalid pain score; excluded"));
                    continue;
                }
            },
            "bp" if unit == "mmHg" => match val.split_once('/').and_then(|(a, b)| {
                blood_pressure(&id, &when, a.parse().ok()?, b.parse().ok()?).ok()
            }) {
                Some(r) => r,
                None => {
                    flagged.push(err("Invalid blood pressure; excluded"));
                    continue;
                }
            },
            "weight" | "height" | "temperature" => {
                let Some(n) = val.parse::<f64>().ok().filter(|v| v.is_finite()) else {
                    flagged.push(err("Invalid numeric value; excluded"));
                    continue;
                };
                let normalized = match (kind, unit) {
                    ("weight", "kg") => Some(n),
                    ("weight", "lb") => Some(n * 0.45359237),
                    ("height", "cm") => Some(n),
                    ("height", "in") => Some(n * 2.54),
                    ("temperature", "Cel") => Some(n),
                    ("temperature", "F") => Some((n - 32.0) * 5.0 / 9.0),
                    _ => None,
                };
                let Some(n) = normalized.filter(|n| *n > 0.0 && *n < 1000.0) else {
                    flagged.push(err("Unknown unit or invalid measurement; excluded"));
                    continue;
                };
                let mut r = sample(kind, &id, &when, patient).unwrap();
                r["valueQuantity"]["value"] = json!((n * 100.0).round() / 100.0);
                r
            }
            _ => {
                flagged.push(err("Unsupported event type or unit; excluded"));
                continue;
            }
        };
        r["subject"] = json!({"reference":format!("Patient/{patient}")});
        r["meta"] =
            json!({"tag":[{"system":"https://awg.dev/codes/data-mode","code":"synthetic"}]});
        r["identifier"] = json!([{"system":"https://awg.dev/import/sample-messy-v1","value":id}]);
        let key = (when.clone(), kind.to_string());
        if conflicts.contains(&key) {
            flagged.push(err("Conflicting readings at same time; excluded"));
            continue;
        }
        if let Some((old_row, old)) = entries.get(&key) {
            let same = old["record"]["valueQuantity"] == r["valueQuantity"]
                && old["record"]["component"] == r["component"];
            if same {
                flagged.push(err("Exact duplicate source row; skipped"));
                continue;
            }
            flagged.push(
                json!({"row":old_row,"reason":"Conflicting readings at same time; excluded"}),
            );
            flagged.push(err("Conflicting readings at same time; excluded"));
            entries.remove(&key);
            conflicts.insert(key);
            continue;
        }
        entries.insert(
            key,
            (
                row,
                json!({"row":row,"kind":kind,"effective_at":when,"record":r}),
            ),
        );
    }
    let mut valid = entries.into_values().map(|(_, v)| v).collect::<Vec<_>>();
    valid.sort_by_key(|v| v["row"].as_u64().unwrap_or(0));
    flagged.sort_by_key(|v| v["row"].as_u64().unwrap_or(0));
    (valid, flagged)
}
pub fn fixture_candidates(patient: &str, variant: &str) -> (Vec<Value>, Vec<Value>) {
    if variant == "messy" {
        messy_candidates(patient)
    } else {
        import_candidates(patient)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_examples_are_patient_scoped_and_fictional() {
        for k in ALL {
            let r = sample(k, "test-id", "2026-12-30T00:00:00Z", "test-patient").unwrap();
            assert_eq!(r["subject"]["reference"], "Patient/test-patient");
            assert_eq!(r["meta"]["tag"][0]["code"], "synthetic");
            assert!(r["resourceType"].is_string());
        }
        assert!(sample("arbitrary", "x", "t", "p").is_err());
    }
    #[test]
    fn medication_schedule_and_administration_are_separate() {
        assert_eq!(
            sample("medication_regimen", "x", "t", "p").unwrap()["resourceType"],
            "MedicationStatement"
        );
        assert_eq!(
            sample("medication_missed", "x", "t", "p").unwrap()["status"],
            "not-done"
        );
        assert_eq!(
            sample("medication_taken", "x", "t", "p").unwrap()["status"],
            "completed"
        );
    }
    #[test]
    fn suspected_is_not_confirmed() {
        assert_eq!(
            sample("condition_suspected", "x", "t", "p").unwrap()["verificationStatus"]["coding"]
                [0]["code"],
            "unconfirmed"
        );
    }
    #[test]
    fn messy_fixture_flags_conflicts_and_normalizes_units() {
        let (v, f) = messy_candidates("p");
        assert_eq!(v.len(), 4);
        assert_eq!(f.len(), 7);
        assert_eq!(v[0]["record"]["valueQuantity"]["code"], "kg");
        assert_eq!(v[0]["record"]["valueQuantity"]["value"], 69.85);
        assert!(f
            .iter()
            .any(|r| r["reason"].as_str().unwrap().contains("Conflicting")));
        assert!(f
            .iter()
            .any(|r| r["reason"].as_str().unwrap().contains("duplicate")));
        assert_eq!(v[2]["record"]["valueQuantity"]["value"], 37.0);
    }
    #[test]
    fn import_never_invents_missing_timestamp() {
        let (v, f) = import_candidates("p");
        assert_eq!(v.len(), 3);
        assert_eq!(f.len(), 2);
        assert_eq!(v[0]["record"]["id"], "fixture-history-v1-1");
        assert_eq!(v, import_candidates("p").0);
    }
}
