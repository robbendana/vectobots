//! Free vs Pro gates for apps (plugins.rs): one email and one calendar are free, more are Pro; a paid media app is Pro.
use super::*;

fn tmp_dir() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("limits-plugins-{}-{}", std::process::id(), crate::short_id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_second_email_or_calendar_and_paid_media_are_pro_and_nothing_is_removed() {
    let d = tmp_dir();
    let p = Plugins::with_key(&d, Some([1u8; 32]));
    if std::env::var("VECTOBOTS_PLAN").is_ok() {
        return; // the env switch overrides plan.json
    }
    std::fs::write(d.join(PLAN_FILE), r#"{"plan":"free"}"#).unwrap();
    assert!(p.add(&json!({ "catalog": "gmail" })).is_ok(), "one email");
    assert!(p.add(&json!({ "catalog": "calendar" })).is_ok(), "one calendar");
    assert_eq!(p.add(&json!({ "catalog": "gmail", "label": "Work" })).unwrap_err(), PRO_MORE_MAIL);
    assert_eq!(p.add(&json!({ "catalog": "calendar", "label": "Work" })).unwrap_err(), PRO_MORE_MAIL);
    assert_eq!(p.add(&json!({ "catalog": "higgsfield" })).unwrap_err(), PRO_MEDIA);
    assert!(p.add(&json!({ "catalog": "notion" })).is_ok(), "other apps stay open");
    std::fs::write(d.join(PLAN_FILE), r#"{"plan":"pro"}"#).unwrap();
    assert!(p.add(&json!({ "catalog": "gmail", "label": "Work" })).is_ok());
    assert!(p.add(&json!({ "catalog": "calendar", "label": "Work" })).is_ok());
    assert!(p.add(&json!({ "catalog": "higgsfield" })).is_ok());
    // Back on Free: the extra accounts are all still there.
    std::fs::write(d.join(PLAN_FILE), r#"{"plan":"free"}"#).unwrap();
    let n = p.view()["plugins"].as_array().unwrap().len();
    assert_eq!(n, 6);
    let _ = std::fs::remove_dir_all(&d);
}
