//! Validated patient-reported entries; never infer a value or diagnosis.
use chrono::{DateTime, Offset, SecondsFormat, Utc};
use serde_json::{json, Value};
pub const KINDS: &[&str] = &[
    "pain",
    "bp",
    "weight",
    "height",
    "heart_rate",
    "temperature",
    "oxygen_saturation",
    "blood_glucose",
    "symptom",
    "condition",
    "medication",
    "meal",
    "fluid",
    "urine",
    "bowel_movement",
    "sleep",
    "journal",
];
fn text<'a>(a: &'a Value, k: &str, max: usize) -> Result<&'a str, &'static str> {
    let s = a[k].as_str().ok_or("Required text is missing")?.trim();
    if s.is_empty() || s.chars().count() > max || s.chars().any(|c| c.is_control() && c != '\n') {
        Err("Invalid text length or characters")
    } else {
        Ok(s)
    }
}
fn num(a: &Value, k: &str, min: f64, max: f64) -> Result<f64, &'static str> {
    let n = a[k].as_f64().ok_or("A numeric measurement is required")?;
    if n.is_finite() && (min..=max).contains(&n) {
        Ok(n)
    } else {
        Err("Measurement outside supported recording range")
    }
}
fn qty(n: f64, unit: &str, code: &str) -> Value {
    json!({"value":n,"unit":unit,"system":"http://unitsofmeasure.org","code":code})
}
const LOINC: &str = "http://loinc.org";
fn coded(code: &str, label: &str) -> Value {
    json!({"coding":[{"system":LOINC,"code":code,"display":label}],"text":label})
}
fn local(label: &str) -> Value {
    json!({"text":label})
}
pub fn make(a: &Value, id: &str, journal: &str) -> Result<(String, String, Value), &'static str> {
    let o = a.as_object().ok_or("Entry must be an object")?;
    if o.keys().any(|k| {
        !matches!(
            k.as_str(),
            "kind"
                | "at"
                | "timezone"
                | "value"
                | "unit"
                | "systolic"
                | "diastolic"
                | "text"
                | "location"
                | "status"
                | "note"
                | "idempotencyKey"
        )
    }) {
        return Err("Unknown entry field");
    }
    let k = text(a, "kind", 40)?;
    if !KINDS.contains(&k) {
        return Err("Unknown entry kind");
    }
    let time = text(a, "at", 45)?;
    let dt = DateTime::parse_from_rfc3339(time)
        .map_err(|_| "Provide an RFC3339 timestamp including timezone")?;
    // Preserve the reported timestamp separately; UTC is used for ordered storage.
    let original_time = time.to_owned();
    let timezone = if a.get("timezone").is_some() {
        let zone = text(a, "timezone", 80)?;
        let tz: chrono_tz::Tz = zone.parse().map_err(|_| "Choose a valid IANA timezone")?;
        if dt.with_timezone(&tz).offset().fix() != *dt.offset() {
            return Err("Timezone disagrees with reported offset");
        }
        Some(zone)
    } else {
        None
    };
    let time = dt
        .with_timezone(&Utc)
        .to_rfc3339_opts(SecondsFormat::Nanos, true);
    let subject = json!({"reference":format!("Patient/{journal}")});
    let mut r = json!({"resourceType":"Observation","id":id,"status":"final","subject":subject,"effectiveDateTime":time,"meta":{"tag":[{"system":"https://awg.dev/codes/data-mode","code":"patient-reported","display":"Patient reported"}]}});
    match k {
        "pain" => {
            let v = num(a, "value", 0., 10.)?;
            r["code"] = coded("72514-3", "Pain severity");
            r["valueQuantity"] = qty(v, "score", "{score}");
            if a.get("location").is_some() {
                r["bodySite"] = local(text(a, "location", 120)?)
            }
        }
        "bp" => {
            let s = num(a, "systolic", 1., 400.)?;
            let d = num(a, "diastolic", 1., 300.)?;
            if s < d {
                return Err("Check systolic and diastolic order");
            }
            r["code"] = coded("85354-9", "Blood pressure");
            r["component"] = json!([{"code":coded("8480-6","Systolic blood pressure"),"valueQuantity":qty(s,"mmHg","mm[Hg]")},{"code":coded("8462-4","Diastolic blood pressure"),"valueQuantity":qty(d,"mmHg","mm[Hg]")}])
        }
        "weight" | "height" | "heart_rate" | "temperature" | "oxygen_saturation"
        | "blood_glucose" | "fluid" => {
            let unit = text(a, "unit", 20)?;
            let (lo, hi, code, label, ucum) = match (k, unit) {
                ("weight", "kg") => (0.1, 1000., "29463-7", "Body weight", "kg"),
                ("weight", "lb") => (0.1, 2205., "29463-7", "Body weight", "[lb_av]"),
                ("height", "cm") => (1., 300., "8302-2", "Body height", "cm"),
                ("height", "ft") => (0.1, 10., "8302-2", "Body height", "[ft_i]"),
                ("height", "in") => (1., 120., "8302-2", "Body height", "[in_i]"),
                ("heart_rate", "bpm") => (1., 350., "8867-4", "Heart rate", "/min"),
                ("temperature", "C") => (20., 50., "8310-5", "Body temperature", "Cel"),
                ("temperature", "F") => (68., 122., "8310-5", "Body temperature", "[degF]"),
                ("oxygen_saturation", "%") => (0., 100., "2708-6", "Oxygen saturation", "%"),
                ("blood_glucose", "mg/dL") => (0., 2000., "15074-8", "Glucose", "mg/dL"),
                ("blood_glucose", "mmol/L") => (0., 110., "15074-8", "Blood glucose", "mmol/L"),
                ("fluid", "fl oz") => (0., 169.1, "", "Fluid intake", "[foz_us]"),
                ("fluid", "mL") => (0., 5000., "", "Fluid intake", "mL"),
                _ => return Err("Unsupported measurement unit"),
            };
            r["code"] = if code.is_empty() {
                local(label)
            } else {
                coded(code, label)
            };
            let original = num(a, "value", lo, hi)?;
            let (normalized, canonical, canonical_code) = match (k, unit) {
                ("weight", "lb") => (original * 0.45359237, "kg", "kg"),
                ("height", "in") => (original * 2.54, "cm", "cm"),
                ("height", "ft") => (original * 30.48, "cm", "cm"),
                ("temperature", "F") => ((original - 32.) * 5. / 9., "C", "Cel"),
                ("blood_glucose", "mg/dL") => (original / 18.0182, "mmol/L", "mmol/L"),
                ("fluid", "fl oz") => (original * 29.5735295625, "mL", "mL"),
                _ => (original, unit, ucum),
            };
            r["valueQuantity"] = qty(normalized, canonical, canonical_code);
            r["extension"] = json!([{"url":"https://awg.dev/fhir/StructureDefinition/original-quantity","valueQuantity":qty(original,unit,ucum)}]);
        }
        "condition" => {
            let status = text(a, "status", 25)?;
            if ![
                "confirmed",
                "unconfirmed",
                "provisional",
                "differential",
                "refuted",
            ]
            .contains(&status)
            {
                return Err("Choose a reported verification status");
            }
            r["resourceType"] = json!("Condition");
            r.as_object_mut().unwrap().remove("status");
            r.as_object_mut().unwrap().remove("effectiveDateTime");
            r["recordedDate"] = json!(time);
            r["code"] = local(text(a, "text", 160)?);
            r["verificationStatus"] = json!({"coding":[{"system":"http://terminology.hl7.org/CodeSystem/condition-ver-status","code":status}]} )
        }
        "medication" => {
            let status = text(a, "status", 25)?;
            if !["active", "completed", "not-taken", "stopped", "unknown"].contains(&status) {
                return Err("Choose the reported medication status");
            }
            r["resourceType"] = json!("MedicationStatement");
            r["status"] = json!(status);
            r["medicationCodeableConcept"] = local(text(a, "text", 200)?);
            r.as_object_mut().unwrap().remove("code");
        }
        _ => {
            let label = match k {
                "symptom" => "Symptom",
                "meal" => "Meal",
                "urine" => "Urination",
                "bowel_movement" => "Bowel movement",
                "sleep" => "Sleep",
                "journal" => "Journal entry",
                _ => return Err("Unknown entry kind"),
            };
            r["code"] = local(label);
            r["valueString"] = json!(text(a, "text", 600)?);
        }
    }
    if a.get("note").is_some() {
        r["note"] = json!([{"text":text(a,"note",600)?}]);
    }
    let extensions = r
        .as_object_mut()
        .unwrap()
        .entry("extension")
        .or_insert(json!([]))
        .as_array_mut()
        .unwrap();
    extensions.push(json!({"url":"https://awg.dev/fhir/StructureDefinition/original-timestamp","valueDateTime":original_time}));
    if let Some(zone) = timezone {
        extensions.push(json!({"url":"https://awg.dev/fhir/StructureDefinition/original-timezone","valueString":zone}));
    }
    Ok((k.to_string(), time, r))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn base(k: &str) -> Value {
        json!({"kind":k,"at":"2026-12-30T17:00:00-08:00","idempotencyKey":"test"})
    }
    #[test]
    fn pain_is_actual() {
        let mut a = base("pain");
        a["value"] = json!(6);
        let (_, _, r) = make(&a, "r", "p").unwrap();
        assert_eq!(r["valueQuantity"]["value"], 6.);
        assert_eq!(r["subject"]["reference"], "Patient/p");
        assert_eq!(r["meta"]["tag"][0]["code"], "patient-reported");
        a["value"] = json!(11);
        assert!(make(&a, "r", "p").is_err());
    }
    #[test]
    fn cannot_supply_subject() {
        let mut a = base("journal");
        a["text"] = json!("test fixture");
        a["subject"] = json!("other");
        assert!(make(&a, "r", "p").is_err());
    }
    #[test]
    fn timestamp_and_units_required() {
        let mut a = base("weight");
        a["value"] = json!(123);
        a["unit"] = json!("lb");
        assert!(make(&a, "r", "p").is_ok());
        a["at"] = json!("yesterday");
        assert!(make(&a, "r", "p").is_err());
    }
    #[test]
    fn normalizes_without_losing_original() {
        for (kind, unit, value, canonical, expected) in [
            ("weight", "lb", 100., "kg", 45.359237),
            ("height", "ft", 6., "cm", 182.88),
            ("height", "in", 70., "cm", 177.8),
            ("temperature", "F", 98.6, "C", 37.),
            ("blood_glucose", "mg/dL", 180.182, "mmol/L", 10.),
            ("fluid", "fl oz", 10., "mL", 295.735295625),
        ] {
            let mut a = base(kind);
            a["unit"] = json!(unit);
            a["value"] = json!(value);
            a["timezone"] = json!("America/Los_Angeles");
            let (_, t, r) = make(&a, "test", "test").unwrap();
            assert_eq!(t, "2026-12-31T01:00:00.000000000Z");
            assert_eq!(r["valueQuantity"]["unit"], canonical);
            assert!((r["valueQuantity"]["value"].as_f64().unwrap() - expected).abs() < 1e-8);
            assert_eq!(r["extension"][0]["valueQuantity"]["value"], value);
            assert_eq!(
                r["extension"][1]["valueDateTime"],
                "2026-12-30T17:00:00-08:00"
            );
            assert_eq!(r["extension"][2]["valueString"], "America/Los_Angeles");
        }
    }
    #[test]
    fn timezone_must_match_reported_offset() {
        let mut a = base("journal");
        a["text"] = json!("fictional");
        a["timezone"] = json!("America/New_York");
        assert!(make(&a, "r", "j").is_err());
        a["timezone"] = json!("Not/AZone");
        assert!(make(&a, "r", "j").is_err());
        a["timezone"] = json!("America/Los_Angeles");
        assert!(make(&a, "r", "j").is_ok());
    }
    #[test]
    fn condition_needs_status() {
        let mut a = base("condition");
        a["text"] = json!("Fictional condition");
        assert!(make(&a, "r", "p").is_err());
        a["status"] = json!("unconfirmed");
        assert_eq!(
            make(&a, "r", "p").unwrap().2["verificationStatus"]["coding"][0]["code"],
            "unconfirmed"
        );
    }
}
