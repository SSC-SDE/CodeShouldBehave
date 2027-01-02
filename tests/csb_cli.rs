use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "csb-cli-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn join(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Repo {
    scratch: Scratch,
}

impl Repo {
    fn empty() -> Self {
        let scratch = Scratch::new();
        let repo = Self { scratch };
        repo.git(&["init", "-q"]);
        repo.git(&["config", "user.name", "csb test"]);
        repo.git(&["config", "user.email", "test@example.invalid"]);
        repo
    }

    fn new() -> Self {
        let repo = Self::empty();
        repo.write(
            "src/lib.rs",
            "fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n",
        );
        repo.write(
            "src/main.rs",
            "fn main() {\n    println!(\"{}\", add(1, 2));\n}\n",
        );
        repo.commit("initial");
        repo
    }
    fn path(&self) -> &Path {
        &self.scratch.0
    }
    fn write(&self, path: &str, contents: &str) {
        let target = self.scratch.join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(target, contents).unwrap();
    }
    fn git(&self, args: &[&str]) -> String {
        let output = Command::new("git")
            .arg("-c")
            .arg("core.hooksPath=/dev/null")
            .arg("-C")
            .arg(&self.scratch.0)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().into()
    }
    fn commit(&self, message: &str) -> String {
        self.git(&["add", "--all"]);
        self.git(&["-c", "core.hooksPath=/dev/null", "commit", "-qm", message]);
        self.git(&["rev-parse", "HEAD"])
    }
    fn change_and_commit(&self) -> String {
        self.write(
            "src/lib.rs",
            "fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n\nfn multiply(a: i32, b: i32) -> i32 {\n    a * b\n}\n",
        );
        self.commit("add multiply")
    }

    #[cfg(feature = "server")]
    fn cargo_workspace(&self) -> String {
        self.write(
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/core\", \"crates/app\"]\nresolver = \"2\"\n",
        );
        self.write(
            "crates/core/Cargo.toml",
            "[package]\nname = \"core\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        );
        self.write(
            "crates/app/Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[dependencies]\ncore = { path = \"../core\" }\n",
        );
        self.write(
            "crates/core/src/lib.rs",
            "pub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n",
        );
        self.write(
            "crates/app/src/lib.rs",
            "use core::add;\npub fn total() -> i32 {\n    add(1, 2)\n}\n",
        );
        self.commit("workspace baseline")
    }

    #[cfg(feature = "server")]
    fn change_workspace(&self) -> String {
        self.write(
            "crates/core/src/lib.rs",
            "pub fn add(a: i32, b: i32) -> i32 {\n    a.checked_add(b).unwrap_or(0)\n}\n\npub fn subtract(a: i32, b: i32) -> i32 {\n    a - b\n}\n",
        );
        self.write(
            "crates/app/src/lib.rs",
            "use core::{add, subtract};\npub fn total() -> i32 {\n    add(1, 2) - subtract(3, 1)\n}\n",
        );
        self.commit("change workspace")
    }
}

fn csb(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_csb"))
        .args(arguments)
        .output()
        .unwrap()
}

fn review(repo: &Repo, base: &str, head: &str, out: &Path, extra: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_csb"));
    command
        .arg("review")
        .arg("--repo")
        .arg(repo.path())
        .arg("--base")
        .arg(base)
        .arg("--head")
        .arg(head)
        .arg("--out-dir")
        .arg(out)
        .args(extra);
    command.output().unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn help_and_version_are_available() {
    let help = csb(&["--help"]);
    assert!(help.status.success());
    assert!(stdout(&help).contains("Usage:"));
    let version = csb(&["version"]);
    assert!(version.status.success());
    assert!(stdout(&version).starts_with("csb "));
    let review_help = csb(&["review", "--help"]);
    assert!(review_help.status.success());
    assert!(stdout(&review_help).contains("csb review"));
}

#[test]
fn review_requires_arguments_and_a_repository() {
    let missing = csb(&["review"]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(stderr(&missing).contains("--repo"));
    let missing_repo = csb(&[
        "review",
        "--repo",
        "/definitely/not/here",
        "--base",
        &"a".repeat(40),
        "--head",
        &"b".repeat(40),
        "--out-dir",
        "/tmp/csb-nope",
    ]);
    assert_eq!(missing_repo.status.code(), Some(2));
}

#[test]
fn symbolic_short_and_equal_commits_are_rejected() {
    let repo = Repo::new();
    let head = repo.change_and_commit();
    let scratch = Scratch::new();
    for input in ["HEAD", "main", "HEAD~1", &head[..12]] {
        let output = review(&repo, input, &head, &scratch.join("out"), &[]);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{input}: {}",
            stderr(&output)
        );
        assert!(stderr(&output).contains("exact 40-character"));
    }
    let same = review(&repo, &head, &head, &scratch.join("out"), &[]);
    assert_eq!(same.status.code(), Some(2));
    assert!(stderr(&same).contains("must differ"));
}

#[test]
fn non_commit_object_is_a_git_error() {
    let repo = Repo::new();
    let head = repo.change_and_commit();
    let blob = repo.git(&["rev-parse", "HEAD:src/lib.rs"]);
    let scratch = Scratch::new();
    let output = review(&repo, &blob, &head, &scratch.join("out"), &[]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert!(stderr(&output).contains("not a commit"));
}

#[test]
fn dirty_worktree_is_rejected_unless_allowed() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    let head = repo.change_and_commit();
    fs::write(repo.path().join("src/lib.rs"), "fn dirty() {}\n").unwrap();
    let scratch = Scratch::new();
    let rejected = review(&repo, &base, &head, &scratch.join("blocked"), &[]);
    assert_eq!(rejected.status.code(), Some(2));
    assert!(stderr(&rejected).contains("dirty"));
    assert!(!scratch.join("blocked").exists());
    let allowed = review(
        &repo,
        &base,
        &head,
        &scratch.join("out"),
        &["--allow-dirty"],
    );
    assert_eq!(allowed.status.code(), Some(0), "{}", stderr(&allowed));
}

#[test]
fn existing_output_is_never_overwritten() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    let head = repo.change_and_commit();
    let scratch = Scratch::new();
    let out = scratch.join("out");
    fs::create_dir_all(&out).unwrap();
    fs::write(out.join("keep.txt"), "keep\n").unwrap();
    let output = review(&repo, &base, &head, &out, &[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("already exists"));
    assert_eq!(fs::read_to_string(out.join("keep.txt")).unwrap(), "keep\n");
}

#[test]
fn empty_existing_output_directory_is_allowed() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    let head = repo.change_and_commit();
    let scratch = Scratch::new();
    let out = scratch.join("out");
    fs::create_dir_all(&out).unwrap();
    let output = review(&repo, &base, &head, &out, &[]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(out.join("index.html").is_file());
}

#[test]
fn review_emits_index_manifest_sources_and_summary() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    let head = repo.change_and_commit();
    let scratch = Scratch::new();
    let out = scratch.join("out");
    let output = review(&repo, &base, &head, &out, &["--summary", "check"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(stdout(&output).starts_with("csb: "));
    for file in [
        "index.html",
        "index.json",
        "manifest.json",
        "review.json",
        "review.md",
        "summary.md",
    ] {
        assert!(out.join(file).is_file(), "missing {file}");
    }
    let sources = fs::read_dir(out.join("sources"))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(sources.len(), 1);
    let summary = fs::read_to_string(out.join("summary.md")).unwrap();
    assert!(summary.contains("## CodeShouldBehave Review"));
    assert!(
        summary.contains("Build time:")
            && summary.contains("Runtime:")
            && summary.contains("Review:")
    );
    assert!(!summary.contains("multiply") && !summary.contains("src/lib.rs"));
    let html = fs::read_to_string(out.join("index.html")).unwrap();
    let md = fs::read_to_string(out.join("review.md")).unwrap();
    assert!(html.contains("view-overview") && html.contains("multiply"));
    assert!(md.contains("multiply"));
    let index: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("index.json")).unwrap()).unwrap();
    assert_eq!(index["schema"], "csb-local-review-v1");
    assert_eq!(index["routes"]["canonical"], "canonical.json");
    let digest = index["canonical_sha256"].as_str().unwrap();
    assert!(html.contains(digest) && md.contains(digest));
    let canonical: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("canonical.json")).unwrap()).unwrap();
    assert_eq!(canonical["version"], "csb-findings-v1");
    assert_eq!(canonical["input_id"], index["analysis_review_id"]);
    assert_eq!(canonical["comparison_mode"], "exact");
    assert_eq!(canonical["effective_baseline"], base);
    assert_eq!(canonical["proposal"], head);
    assert_eq!(index["verdict"]["kind"], "change_detected");
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["schema"], "csb-local-manifest-v1");
    assert!(!manifest["content_sha256"].as_str().unwrap().is_empty());
}

#[test]
fn merge_base_pins_and_restricted_summary_match_the_engine() {
    let repo = Repo::new();
    let ancestor = repo.git(&["rev-parse", "HEAD"]);
    let selected = repo.git(&["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "other"]);
    repo.write("src/lib.rs", "pub fn private_sentinel() -> bool { true }\n");
    let head = repo.commit("proposal");
    let scratch = Scratch::new();
    let out = scratch.join("review");
    let result = csb(&[
        "review",
        "--repo",
        repo.path().to_str().unwrap(),
        "--baseline",
        &selected,
        "--proposal",
        &head,
        "--merge-base",
        "--out-dir",
        out.to_str().unwrap(),
        "--summary",
        "markdown",
        "--cache-dir",
        scratch.join("cache").to_str().unwrap(),
    ]);
    assert_eq!(result.status.code(), Some(0), "{}", stderr(&result));
    let summary = stdout(&result);
    assert_eq!(summary, fs::read_to_string(out.join("summary.md")).unwrap());
    assert!(
        summary.contains("(merge-base)")
            && summary.contains(&ancestor)
            && summary.contains(&selected)
    );
    assert!(!summary.contains("private_sentinel") && !summary.contains("src/lib.rs"));
    let canonical: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("canonical.json")).unwrap()).unwrap();
    assert_eq!(canonical["selected_baseline"], selected);
    assert_eq!(canonical["effective_baseline"], ancestor);
    assert_eq!(canonical["proposal"], head);
    assert_eq!(canonical["comparison_mode"], "merge-base");
    #[cfg(feature = "server")]
    {
        let output = Command::new(env!("CARGO_BIN_EXE_flowdiff"))
            .current_dir(&scratch.0)
            .args(["review", "--repo"])
            .arg(repo.path())
            .args([
                "--base",
                &selected,
                "--head",
                &head,
                "--merge-base",
                "--artifact",
                "comparison.json",
            ])
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", stderr(&output));
        let artifact: serde_json::Value =
            serde_json::from_slice(&fs::read(scratch.join("comparison.json")).unwrap()).unwrap();
        let index: serde_json::Value =
            serde_json::from_slice(&fs::read(out.join("index.json")).unwrap()).unwrap();
        assert_eq!(artifact["canonical"], canonical);
        assert_eq!(artifact["canonical_sha256"], index["canonical_sha256"]);
    }
}

#[test]
fn local_verifier_preserves_legacy_sites_but_rejects_missing_and_duplicate_entries() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    let head = repo.change_and_commit();
    let scratch = Scratch::new();
    let out = scratch.join("site");
    assert!(review(&repo, &base, &head, &out, &[]).status.success());
    let verify = || csb(&["verify", "--dir", out.to_str().unwrap()]);
    let load = |name| {
        serde_json::from_slice::<serde_json::Value>(&fs::read(out.join(name)).unwrap()).unwrap()
    };
    let mut manifest = load("manifest.json");
    let mut index = load("index.json");
    let save = |name, doc: &serde_json::Value| {
        fs::write(out.join(name), serde_json::to_vec(doc).unwrap()).unwrap()
    };
    let files = manifest["files"].as_array_mut().unwrap();
    files.retain(|entry| entry["path"] != "canonical.json");
    save("manifest.json", &manifest);
    assert_eq!(verify().status.code(), Some(1));
    // Synthetic v1 compatibility case: the original index had no canonical route.
    fs::remove_file(out.join("canonical.json")).unwrap();
    index["routes"].as_object_mut().unwrap().remove("canonical");
    index.as_object_mut().unwrap().remove("canonical_sha256");
    index.as_object_mut().unwrap().remove("comparison_mode");
    save("index.json", &index);
    let bytes = fs::read(out.join("index.json")).unwrap();
    let digest = flowdiff::csb_site::sha256(&bytes);
    manifest["content_sha256"] = serde_json::json!(digest);
    let files = manifest["files"].as_array_mut().unwrap();
    let entry = files
        .iter_mut()
        .find(|entry| entry["path"] == "index.json")
        .unwrap();
    entry["bytes"] = serde_json::json!(bytes.len());
    entry["sha256"] = serde_json::json!(digest);
    save("manifest.json", &manifest);
    let accepted = verify();
    assert!(accepted.status.success(), "{}", stderr(&accepted));
    let files = manifest["files"].as_array_mut().unwrap();
    files.push(files[0].clone());
    save("manifest.json", &manifest);
    assert_eq!(verify().status.code(), Some(1));
}

#[cfg(unix)]
#[test]
fn linked_source_directory_is_not_a_verified_local_artifact() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    let head = repo.change_and_commit();
    let scratch = Scratch::new();
    let out = scratch.join("site");
    assert!(review(&repo, &base, &head, &out, &[]).status.success());
    fs::rename(out.join("sources"), scratch.join("moved")).unwrap();
    std::os::unix::fs::symlink(scratch.join("moved"), out.join("sources")).unwrap();
    let verified = csb(&["verify", "--dir", out.to_str().unwrap()]);
    assert_eq!(verified.status.code(), Some(1));
    assert!(stderr(&verified).contains("Linked"));
}

#[test]
fn output_is_byte_identical_across_runs() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    let head = repo.change_and_commit();
    let scratch = Scratch::new();
    let first = scratch.join("first");
    let second = scratch.join("second");
    assert_eq!(
        review(&repo, &base, &head, &first, &[]).status.code(),
        Some(0)
    );
    assert_eq!(
        review(&repo, &base, &head, &second, &[]).status.code(),
        Some(0)
    );
    let first_manifest = fs::read_to_string(first.join("manifest.json")).unwrap();
    let second_manifest = fs::read_to_string(second.join("manifest.json")).unwrap();
    assert_eq!(first_manifest, second_manifest);
    assert_eq!(
        fs::read(first.join("index.html")).unwrap(),
        fs::read(second.join("index.html")).unwrap()
    );
    assert_eq!(
        fs::read(first.join("review.json")).unwrap(),
        fs::read(second.join("review.json")).unwrap()
    );
}

#[test]
fn verify_accepts_intact_output_and_rejects_tampering() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    let head = repo.change_and_commit();
    let scratch = Scratch::new();
    let out = scratch.join("out");
    assert_eq!(
        review(&repo, &base, &head, &out, &[]).status.code(),
        Some(0)
    );
    let ok = csb(&["verify", "--dir", out.to_str().unwrap()]);
    assert_eq!(ok.status.code(), Some(0), "{}", stderr(&ok));
    assert!(stdout(&ok).starts_with("OK "));
    let mut index = fs::read(out.join("index.json")).unwrap();
    index.push(b' ');
    fs::write(out.join("index.json"), index).unwrap();
    let tampered = csb(&["verify", "--dir", out.to_str().unwrap()]);
    assert_eq!(tampered.status.code(), Some(1));
    assert!(stderr(&tampered).contains("content_sha256"));
}

#[test]
fn summary_formats_are_machine_readable() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    let head = repo.change_and_commit();
    let scratch = Scratch::new();
    let markdown = review(
        &repo,
        &base,
        &head,
        &scratch.join("markdown"),
        &["--summary", "markdown"],
    );
    assert_eq!(markdown.status.code(), Some(0));
    assert!(stdout(&markdown).contains("**Baseline:**"));
    let json = review(
        &repo,
        &base,
        &head,
        &scratch.join("json"),
        &["--summary", "json"],
    );
    assert_eq!(json.status.code(), Some(0));
    let value: serde_json::Value = serde_json::from_str(stdout(&json).trim()).unwrap();
    assert_eq!(value["verdict"]["kind"], "change_detected");
    assert_eq!(value["counts"]["files"], 1);
}

#[test]
fn bare_repository_is_clean_but_not_a_cli_worktree() {
    let repo = Repo::new();
    let scratch = Scratch::new();
    let bare = scratch.join("mirror.git");
    repo.git(&["clone", "--bare", ".", bare.to_str().unwrap()]);
    assert!(flowdiff::is_worktree_clean(&bare).unwrap());
    let head = repo.git(&["rev-parse", "HEAD"]);
    let out = scratch.join("out");
    let result = csb(&[
        "review",
        "--repo",
        bare.to_str().unwrap(),
        "--base",
        &head,
        "--head",
        &head,
        "--out-dir",
        out.to_str().unwrap(),
    ]);
    assert_eq!(result.status.code(), Some(2));
    assert!(stderr(&result).contains("standalone Git worktree"));
    assert!(!out.exists());
}

#[test]
fn explicit_context_is_included_in_the_local_report() {
    let repo = Repo::new();
    let context = Repo::new();
    context.write("src/client.rs", "pub fn consumer() { add(1, 2); }\n");
    context.commit("consumer");
    let base = repo.git(&["rev-parse", "HEAD"]);
    let head = repo.change_and_commit();
    let scratch = Scratch::new();
    let manifest = scratch.join("scope.tsv");
    fs::write(
        &manifest,
        format!(
            "repository\tConsumer\t{}\tHEAD\tsrc/client.rs\t-\n",
            context.path().display()
        ),
    )
    .unwrap();
    let out = scratch.join("out");
    let output = review(
        &repo,
        &base,
        &head,
        &out,
        &["--context", manifest.to_str().unwrap()],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        fs::read_to_string(out.join("review.md"))
            .unwrap()
            .contains("fn consumer()")
    );
    assert!(
        !fs::read_to_string(out.join("summary.md"))
            .unwrap()
            .contains("client.rs")
    );
}

#[test]
fn parser_failures_cannot_produce_a_complete_review() {
    let repo = Repo::empty();
    repo.write("lib.rs", "pub fn value() -> i32 { 1 }\n");
    let valid = repo.commit("valid");
    repo.write("lib.rs", "pub fn value( {\n");
    let broken = repo.commit("broken");
    repo.write("lib.rs", "pub fn value( {{\n");
    let still_broken = repo.commit("still broken");
    let scratch = Scratch::new();
    for (base, head, outcome) in [
        (&valid, &broken, "PARTIAL_FAILURE"),
        (&broken, &still_broken, "FAILED"),
    ] {
        let out = scratch.join(outcome);
        let output = review(&repo, base, head, &out, &["--summary", "json"]);
        assert_review_status(&output, &out, true);
        let canonical: serde_json::Value =
            serde_json::from_slice(&fs::read(out.join("canonical.json")).unwrap()).unwrap();
        assert_eq!(canonical["outcome"], outcome);
    }
}

#[test]
fn context_limits_and_empty_selections_affect_review_status_without_leaking_notes() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    let head = repo.change_and_commit();
    let context = Repo::empty();
    for n in 0..40 {
        context.write(&format!("clients/{n}.rs"), "fn client() {}\n");
    }
    let exact = context.commit("40 files");
    context.write("clients/extra.rs", "fn extra() {}\n");
    context.write("hidden/private.rs", "binary\0content");
    let over = context.commit("41 files and a binary outside clients");
    let scratch = Scratch::new();
    let manifest = scratch.join("scope.tsv");
    for (case, commit, scope, incomplete) in [
        ("exact", &exact, "clients", false),
        ("over", &over, "clients", true),
        ("empty", &over, "missing", true),
        ("binary", &over, "hidden", true),
    ] {
        fs::write(
            &manifest,
            format!(
                "repository\tConsumer\t{}\t{commit}\t{scope}\t-\n",
                context.path().display()
            ),
        )
        .unwrap();
        let out = scratch.join(case);
        let output = review(
            &repo,
            &base,
            &head,
            &out,
            &["--summary", "json", "--context", manifest.to_str().unwrap()],
        );
        assert_review_status(&output, &out, incomplete);
        let summary = fs::read_to_string(out.join("summary.md")).unwrap();
        assert!(!summary.contains("private.rs") && !summary.contains("Consumer"));
        if case == "over" {
            assert!(
                fs::read_to_string(out.join("index.html"))
                    .unwrap()
                    .contains("Stopped at 40 files")
            );
        }
    }
}

#[test]
fn omitted_patch_marks_every_review_surface_incomplete() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    repo.write(
        "src/lib.rs",
        &format!("// {}\nfn updated() {{}}\n", "x".repeat(256 * 1024)),
    );
    let head = repo.commit("valid source with a patch over the diff limit");
    let scratch = Scratch::new();
    let out = scratch.join("out");
    let output = review(&repo, &base, &head, &out, &["--summary", "json"]);
    assert_review_status(&output, &out, true);
}

fn assert_review_status(output: &Output, out: &Path, incomplete: bool) {
    assert_eq!(
        output.status.code(),
        Some(i32::from(incomplete)),
        "{}",
        stderr(output)
    );
    let summary: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(summary["incomplete"], incomplete);
    assert_eq!(summary["verdict"]["kind"] == "incomplete", incomplete);
    for name in ["index.json", "manifest.json"] {
        let doc: serde_json::Value =
            serde_json::from_slice(&fs::read(out.join(name)).unwrap()).unwrap();
        assert_eq!(doc["incomplete"], incomplete, "{name}");
        if name == "index.json" {
            assert_eq!(doc["verdict"], summary["verdict"]);
        }
    }
    assert_eq!(
        fs::read_to_string(out.join("summary.md"))
            .unwrap()
            .contains("Coverage is incomplete"),
        incomplete
    );
    let verified = csb(&["verify", "--dir", out.to_str().unwrap()]);
    assert!(verified.status.success());
    assert_eq!(stderr(&verified).contains("incomplete"), incomplete);
}

#[test]
fn unsupported_language_exits_one_and_marks_incomplete() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    repo.write("script.go", "package main\n");
    let head = repo.commit("add go");
    let scratch = Scratch::new();
    let out = scratch.join("out");
    let output = review(&repo, &base, &head, &out, &[]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let summary = fs::read_to_string(out.join("summary.md")).unwrap();
    assert!(summary.contains("Coverage is incomplete"));
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["incomplete"], true);
    let verified = csb(&["verify", "--dir", out.to_str().unwrap()]);
    assert_eq!(verified.status.code(), Some(0));
    assert!(stderr(&verified).contains("incomplete"));
}

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start_server(directory: &Path) -> (Server, String) {
    start_server_with_args(directory, &[])
}

fn start_server_with_args(directory: &Path, extra: &[&str]) -> (Server, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_csb"))
        .args(["serve", "--dir", directory.to_str().unwrap(), "--port", "0"])
        .args(extra)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let url = line.trim().to_string();
    assert!(url.starts_with("http://127.0.0.1:"), "server said: {url}");
    (Server(child), url)
}

fn get(url: &str, path: &str) -> String {
    request(url, "GET", path)
}

fn request(url: &str, method: &str, path: &str) -> String {
    let address = url.trim_start_matches("http://").trim_end_matches('/');
    let mut stream = TcpStream::connect(address).unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();
    String::from_utf8_lossy(&response).into_owned()
}

#[test]
fn serve_resolves_nested_public_directory_indexes_without_leaking_unlisted_files() {
    use flowdiff::csb_site::sha256;
    use serde_json::json;

    let scratch = Scratch::new();
    let out = scratch.join("public");
    fs::create_dir_all(out.join("preview/v0.2.0-rc.1/workspace")).unwrap();
    fs::create_dir_all(out.join("workspace")).unwrap();
    fs::create_dir_all(out.join("private")).unwrap();
    let files = [
        ("index.html", "landing"),
        ("index.json", "{}"),
        ("preview/v0.2.0-rc.1/index.html", "nested landing"),
        (
            "preview/v0.2.0-rc.1/workspace/index.html",
            "nested workspace",
        ),
        ("workspace/index.html", "workspace"),
    ];
    let entries = files.map(|(path, body)| {
        fs::write(out.join(path), body).unwrap();
        json!({"path":path,"bytes":body.len(),"sha256":sha256(body.as_bytes())})
    });
    fs::write(out.join("private/index.html"), "unlisted private content").unwrap();
    let manifest = json!({"schema_version":"csb-public-site-v1","files":entries}).to_string();
    fs::write(out.join("site-manifest.json"), &manifest).unwrap();
    let receipt = sha256(manifest.as_bytes());
    let (_server, url) = start_server_with_args(&out, &["--site-sha256", &receipt]);
    for (path, body) in [
        ("/", "landing"),
        ("/workspace/", "workspace"),
        ("/preview/v0.2.0-rc.1/", "nested landing"),
        ("/preview/v0.2.0-rc.1/workspace/", "nested workspace"),
    ] {
        let response = get(&url, path);
        assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
        assert!(response.ends_with(body), "{response}");
        let head = request(&url, "HEAD", path);
        assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");
        assert!(head.ends_with("\r\n\r\n"), "{head}");
    }
    for path in [
        "/workspace/../private/",
        "/preview/v0.2.0-rc.1/missing/",
        "/private/",
        "/%2e%2e/private/",
        "invalid-target/",
    ] {
        assert!(get(&url, path).starts_with("HTTP/1.1 404"), "{path}");
    }
}

#[test]
fn serve_returns_the_generated_site() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    let head = repo.change_and_commit();
    let scratch = Scratch::new();
    let out = scratch.join("out");
    assert_eq!(
        review(&repo, &base, &head, &out, &[]).status.code(),
        Some(0)
    );
    let (_server, url) = start_server(&out);
    let index = get(&url, "/");
    assert!(index.starts_with("HTTP/1.1 200 OK"), "{index}");
    assert!(index.contains("CodeShouldBehave"));
    let json = get(&url, "/index.json");
    assert!(json.contains("csb-local-review-v1"));
    assert!(!index.contains("Access-Control-Allow-Origin"));
    assert!(get(&url, "/canonical.json").contains("csb-findings-v1"));
    fs::write(out.join("private.txt"), "unlisted").unwrap();
    assert!(get(&url, "/private.txt").starts_with("HTTP/1.1 404"));
    let traversal = get(&url, "/%2e%2e/manifest.json");
    assert!(traversal.starts_with("HTTP/1.1 404"), "{traversal}");
}

#[test]
fn serve_rejects_directories_without_review_output() {
    let scratch = Scratch::new();
    let output = csb(&["serve", "--dir", scratch.0.to_str().unwrap(), "--port", "0"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("run `csb review` first"));
}

#[cfg(feature = "server")]
#[test]
fn auto_design_emits_provisional_hld_and_lld() {
    let repo = Repo::empty();
    let base = repo.cargo_workspace();
    let head = repo.change_workspace();
    let scratch = Scratch::new();
    let out = scratch.join("out");
    let output = review(&repo, &base, &head, &out, &["--design", "auto"]);
    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "{}",
        stderr(&output)
    );
    for file in ["design.md", "artifact.json"] {
        assert!(out.join(file).is_file(), "missing {file}");
    }
    let artifact: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("artifact.json")).unwrap()).unwrap();
    assert_eq!(artifact["authority"], "provisional");
    assert_eq!(artifact["hld_status"], "change_detected");
    assert_eq!(artifact["lld_status"], "change_detected");
    let index = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(index.contains("Provisional"), "missing provisional label");
    assert!(index.contains("High-level design"), "missing HLD section");
    assert!(index.contains("Low-level design"), "missing LLD section");
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("manifest.json")).unwrap()).unwrap();
    let paths = manifest["files"].as_array().unwrap();
    assert!(paths.iter().any(|entry| entry["path"] == "design.md"));
    assert!(paths.iter().any(|entry| entry["path"] == "artifact.json"));
    let verify = csb(&["verify", "--dir", out.to_str().unwrap()]);
    assert!(verify.status.success(), "{}", stderr(&verify));
}

#[cfg(feature = "server")]
#[test]
fn auto_design_is_deterministic() {
    let repo = Repo::empty();
    let base = repo.cargo_workspace();
    let head = repo.change_workspace();
    let scratch = Scratch::new();
    let first = scratch.join("first");
    let second = scratch.join("second");
    assert!(matches!(
        review(&repo, &base, &head, &first, &["--design", "auto"])
            .status
            .code(),
        Some(0 | 1)
    ));
    assert!(matches!(
        review(&repo, &base, &head, &second, &["--design", "auto"])
            .status
            .code(),
        Some(0 | 1)
    ));
    assert_eq!(
        fs::read(first.join("manifest.json")).unwrap(),
        fs::read(second.join("manifest.json")).unwrap()
    );
    assert_eq!(
        fs::read(first.join("design.md")).unwrap(),
        fs::read(second.join("design.md")).unwrap()
    );
}

#[cfg(feature = "server")]
#[test]
fn auto_design_requires_a_cargo_manifest() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    let head = repo.change_and_commit();
    let scratch = Scratch::new();
    let out = scratch.join("out");
    let output = review(&repo, &base, &head, &out, &["--design", "auto"]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(stderr(&output).contains("Cargo.toml"));
}

#[test]
fn design_off_remains_the_default() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    let head = repo.change_and_commit();
    let scratch = Scratch::new();
    let out = scratch.join("out");
    assert_eq!(
        review(&repo, &base, &head, &out, &[]).status.code(),
        Some(0)
    );
    assert!(!out.join("design.md").exists());
    assert!(!out.join("artifact.json").exists());
    let index = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(index.contains("HLD unavailable"));
}

#[cfg(feature = "server")]
#[test]
fn design_context_accepts_a_confirmed_local_file() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    let head = repo.change_and_commit();
    let name = repo
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();
    let context = serde_json::json!({
        "version": "csb-accepted-context-v1",
        "usable": true,
        "sensitive_paths_excluded": true,
        "repository": {
            "security_domain": "local-cli",
            "provider": "local-git",
            "owner": "local-user",
            "name": name,
        },
        "commit": head,
        "session_id": "confirmed-test",
        "session_revision": 1,
        "input_fingerprint": "a".repeat(64),
        "proposal_fingerprint": "b".repeat(64),
        "confirmation": {
            "input_fingerprint": "a".repeat(64),
            "proposal_fingerprint": "b".repeat(64),
            "confirmed_at_ms": 1,
            "actor": "test",
        },
        "components": [{
            "id": "root",
            "name": "root",
            "role": "Rust workspace",
            "repository_index": 0,
            "roots": ["."],
            "stack_candidates": ["rust"],
            "signals": [],
            "evidence": [],
            "confidence": "candidate",
            "contradictions": [],
            "decision": "confirmed",
        }],
        "providers": [],
        "integrations": [],
        "contexts": [],
        "gaps": [],
    });
    let scratch = Scratch::new();
    let context_path = scratch.join("context.json");
    fs::write(&context_path, serde_json::to_vec(&context).unwrap()).unwrap();
    let out = scratch.join("out");
    let output = review(
        &repo,
        &base,
        &head,
        &out,
        &["--design-context", context_path.to_str().unwrap()],
    );
    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "{}",
        stderr(&output)
    );
    let artifact: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("artifact.json")).unwrap()).unwrap();
    assert_eq!(artifact["authority"], "confirmed");

    for (field, wrong) in [
        ("/repository/name", "another-checkout"),
        ("/repository/provider", "github"),
        ("/commit", base.as_str()),
    ] {
        let mut invalid = context.clone();
        *invalid.pointer_mut(field).unwrap() = wrong.into();
        fs::write(&context_path, serde_json::to_vec(&invalid).unwrap()).unwrap();
        let rejected = scratch.join("rejected");
        let result = review(
            &repo,
            &base,
            &head,
            &rejected,
            &["--design-context", context_path.to_str().unwrap()],
        );
        assert!(!result.status.success(), "{field}");
        assert!(!rejected.exists(), "{field}");
    }
}

#[cfg(not(feature = "server"))]
#[test]
fn design_requires_a_server_build() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    let head = repo.change_and_commit();
    let scratch = Scratch::new();
    let out = scratch.join("out");
    let output = review(&repo, &base, &head, &out, &["--design", "auto"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("--features server"));
}
