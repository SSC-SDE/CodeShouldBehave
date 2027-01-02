use flowdiff::{
    Action, Cancellation, ComparisonMode, Grant, PathScope, PrincipalId, RepositoryId,
    ReviewRequest, ScopeRecord, ScopeVersion, SecurityDomain, analyze_review,
    prepare_local_context_access, render_markdown,
};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

fn access() -> (PrincipalId, ScopeRecord, Vec<Grant>) {
    access_for("library-test-domain", PathScope::all())
}

fn access_for(domain: &str, paths: PathScope) -> (PrincipalId, ScopeRecord, Vec<Grant>) {
    let principal = PrincipalId::new("library-test-user").unwrap();
    let repository = RepositoryId::new(
        SecurityDomain::new(domain).unwrap(),
        "local-git",
        "tests",
        "fixture",
    )
    .unwrap();
    let scope = ScopeRecord {
        version: ScopeVersion::new("library-test-v1").unwrap(),
        primary_repository: repository.clone(),
        primary_paths: paths,
        contexts: vec![],
        contracts: BTreeSet::new(),
        export_allowed: false,
        model_destinations: BTreeSet::new(),
    };
    let grants = vec![Grant {
        principal: principal.clone(),
        repository,
        actions: BTreeSet::from([Action::Index, Action::Source]),
        paths: PathScope::all(),
    }];
    (principal, scope, grants)
}

fn request(
    repo: &Repo,
    baseline: &str,
    proposal: &str,
    cache_dir: PathBuf,
    access: (PrincipalId, ScopeRecord, Vec<Grant>),
) -> ReviewRequest {
    ReviewRequest {
        repository: repo.0.clone(),
        baseline: baseline.into(),
        proposal: proposal.into(),
        comparison: ComparisonMode::Exact,
        principal: access.0,
        scope: access.1,
        current_grants: access.2,
        context_manifest: None,
        cache_dir,
    }
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Repo(PathBuf);

impl Repo {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "flowdiff-library-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&path).unwrap();
        git(&path, &["init", "-q"]);
        git(&path, &["config", "user.name", "Flowdiff library test"]);
        git(&path, &["config", "user.email", "test@example.invalid"]);
        Self(path)
    }

    fn commit(&self, message: &str) {
        git(&self.0, &["add", "--all"]);
        git(
            &self.0,
            &["-c", "core.hooksPath=/dev/null", "commit", "-qm", message],
        );
    }
}

#[test]
fn scope_blocks_excluded_source_before_review_and_cache_publication() {
    let repo = Repo::new();
    fs::create_dir_all(repo.0.join("src/private")).unwrap();
    fs::write(repo.0.join("src/allowed.rs"), "fn allowed() { old(); }\n").unwrap();
    fs::write(
        repo.0.join("src/private/secret.rs"),
        "fn EXCLUDED_SENTINEL() { old(); }\n",
    )
    .unwrap();
    repo.commit("baseline");
    let baseline = git(&repo.0, &["rev-parse", "HEAD"]);
    fs::write(repo.0.join("src/allowed.rs"), "fn allowed() { new(); }\n").unwrap();
    fs::write(
        repo.0.join("src/private/secret.rs"),
        "fn EXCLUDED_SENTINEL() { changed(); }\n",
    )
    .unwrap();
    repo.commit("proposal");
    let proposal = git(&repo.0, &["rev-parse", "HEAD"]);
    let access = access_for(
        "scope-test-domain",
        PathScope::new(vec!["src".into()], vec!["src/private".into()]).unwrap(),
    );
    let result = analyze_review(
        &request(&repo, &baseline, &proposal, repo.0.join("cache"), access),
        &Cancellation::default(),
    )
    .unwrap();

    let rendered = render_markdown(&result.review);
    assert!(rendered.contains("src/allowed.rs"));
    assert!(!rendered.contains("EXCLUDED_SENTINEL"));
    assert!(
        result
            .review
            .architecture
            .after
            .iter()
            .all(|node| node.path != "src/private/secret.rs")
    );
    assert!(result.coverage.excluded >= 2);
}

#[test]
fn security_domains_do_not_share_architecture_cache_records() {
    let repo = Repo::new();
    fs::write(repo.0.join("service.rs"), "fn service() {}\n").unwrap();
    repo.commit("snapshot");
    let commit = git(&repo.0, &["rev-parse", "HEAD"]);
    let cache = repo.0.join("cache");
    let first = analyze_review(
        &request(
            &repo,
            &commit,
            &commit,
            cache.clone(),
            access_for("tenant-a", PathScope::all()),
        ),
        &Cancellation::default(),
    )
    .unwrap();
    let second = analyze_review(
        &request(
            &repo,
            &commit,
            &commit,
            cache,
            access_for("tenant-b", PathScope::all()),
        ),
        &Cancellation::default(),
    )
    .unwrap();
    assert_eq!(first.review.architecture.analyzed, 1);
    assert_eq!(second.review.architecture.analyzed, 1);
    assert_eq!(second.review.architecture.reused, 0);
    assert_ne!(first.review_id, second.review_id);
}

#[test]
fn site_export_rechecks_unchanged_graph_and_context_before_writing() {
    let repo = Repo::new();
    fs::write(repo.0.join("api.rs"), "fn api() {}\n").unwrap();
    fs::write(repo.0.join("caller.rs"), "fn caller() { api(); }\n").unwrap();
    repo.commit("initial");
    fs::write(repo.0.join("api.rs"), "fn api() -> bool { true }\n").unwrap();
    repo.commit("api change");

    let context = Repo::new();
    fs::write(context.0.join("client.rs"), "fn client() { api(); }\n").unwrap();
    context.commit("context");
    let manifest = repo.0.join("review.scope");
    fs::write(
        &manifest,
        format!(
            "repository\tConsumer\t{}\tHEAD\t.\t-\n",
            context.0.display()
        ),
    )
    .unwrap();
    let mut input = request(&repo, "HEAD~1", "HEAD", repo.0.join("cache"), access());
    input.scope.export_allowed = true;
    input.current_grants[0]
        .actions
        .extend([Action::Graph, Action::Export]);
    let (pins, grants) = prepare_local_context_access(
        &manifest,
        input.scope.primary_repository.security_domain(),
        &input.principal,
    )
    .unwrap();
    input.scope.contexts = pins;
    input.current_grants.extend(grants);
    input.context_manifest = Some(manifest);
    let result = analyze_review(&input, &Cancellation::default()).unwrap();
    let out = repo.0.join("report");
    let refuse = |grants: &[Grant]| {
        assert!(flowdiff::csb_site::emit(&out, &result, grants).is_err());
        assert!(!out.exists());
    };
    let mut current = input.current_grants;
    refuse(&current);
    current[1].actions.insert(Action::Export);
    for index in [0, 1] {
        for action in [Action::Graph, Action::Source, Action::Export] {
            let mut narrowed = current.clone();
            narrowed[index].actions.remove(&action);
            refuse(&narrowed);
        }
        let mut narrowed = current.clone();
        let path = ["caller.rs", "client.rs"][index];
        narrowed[index].paths = PathScope::new([".".into()], [path.into()]).unwrap();
        refuse(&narrowed);
    }
    flowdiff::csb_site::emit(&out, &result, &current).unwrap();
    assert!(
        fs::read_to_string(out.join("review.md"))
            .unwrap()
            .contains("fn client()")
    );
    assert!(
        fs::read_to_string(out.join("review.json"))
            .unwrap()
            .contains("caller.rs")
    );
}

#[test]
fn context_revision_must_match_the_authorized_pin() {
    let repo = Repo::new();
    fs::write(repo.0.join("service.rs"), "fn service() {}\n").unwrap();
    repo.commit("primary");
    let commit = git(&repo.0, &["rev-parse", "HEAD"]);

    let context = Repo::new();
    fs::write(context.0.join("client.rs"), "fn client() { service(); }\n").unwrap();
    context.commit("authorized context");
    let manifest = repo.0.join("review.scope");
    fs::write(
        &manifest,
        format!(
            "repository\tConsumer\t{}\tHEAD\t.\t-\n",
            context.0.display()
        ),
    )
    .unwrap();

    let (principal, mut scope, mut grants) = access_for("context-test", PathScope::all());
    let (pins, context_grants) = prepare_local_context_access(
        &manifest,
        scope.primary_repository.security_domain(),
        &principal,
    )
    .unwrap();
    scope.contexts = pins;
    grants.extend(context_grants);

    fs::write(
        context.0.join("client.rs"),
        "fn client() { changed_after_authorization(); }\n",
    )
    .unwrap();
    context.commit("moved context head");

    let mut review = request(
        &repo,
        &commit,
        &commit,
        repo.0.join("cache"),
        (principal, scope, grants),
    );
    review.context_manifest = Some(manifest);
    let result = analyze_review(&review, &Cancellation::default());
    assert!(matches!(result, Err(error) if error.contains("resolved commit does not match")));
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(path: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(path)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8_lossy(&output.stdout).trim().into()
}

#[test]
fn library_analyzes_without_spawning_the_cli_or_scraping_stdout() {
    let repo = Repo::new();
    fs::write(repo.0.join("service.rs"), "fn serve() { old(); }\n").unwrap();
    repo.commit("baseline");
    let baseline = git(&repo.0, &["rev-parse", "HEAD"]);
    fs::write(
        repo.0.join("service.rs"),
        "fn serve() { if ready() { new(); } }\n",
    )
    .unwrap();
    repo.commit("proposal");
    let proposal = git(&repo.0, &["rev-parse", "HEAD"]);

    let (principal, scope, current_grants) = access();
    let result = analyze_review(
        &ReviewRequest {
            repository: repo.0.clone(),
            baseline: baseline.clone(),
            proposal: proposal.clone(),
            comparison: ComparisonMode::Exact,
            principal,
            scope,
            current_grants,
            context_manifest: None,
            cache_dir: repo.0.join("cache"),
        },
        &Cancellation::default(),
    )
    .unwrap();

    assert_eq!(result.baseline.as_str(), baseline);
    assert_eq!(result.proposal.as_str(), proposal);
    assert_eq!(result.scope_version.as_str(), "library-test-v1");
    assert!(result.coverage.enumeration_complete);
    assert_eq!(result.review.files.len(), 1);
    assert!(render_markdown(&result.review).contains("ready()"));
    assert!(result.authorize(Action::Export, &[], None).is_err());
}

#[test]
fn current_grant_paths_narrow_immutable_scope_before_source_reads() {
    let repo = Repo::new();
    fs::create_dir_all(repo.0.join("allowed")).unwrap();
    fs::create_dir_all(repo.0.join("revoked")).unwrap();
    fs::write(repo.0.join("allowed/code.rs"), "fn allowed() {}\n").unwrap();
    fs::write(
        repo.0.join("revoked/secret.rs"),
        "fn REVOKED_SENTINEL() {}\n",
    )
    .unwrap();
    repo.commit("snapshot");
    let commit = git(&repo.0, &["rev-parse", "HEAD"]);
    let (principal, scope, mut grants) = access_for("grant-test", PathScope::all());
    grants[0].paths = PathScope::new(vec!["allowed".into()], vec![]).unwrap();
    let result = analyze_review(
        &request(
            &repo,
            &commit,
            &commit,
            repo.0.join("cache"),
            (principal, scope, grants),
        ),
        &Cancellation::default(),
    )
    .unwrap();
    assert_eq!(result.review.architecture.after.len(), 1);
    assert_eq!(result.review.architecture.after[0].path, "allowed/code.rs");
    assert!(!render_markdown(&result.review).contains("REVOKED_SENTINEL"));
}

#[test]
fn scope_version_changes_identity_and_revocation_blocks_later_access() {
    let repo = Repo::new();
    fs::write(repo.0.join("service.rs"), "fn service() {}\n").unwrap();
    repo.commit("snapshot");
    let commit = git(&repo.0, &["rev-parse", "HEAD"]);
    let first_access = access_for("identity-test", PathScope::all());
    let first = analyze_review(
        &request(&repo, &commit, &commit, repo.0.join("cache"), first_access),
        &Cancellation::default(),
    )
    .unwrap();

    let (principal, mut scope, grants) = access_for("identity-test", PathScope::all());
    scope.version = ScopeVersion::new("scope-v2").unwrap();
    let second = analyze_review(
        &request(
            &repo,
            &commit,
            &commit,
            repo.0.join("cache"),
            (principal, scope, grants),
        ),
        &Cancellation::default(),
    )
    .unwrap();

    assert_ne!(first.review_id, second.review_id);
    assert!(
        first
            .authorize(Action::Source, &[], Some("service.rs"))
            .is_err()
    );
    assert!(first.authorize(Action::Graph, &[], None).is_err());
}

#[test]
fn canonical_rust_inventory_is_replayable_and_never_binds_a_singleton() {
    use flowdiff::findings::Classification::{Inferred, Unknown, Verified};
    let repo = Repo::new();
    fs::write(repo.0.join("payments.rs"), "fn old() {}\n").unwrap();
    repo.commit("before");
    let base = git(&repo.0, &["rev-parse", "HEAD"]);
    fs::write(
        repo.0.join("payments.rs"),
        "fn pay() {}\nfn caller() { client.pay(); missing(); }\n",
    )
    .unwrap();
    repo.commit("after");
    let head = git(&repo.0, &["rev-parse", "HEAD"]);
    let blob = git(&repo.0, &["rev-parse", "HEAD:payments.rs"]);
    let mut input = request(&repo, "HEAD~1", "HEAD", repo.0.join("cache"), access());
    let mut result = analyze_review(&input, &Cancellation::default()).unwrap();
    let report = &result.canonical;
    assert_eq!(report.outcome(), "LIMITED");
    assert_eq!(report.after().unresolved_calls, 2);
    assert_eq!(report.before().unresolved_calls, 0);
    let findings = report.findings();
    assert!(findings.windows(2).all(|pair| pair[0].id < pair[1].id));
    assert!(findings.iter().any(|f| f.claim == "name_only_candidate"
        && f.classification == Inferred
        && f.evidence.len() == 2));
    assert!(findings.iter().any(|f| f.claim == "unresolved_target"
        && f.classification == Unknown
        && f.evidence[0].symbol == "missing"));
    let verified = findings
        .iter()
        .filter(|f| f.classification == Verified)
        .collect::<Vec<_>>();
    assert_eq!(verified.len(), 3);
    for finding in verified {
        assert!(matches!(
            finding.claim,
            "declaration_added" | "declaration_removed"
        ));
        assert_eq!(finding.evidence.len(), 1);
        let e = &finding.evidence[0];
        assert_eq!(e.path, "payments.rs");
        assert!(e.symbol.starts_with("payments.rs:"));
        assert!(e.producer.starts_with("tree-sitter-rust-"));
        if e.side == "after" {
            assert_eq!(e.commit, head);
            assert_eq!(e.blob, blob);
            if e.symbol.contains(":pay:") {
                assert_eq!(e.range, [1, 1, 1, 12]);
            }
        } else {
            assert_eq!(e.commit, base);
            assert_eq!(e.blob, git(&repo.0, &["rev-parse", "HEAD~1:payments.rs"]));
        }
    }
    let bytes = report.canonical_bytes();
    let hash = report.sha256();
    result.review.title = "Invented role".into();
    result.review.warnings.push("Presentation only".into());
    assert_eq!(result.canonical.sha256(), hash);
    let warm = analyze_review(&input, &Cancellation::default()).unwrap();
    assert_eq!(warm.canonical.canonical_bytes(), bytes);
    assert_eq!(warm.canonical.sha256(), hash);
    input.comparison = ComparisonMode::MergeBase;
    let merged = analyze_review(&input, &Cancellation::default()).unwrap();
    assert_eq!(merged.selected_baseline, merged.baseline);
    assert_eq!(merged.comparison, ComparisonMode::MergeBase);
    assert_ne!(merged.review_id, warm.review_id);
    assert_ne!(merged.canonical.sha256(), hash);
}

#[test]
fn rust_written_deltas_pin_supported_calls_control_flow_and_architecture() {
    use flowdiff::findings::Classification::{Inferred, Verified};
    let repo = Repo::new();
    fs::write(
        repo.0.join("engine.rs"),
        r#"
mod store { pub fn save() -> Result<(), ()> { Ok(()) } }
fn refresh() {}
fn run(ready: bool) -> Result<(), ()> {
    if ready { return Ok(()); }
    self::store::save()?;
    self::refresh();
    Ok(())
}
"#,
    )
    .unwrap();
    fs::write(
        repo.0.join("api.rs"),
        "use std::fmt;\nstruct Service;\nenum State { Pending }\n",
    )
    .unwrap();
    repo.commit("before");
    fs::write(
        repo.0.join("engine.rs"),
        r#"
mod store { pub fn save() -> Result<(), ()> { Err(()) } }
mod worker { pub fn persist() -> Result<(), ()> { Ok(()) } }
fn refresh() {}
pub fn run(ready: bool, retry: bool) -> Result<(), ()> {
    if ready && retry { return Err(()); }
    self::worker::persist()?;
    self::worker::persist()?;
    self::refresh();
    Ok(())
}
"#,
    )
    .unwrap();
    fs::write(
        repo.0.join("api.rs"),
        r#"
use std::io;
pub trait Port { fn send(&self, count: u16); }
struct Service;
enum State { Pending, Done }
impl Port for Service { fn send(&self, count: u16) {} }
"#,
    )
    .unwrap();
    repo.commit("proposal");
    let input = request(&repo, "HEAD~1", "HEAD", repo.0.join("cache"), access());
    let result = analyze_review(&input, &Cancellation::default()).unwrap();
    let report = &result.canonical;
    let findings = report.findings();
    let claims = |claim: &'static str| {
        findings
            .iter()
            .filter(move |finding| finding.claim == claim)
    };
    for claim in [
        "abstraction_introduction_candidate",
        "responsibility_extraction_candidate",
        "public_interface_expansion_candidate",
    ] {
        assert!(claims(claim).any(|f| f.classification == Inferred));
    }
    for claim in [
        "signature_changed",
        "visibility_changed",
        "module_modified",
        "declaration_modified",
        "branch_or_loop_syntax_changed",
        "return_syntax_changed",
        "error_propagation_syntax_changed",
        "local_call_removed",
        "local_call_retained",
        "local_call_added",
    ] {
        let found = claims(claim)
            .find(|f| f.classification == Verified)
            .unwrap_or_else(|| panic!("missing {claim}"));
        assert!(
            found
                .evidence
                .iter()
                .any(|e| e.side == "before" && e.commit == report.effective_baseline())
        );
        assert!(
            found
                .evidence
                .iter()
                .any(|e| e.side == "after" && e.commit == report.proposal())
        );
    }
    let added = claims("local_call_added").collect::<Vec<_>>();
    assert_eq!(
        added.len(),
        1,
        "two invocations of the same pair are one relationship"
    );
    assert!(
        added[0]
            .evidence
            .iter()
            .any(|e| e.symbol == "self::worker::persist")
    );
    assert!(
        added[0]
            .evidence
            .iter()
            .any(|e| e.symbol.contains(":worker:function_item:persist:"))
    );
    assert!(claims("declaration_added").any(|f| {
        f.evidence[0]
            .symbol
            .contains(":impl_item:impl Port for Service:")
    }));
    assert!(
        claims("declaration_removed")
            .any(|f| f.evidence[0].symbol.contains(":use_declaration:std::fmt:"))
    );
    let html = flowdiff::render_analysis_html(&result);
    let (_, overview) = html.split_once("id='view-overview'").unwrap();
    let (summary, inspector) = overview.split_once("id='review-findings'>").unwrap();
    let evidence = inspector.split_once("</script>").unwrap().0;
    assert!(summary.contains("New trait: Port"));
    assert!(summary.contains("self::worker::persist"));
    assert!(summary.contains("possible extraction"));
    assert!(summary.contains("Question-mark propagation syntax changed"));
    assert!(!summary.contains("This report did not run"));
    let markdown = flowdiff::render_analysis_markdown(&result);
    assert!(markdown.starts_with("# New trait: Port"));
    assert!(markdown.contains("## Build time") && markdown.contains("## Runtime"));
    assert!(markdown.contains("## Review focus"));
    assert!(evidence.contains("Written import removed"));
    assert!(evidence.contains("Written import added"));
    assert!(evidence.contains("Written visibility changed"));
    for f in findings {
        assert_eq!(evidence.matches(&format!("[\"{}\",", f.id)).count(), 1);
    }
    for link in summary.split("href='#finding-").skip(1) {
        let id = link.split_once('\'').unwrap().0;
        assert!(findings.iter().any(|f| f.id == id));
    }
    let warm = analyze_review(&input, &Cancellation::default()).unwrap();
    assert_eq!(report.canonical_bytes(), warm.canonical.canonical_bytes());
}

#[test]
fn lexical_review_shows_call_names_without_claiming_a_binding() {
    let repo = Repo::new();
    fs::write(
        repo.0.join("handler.py"),
        "from checkout import pay\npay()\n",
    )
    .unwrap();
    repo.commit("baseline");
    fs::write(
        repo.0.join("handler.py"),
        "from gateway import charge\ncharge()\n",
    )
    .unwrap();
    repo.commit("proposal");
    let input = request(&repo, "HEAD~1", "HEAD", repo.0.join("cache"), access());
    let result = analyze_review(&input, &Cancellation::default()).unwrap();
    let html = flowdiff::render_analysis_html(&result);
    let canvas = html
        .split_once("id='view-overview'")
        .unwrap()
        .1
        .split_once("id='evidence-drawer'")
        .unwrap()
        .0;
    assert!(!canvas.contains("aria-roledescription='carousel'"));
    assert!(!canvas.contains("id='focus'"));
    assert!(!canvas.contains("name='review-mode'"));
    assert_eq!(canvas.matches("<h3>Not determined</h3>").count(), 2);
    assert!(!canvas.contains("No change detected"));
    assert!(canvas.contains("<code>from gateway import charge</code>"));
    assert!(canvas.contains("<code>pay</code>"));
    assert!(canvas.contains("<code>charge</code>"));
    assert!(canvas.contains("Names do not establish dependencies or execution."));
    assert!(!canvas.contains("Bounded local call"));
    assert!(result.canonical.findings().is_empty());
}

#[test]
fn review_separates_signature_changes_from_runtime_changes() {
    let repo = Repo::new();
    fs::write(repo.0.join("api.rs"), "fn send() {}\n").unwrap();
    repo.commit("before");
    fs::write(repo.0.join("api.rs"), "fn send(x: bool) {}\n").unwrap();
    repo.commit("after");
    let input = request(&repo, "HEAD~1", "HEAD", repo.0.join("cache"), access());
    let result = analyze_review(&input, &Cancellation::default()).unwrap();
    let html = flowdiff::render_analysis_html(&result);
    let build = html
        .split_once("id='build'")
        .unwrap()
        .1
        .split_once("</section>")
        .unwrap()
        .0;
    let run = html
        .split_once("id='run'")
        .unwrap()
        .1
        .split_once("</section>")
        .unwrap()
        .0;
    assert!(build.contains("send parameters: () → (x: bool)"));
    assert!(run.contains("<h3>No change detected</h3>"));
}

#[test]
fn same_revision_has_two_no_change_verdicts() {
    let repo = Repo::new();
    fs::write(repo.0.join("queue.rs"), "fn send() {}\n").unwrap();
    repo.commit("unchanged");
    let input = request(&repo, "HEAD", "HEAD", repo.0.join("cache"), access());
    let result = analyze_review(&input, &Cancellation::default()).unwrap();
    let html = flowdiff::render_analysis_html(&result);
    assert_eq!(html.matches("<h3>No change</h3>").count(), 2);
    let markdown = flowdiff::render_analysis_markdown(&result);
    assert!(markdown.contains("## Build time\n\n### No change\n"));
    assert!(markdown.contains("## Runtime\n\n### No change\n"));
}

#[test]
fn review_connects_a_blank_input_check_to_the_skipped_call() {
    let repo = Repo::new();
    fs::write(repo.0.join("main.rs"), "mod api;\n").unwrap();
    fs::write(repo.0.join("api.rs"), "pub fn send(x: &str) { push(x); }\n").unwrap();
    repo.commit("before");
    fs::write(repo.0.join("main.rs"), "mod policy;\nmod api;\n").unwrap();
    fs::write(
        repo.0.join("policy.rs"),
        "pub fn valid(s: &str) -> bool { !s.trim().is_empty() }\n",
    )
    .unwrap();
    fs::write(repo.0.join("api.rs"), "use crate::policy::valid;\npub fn send(x: &str) -> bool { if !valid(x) { return false; } push(x); true }\n").unwrap();
    repo.commit("after");
    let input = request(&repo, "HEAD~1", "HEAD", repo.0.join("cache"), access());
    let result = analyze_review(&input, &Cancellation::default()).unwrap();
    let html = flowdiff::render_analysis_html(&result);
    let canvas = html
        .split_once("id='view-overview'")
        .unwrap()
        .1
        .split_once("id='evidence-drawer'")
        .unwrap()
        .0;
    assert!(canvas.contains("Blank input no longer reaches push"));
    assert!(canvas.contains("send now returns false for empty or whitespace-only input."));
    assert!(canvas.contains("data-condition='!valid(x)' data-exit='false' data-blank='true'"));
    assert!(canvas.contains("data-new='true'"));
    assert!(canvas.contains("Does nonblank input still reach push exactly once?"));
    assert!(canvas.contains(
        "Could whitespace-only input be reported as a success if the caller ignores false?"
    ));
    assert!(canvas.contains("!s.trim().is_empty()"));
    assert_eq!(
        canvas
            .matches("Made for humans by humans with love")
            .count(),
        1
    );
}

#[test]
fn review_explains_a_guard_before_a_call_once() {
    let repo = Repo::new();
    fs::write(repo.0.join("catalog.rs"), "pub fn quote(x: u32) {}\n").unwrap();
    fs::write(
        repo.0.join("queue.rs"),
        "pub fn send(x: bool) { push(x); }\n",
    )
    .unwrap();
    repo.commit("before");
    fs::write(repo.0.join("catalog.rs"), "pub fn quote(x: u64) {}\n").unwrap();
    fs::write(
        repo.0.join("queue.rs"),
        "pub fn send(x: bool) -> bool { if !x { return false; } push(x); true }\n",
    )
    .unwrap();
    repo.commit("after");
    let input = request(&repo, "HEAD~1", "HEAD", repo.0.join("cache"), access());
    let result = analyze_review(&input, &Cancellation::default()).unwrap();
    let html = flowdiff::render_analysis_html(&result);
    let canvas = html
        .split_once("id='view-overview'")
        .unwrap()
        .1
        .split_once("id='evidence-drawer'")
        .unwrap()
        .0;
    assert!(canvas.contains("send adds a check before push"));
    assert!(!canvas.contains("Other changes"));
    assert!(canvas.contains("data-entry='send' data-target='push' data-condition='!x'"));
    assert!(canvas.contains("data-exit='false' data-blank='false' data-old='()' data-new='true'"));
    assert!(canvas.contains("Signature changed: quote"));
    assert!(canvas.contains("quote(x: u32)"));
    assert!(canvas.contains("quote(x: u64)"));
    assert_eq!(canvas.matches("<h3>Changed</h3>").count(), 2);
    assert!(canvas.contains("send return type: () → bool"));
    assert!(
        canvas.contains(
            "Before, send called push immediately. Now, when !x, it returns false instead."
        )
    );
    assert_eq!(
        canvas.matches("How should callers handle false?").count(),
        1
    );
    assert!(
        flowdiff::render_analysis_markdown(&result).starts_with("# send adds a check before push")
    );
}

#[test]
fn large_review_prioritizes_interfaces_and_keeps_all_evidence_off_canvas() {
    let repo = Repo::new();
    for i in 0..12 {
        fs::write(repo.0.join(format!("area{i}.rs")), "fn run() {}\n").unwrap();
    }
    repo.commit("baseline");
    for i in 0..12 {
        let interface = if i == 11 {
            "pub trait Gateway {}\n"
        } else {
            ""
        };
        fs::write(
            repo.0.join(format!("area{i}.rs")),
            format!("{interface}pub fn run() {{ if ready {{ return; }} }}\n"),
        )
        .unwrap();
    }
    repo.commit("proposal");
    let input = request(&repo, "HEAD~1", "HEAD", repo.0.join("cache"), access());
    let result = analyze_review(&input, &Cancellation::default()).unwrap();
    let html = flowdiff::render_analysis_html(&result);
    let overview = html.split_once("id='view-overview'").unwrap().1;
    let (canvas, details) = overview.split_once("id='evidence-drawer'").unwrap();
    assert!(canvas.contains("New trait: Gateway"));
    assert!(details.contains("<dt>Changed files</dt><dd>12</dd>"));
    assert!(!canvas.contains("Highlights"));
    assert!(canvas.contains("aria-roledescription='carousel'"));
    assert!(canvas.contains("Visibility changed: run"));
    assert_eq!(
        canvas.matches("class='sequence'").count(),
        canvas.matches("class='change-slide'").count()
    );
    assert!(canvas.contains("Branch or loop syntax changed"));
    assert!(canvas.matches("data-pair='").count() <= 3);
    assert!(canvas.matches("class='change-slide'").count() <= 10);
    assert!(!html.contains("class='chart-node "));
    let evidence = details
        .split_once("id='review-findings'>")
        .unwrap()
        .1
        .split_once("</script>")
        .unwrap()
        .0;
    for finding in result.canonical.findings() {
        assert_eq!(
            evidence.matches(&format!("[\"{}\",", finding.id)).count(),
            1
        );
    }
    #[cfg(feature = "server")]
    {
        let decoded: serde_json::Value = serde_json::from_str(evidence).unwrap();
        assert_eq!(
            decoded.as_array().unwrap().len(),
            result.canonical.findings().len()
        );
        let areas = decoded
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row[7].as_str().unwrap())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(areas.len(), 12);
    }
}

#[test]
fn storyboard_distinguishes_written_calls_candidates_and_ambiguous_owners() {
    let repo = Repo::new();
    fs::write(repo.0.join("src.rs"), "pub struct Ledger;\nimpl Ledger {\n    fn post(&self) { self.old() }\n    fn old(&self) { true }\n}\n").unwrap();
    repo.commit("before");
    fs::write(repo.0.join("src.rs"), "pub struct Ledger<T: Store> {\n    store: T,\n}\nimpl<T: Store> Ledger<T> {\n    fn post(&self) { self.store.save() }\n}\nfn save() { true }\n").unwrap();
    repo.commit("after");
    let input = request(&repo, "HEAD~1", "HEAD", repo.0.join("cache"), access());
    let result = analyze_review(&input, &Cancellation::default()).unwrap();
    let bytes = result.canonical.canonical_bytes();
    let html = flowdiff::render_analysis_html(&result);
    let story = html
        .split_once("id='view-overview'")
        .unwrap()
        .1
        .split_once("id='evidence-drawer'")
        .unwrap()
        .0;
    assert!(story.contains("A Store bound for Ledger"));
    assert!(story.contains("self.old()") && story.contains("self.store.save()"));
    assert!(story.contains("Name matches only"));
    assert!(story.contains("The same expression appears in both candidate bodies"));
    assert!(!story.contains("OrderService"));
    let markdown = flowdiff::render_analysis_markdown(&result);
    assert!(markdown.starts_with("# A Store bound for Ledger"));
    assert!(markdown.contains("self.store.save()"));
    assert!(markdown.contains("Is true part of the contract?"));
    assert!(markdown.contains("HLD: no paired coverage was supplied."));
    assert!(markdown.contains("name match cannot identify the implementation"));
    assert_eq!(bytes, result.canonical.canonical_bytes());
    fs::write(repo.0.join("src.rs"), "fn other() { new_call(); }\n").unwrap();
    repo.commit("unrelated");
    let result = analyze_review(&input, &Cancellation::default()).unwrap();
    let html = flowdiff::render_analysis_html(&result);
    assert!(!html.contains("The calls written inside"));
    assert!(html.contains("A corresponding call on the other side is not established"));
}

#[test]
fn rust_resolver_abstains_after_imports_cfg_generics_and_macros() {
    use flowdiff::findings::Classification::Unknown;
    let repo = Repo::new();
    fs::write(
        repo.0.join("scope.rs"),
        "fn serve() { self::work(); }\nfn work() {}\n",
    )
    .unwrap();
    repo.commit("before");
    fs::write(
        repo.0.join("scope.rs"),
        r#"
use crate::{a::work, b::work};
mod a { pub fn work() {} }
mod b { pub fn work() {} }
#[cfg(feature = "test")]
fn work<T>() {}
fn serve() {
    self::work();
    peer.work();
    work::<u8>();
    generate!();
}
"#,
    )
    .unwrap();
    repo.commit("proposal");
    let input = request(&repo, "HEAD~1", "HEAD", repo.0.join("cache"), access());
    let result = analyze_review(&input, &Cancellation::default()).unwrap();
    let report = &result.canonical;
    assert_eq!(report.outcome(), "LIMITED");
    for claim in [
        "qualified_target_unknown",
        "ambiguous_target",
        "unsupported_semantics",
    ] {
        assert!(
            report
                .findings()
                .iter()
                .any(|f| f.claim == claim && f.classification == Unknown),
            "missing {claim}"
        );
    }
    assert!(report.findings().iter().all(|f| !matches!(
        f.claim,
        "local_call_removed" | "local_call_added" | "local_call_retained"
    )));
}

#[test]
fn a_value_only_edit_is_not_reported_as_no_change() {
    let repo = Repo::new();
    fs::write(repo.0.join("policy.rs"), "fn threshold() -> u32 { 5 }\n").unwrap();
    repo.commit("before");
    fs::write(repo.0.join("policy.rs"), "fn threshold() -> u32 { 2 }\n").unwrap();
    repo.commit("after");
    let input = request(&repo, "HEAD~1", "HEAD", repo.0.join("cache"), access());
    let result = analyze_review(&input, &Cancellation::default()).unwrap();
    assert_eq!(result.canonical.outcome(), "LIMITED");
    assert!(
        result
            .canonical
            .findings()
            .iter()
            .any(|f| f.claim == "unmodeled_source_delta"
                && f.classification == flowdiff::findings::Classification::Unknown)
    );
}

#[test]
fn missing_blob_even_after_cache_fill_cannot_establish_removal() {
    let repo = Repo::new();
    fs::write(repo.0.join("kept.rs"), "fn kept() {}\n").unwrap();
    fs::write(repo.0.join("old.rs"), "fn old() {}\n").unwrap();
    repo.commit("base");
    fs::remove_file(repo.0.join("old.rs")).unwrap();
    repo.commit("proposal");
    let input = request(&repo, "HEAD~1", "HEAD", repo.0.join("cache"), access());
    let complete = analyze_review(&input, &Cancellation::default()).unwrap();
    assert!(
        complete
            .canonical
            .findings()
            .iter()
            .any(|f| f.claim == "declaration_removed")
    );
    let oid = git(&repo.0, &["rev-parse", "HEAD:kept.rs"]);
    let object = repo.0.join(".git/objects").join(&oid[..2]).join(&oid[2..]);
    let saved = repo.0.join("saved-object");
    fs::rename(&object, &saved).unwrap();
    let partial = analyze_review(&input, &Cancellation::default()).unwrap();
    assert_eq!(partial.review_id, complete.review_id);
    assert_ne!(partial.canonical.sha256(), complete.canonical.sha256());
    assert_eq!(partial.canonical.outcome(), "PARTIAL_FAILURE");
    assert_eq!(partial.canonical.after().issues["kept.rs"], "missing_blob");
    assert!(
        partial
            .canonical
            .findings()
            .iter()
            .all(|f| f.claim != "declaration_removed")
    );
    assert!(
        partial
            .review
            .change_set
            .as_ref()
            .unwrap()
            .changes
            .is_empty()
    );
    assert!(
        partial
            .review
            .architecture
            .after
            .iter()
            .all(|n| n.path != "old.rs")
    );
    assert!(render_markdown(&partial.review).contains("Incomplete coverage"));
    fs::rename(saved, object).unwrap();
    let restored = analyze_review(&input, &Cancellation::default()).unwrap();
    assert_eq!(restored.canonical.sha256(), complete.canonical.sha256());
}

#[test]
fn unsupported_and_recovered_syntax_cannot_produce_successful_empty_reports() {
    let repo = Repo::new();
    fs::write(repo.0.join("billing.unknown"), "payment()").unwrap();
    repo.commit("unsupported");
    let input = request(&repo, "HEAD", "HEAD", repo.0.join("cache"), access());
    let unsupported = analyze_review(&input, &Cancellation::default()).unwrap();
    assert_eq!(unsupported.canonical.outcome(), "UNSUPPORTED");
    assert_eq!(
        unsupported.canonical.before(),
        unsupported.canonical.after()
    );
    assert_eq!(unsupported.canonical.before().files.unsupported, 1);
    assert!(unsupported.canonical.findings().is_empty());
    fs::write(repo.0.join("auth.rs"), "fn broken( {").unwrap();
    repo.commit("invalid");
    let failed = analyze_review(&input, &Cancellation::default()).unwrap();
    assert_eq!(failed.canonical.outcome(), "FAILED");
    assert_eq!(failed.canonical.after().parse_recovered, 1);
    assert!(failed.canonical.findings().is_empty());
}

#[cfg(feature = "server")]
#[test]
fn legacy_writer_remains_available_and_cross_comparison_attachment_fails() {
    let repo = Repo::new();
    fs::write(repo.0.join("a.rs"), "fn a() {}\n").unwrap();
    repo.commit("snapshot");
    let mut input = request(&repo, "HEAD", "HEAD", repo.0.join("cache"), access());
    let exact = analyze_review(&input, &Cancellation::default()).unwrap();
    let artifact = flowdiff::ReviewArtifact::from_analysis(&exact);
    let old: serde_json::Value = serde_json::from_slice(&artifact.to_json().unwrap()).unwrap();
    assert_eq!(old["artifact_version"], "csb-review-artifact-v1");
    assert!(old.get("canonical").is_none());
    let new: serde_json::Value =
        serde_json::from_slice(&artifact.to_json_with_analysis(&exact).unwrap()).unwrap();
    for (field, value) in old.as_object().unwrap() {
        assert_eq!(&new[field.as_str()], value);
    }
    assert_eq!(new["canonical_sha256"], exact.canonical.sha256());
    assert_eq!(new["canonical"]["outcome"], "SUCCESS_NO_FINDINGS");
    input.comparison = ComparisonMode::MergeBase;
    let different = analyze_review(&input, &Cancellation::default()).unwrap();
    assert!(artifact.to_json_with_analysis(&different).is_err());
}

#[test]
fn cancelled_library_request_performs_no_repository_access() {
    let cancellation = Cancellation::default();
    cancellation.cancel();
    let (principal, scope, current_grants) = access();
    let result = analyze_review(
        &ReviewRequest {
            repository: PathBuf::from("/path/that/must/not/be/read"),
            baseline: "HEAD".into(),
            proposal: "HEAD".into(),
            comparison: ComparisonMode::Exact,
            principal,
            scope,
            current_grants,
            context_manifest: None,
            cache_dir: PathBuf::from("/path/that/must/not/be/written"),
        },
        &cancellation,
    );
    assert!(matches!(result, Err(error) if error == "Analysis cancelled"));
}
