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
    fn import_never_invents_missing_timestamp() {
        let (v, f) = import_candidates("p");
        assert_eq!(v.len(), 3);
        assert_eq!(f.len(), 2);
        assert_eq!(v[0]["record"]["id"], "fixture-history-v1-1");
        assert_eq!(v, import_candidates("p").0);
    }
}
