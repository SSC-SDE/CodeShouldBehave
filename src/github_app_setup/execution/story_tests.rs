use super::*;
use crate::github_app_setup::pipeline_tests::{Fixture, signer};
use std::process::Command;

fn origin(f: &Fixture) -> String {
    let i = &f.request.input;
    let consent = fixture_consent_document(
        i.installation_id,
        &i.comparison.merge_base,
        &f.request.policy,
        &f.request.context.to_string(),
        &i.engine_digest,
        &i.engine_metadata_digest,
    );
    consent["operator"]["report_origin"]
        .as_str()
        .unwrap()
        .into()
}

#[test]
fn native_story_keeps_provider_pins_and_limits_the_signed_check() {
    let mut f = Fixture::new();
    // The worker receives two comparison objects, not the independently advanced tip.
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .arg("-C")
            .arg(&f.root)
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.test",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    let pins = &mut f.request.input.comparison;
    let tree = git(&["rev-parse", &format!("{}^{{tree}}", pins.merge_base)]);
    pins.selected_base = git(&[
        "commit-tree",
        &tree,
        "-p",
        &pins.merge_base,
        "-m",
        "base advance",
    ]);
    assert_eq!(
        git(&["merge-base", &pins.selected_base, &pins.head]),
        pins.merge_base
    );
    let bundle = f.bundle();
    let job = &f.request.input;
    let story: Value = serde_json::from_slice(&bundle.files["story.json"]).unwrap();
    assert_eq!(story["mode"], "merge-base");
    assert_eq!(story["selected_baseline"], job.comparison.selected_base);
    assert_eq!(story["baseline"], job.comparison.merge_base);
    assert_eq!(story["proposal"], job.comparison.head);
    assert_eq!(
        story["analysis_review_id"],
        bundle.manifest.analysis_review_id
    );
    assert_ne!(bundle.manifest.analysis_review_id, job.id().unwrap());
    assert!(!story["evidence"].as_array().unwrap().is_empty());
    assert!(!story.to_string().contains("SOURCE_SENTINEL"));
    let markdown = std::str::from_utf8(&bundle.files["exports/review.md"]).unwrap();
    let check = check_outcome(&bundle).unwrap();
    let report_id = &bundle.manifest.public_report_id;
    let url = check.focus_url(&origin(&f), report_id);
    assert!(url.contains(&format!("#review={report_id}&bundle={report_id}&")));
    assert!(url.ends_with("view=overview") && !url.contains("design="));
    let key = signer();
    let signed = key
        .sign(Receipt {
            schema: "csb-app-receipt-v1".into(),
            job: job.clone(),
            bundle_digest: sha256(&canonical_json(&bundle.manifest).unwrap()),
            report_id: report_id.clone(),
            focus_url: url.clone(),
            previous: None,
            created_at: 1,
            check,
        })
        .unwrap();
    signed.verify(key.public_key()).unwrap();
    let payload = completed_check_payload(&job.id().unwrap(), &signed);
    assert_eq!(payload["conclusion"], "neutral");
    assert_eq!(payload["details_url"], url);
    let summary = payload["output"]["summary"].as_str().unwrap();
    let projection = story["check_summary"].as_str().unwrap();
    assert!(summary.starts_with(projection) && markdown.contains(projection));
    for text in [
        "Build time:",
        "Runtime:",
        "Review:",
        "Execution is not established",
        &job.comparison.merge_base,
    ] {
        assert!(summary.contains(text), "{text}");
    }
    for text in [
        "src/",
        "decide",
        "retry::",
        "SENTINEL",
        "github-app-2",
        "pub fn",
    ] {
        assert!(!summary.contains(text), "{text}");
    }
    let mut forged = signed;
    forged.receipt.check.story = Some("untrusted".into());
    assert_eq!(forged.verify(key.public_key()), Err(SetupError::Denied));
}

#[test]
fn rehashed_worker_prose_cannot_become_a_native_check() {
    let mut bundle = Fixture::new().bundle();
    let mut story: Value = serde_json::from_slice(&bundle.files["story.json"]).unwrap();
    story["check_summary"] = json!("untrusted excerpt");
    let bytes = canonical_json(&story).unwrap();
    let file = bundle
        .manifest
        .files
        .iter_mut()
        .find(|f| f.path == "story.json")
        .unwrap();
    file.bytes = bytes.len();
    file.sha256 = sha256(&bytes);
    bundle.files.insert(file.path.clone(), bytes);
    bundle.manifest.public_report_id = bundle.manifest.identity().unwrap();
    bundle.manifest.review_id = bundle.manifest.public_report_id.clone();
    assert!(matches!(check_outcome(&bundle), Err(SetupError::Invalid)));
}

#[test]
fn legacy_intent_replays_without_a_story_or_signature_change() {
    let f = Fixture::new();
    let job = &f.request.input;
    let id = job.id().unwrap();
    let report = "d".repeat(64);
    let url = format!(
        "{}/workspace/#review={report}&bundle={report}&layout=architecture&side=diff&mode=focus&design=hld",
        origin(&f)
    );
    let legacy = json!({"schema":"csb-app-receipt-v1", "job":job, "bundle_digest":"b".repeat(64),
        "report_id":report, "focus_url":url, "previous":null, "created_at":1,
        "check":{"conclusion":"success", "title":"No supported behavior change detected"}});
    let key = signer();
    let signature = URL_SAFE_NO_PAD.encode(key.0.sign(&canonical_json(&legacy).unwrap()).as_ref());
    let signed: SignedAppReceipt =
        serde_json::from_value(json!({"receipt":legacy,"signature":signature})).unwrap();
    signed.verify(key.public_key()).unwrap();
    let payload = completed_check_payload(&id, &signed);
    assert_eq!(payload["conclusion"], "success");
    assert_eq!(payload["details_url"], url);
    let summary = payload["output"]["summary"].as_str().unwrap();
    assert!(summary.starts_with("[Open CodeShouldBehave report]"));
    assert!(!summary.contains("Build time:"));
}
