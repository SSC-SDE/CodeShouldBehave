#![cfg(feature = "server")]
use flowdiff::public_report::{ExpectedComparison, PublicPolicy, export_public_report, sha256};
use serde_json::{Value, json};
use std::{fs, process::Command};

#[test]
fn same_pins_same_canonical_bytes_and_source_limited_delivery() {
    let root = std::env::temp_dir().join(format!("csb-story-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(&root)
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-q"]);
    for (revision, code) in [
        (
            "before",
            "pub fn fee(n: i32) -> i32 { if n > 1 { return 2; } 0 }",
        ),
        (
            "after",
            "pub fn fee(n: i64) -> i64 { if n > 4 { return 7; } 0 }",
        ),
    ] {
        fs::write(root.join("lib.rs"), code).unwrap();
        git(&["add", "lib.rs"]);
        git(&["commit", "-qm", revision]);
    }
    let run = |name: &str, workspace: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_flowdiff"));
        cmd.current_dir(&root).args([
            "review",
            "--base",
            "HEAD~1",
            "--merge-base",
            "--github-repository",
            "owner/repo",
            "--output",
            &format!("{name}.html"),
            "--artifact",
            &format!("{name}.json"),
        ]);
        if workspace {
            cmd.arg("--workspace-artifact");
        }
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        fs::read(root.join(format!("{name}.json"))).unwrap()
    };
    let cold = run("cold", true);
    let plain = run("plain", false);
    assert_eq!(cold, run("warm", true));
    assert_eq!(&cold[..plain.len() - 1], &plain[..plain.len() - 1]);
    assert!(cold[plain.len() - 1..].starts_with(b",\"workspace_story\":"));
    let mut private: Value = serde_json::from_slice(&cold).unwrap();
    fs::remove_dir_all(&root).unwrap();
    let policy: PublicPolicy = serde_json::from_value(json!({"schema_version":"csb-public-policy-v1",
        "repository":{"id":42,"owner":"owner","name":"repo"},"public":true,"publication_consent":true,
        "include":["."],"exclude":[],"baseline_mode":"merge_base","max_details":10})).unwrap();
    let expected = ExpectedComparison {
        repository: policy.repository.clone(),
        pr_number: 7,
        selected_baseline: private["selected_baseline"].as_str().unwrap().into(),
        baseline: private["baseline"].as_str().unwrap().into(),
        proposal: private["proposal"].as_str().unwrap().into(),
    };
    private["workspace_story"]["title"] = json!("PRIVATE_SENTINEL");
    let mut bundle = export_public_report(&private, &policy, &expected).unwrap();
    let story: Value = serde_json::from_slice(&bundle.files["story.json"]).unwrap();
    assert_eq!(story["mode"], "merge-base");
    assert_eq!(
        story["build"]["refs"],
        private["workspace_story"]["build"]["refs"]
    );
    assert_eq!(
        story["runtime"]["refs"],
        private["workspace_story"]["runtime"]["refs"]
    );
    assert!(
        story["check_summary"]
            .as_str()
            .unwrap()
            .contains("signature changed")
    );
    assert!(!story.to_string().contains("fee("));
    assert!(!story.to_string().contains("PRIVATE_SENTINEL"));
    let md = String::from_utf8_lossy(&bundle.files["exports/review.md"]);
    assert!(md.contains(story["check_summary"].as_str().unwrap()));
    let mut changed = story;
    changed["check_summary"] = json!("untrusted text");
    let bytes = flowdiff::public_report::canonical_json(&changed).unwrap();
    let entry = bundle
        .manifest
        .files
        .iter_mut()
        .find(|f| f.path == "story.json")
        .unwrap();
    entry.sha256 = sha256(&bytes);
    entry.bytes = bytes.len();
    bundle.files.insert("story.json".into(), bytes);
    bundle.manifest.public_report_id = bundle.manifest.identity().unwrap();
    bundle
        .manifest
        .review_id
        .clone_from(&bundle.manifest.public_report_id);
    assert!(bundle.validate().is_err());
    private["workspace_story"]["mode"] = json!("exact");
    assert!(export_public_report(&private, &policy, &expected).is_err());
    private["workspace_story"]["mode"] = json!("merge-base");
    private["canonical"]["findings"]
        .as_array_mut()
        .unwrap()
        .clear();
    assert!(export_public_report(&private, &policy, &expected).is_err());
}
