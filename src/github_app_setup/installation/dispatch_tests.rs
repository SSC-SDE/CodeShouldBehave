//! Offline composition tests. GitHub writes and consent are test fixtures only.
use super::*;
use crate::github_app_setup::{pipeline_tests::Fixture, pipeline_tests::signer, *};
use crate::public_report::PublicBundle;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

struct Api {
    objects: BTreeMap<String, Value>,
    comparison: Mutex<CurrentPullRequest>,
    calls: AtomicUsize,
    checks: Mutex<Vec<Value>>,
    discover_existing: AtomicBool,
}
impl Transport for Arc<Api> {
    fn request(
        &self,
        method: &str,
        path: &str,
        token: &str,
        body: Option<&Value>,
    ) -> Result<Value> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        assert!(!token.is_empty());
        let permissions =
            json!({"contents":"read","pull_requests":"read","checks":"write","metadata":"read"});
        let c = self.comparison.lock().unwrap();
        match (method, path) {
            ("GET", "/app/installations/2") => {
                Ok(json!({"id":2,"app_id":1,"suspended_at":null,"permissions":permissions}))
            }
            ("POST", "/app/installations/2/access_tokens") => {
                assert_eq!(body.unwrap()["repository_ids"], json!([3]));
                let expiry=std::process::Command::new("python3").args(["-c","from datetime import datetime,timedelta,timezone; print((datetime.now(timezone.utc)+timedelta(hours=1)).strftime('%Y-%m-%dT%H:%M:%SZ'))"]).output().unwrap();
                Ok(
                    json!({"repositories":[{"id":3}],"permissions":permissions,"token":"fixture_installation_only","expires_at":String::from_utf8(expiry.stdout).unwrap().trim()}),
                )
            }
            ("GET", "/repos/fixture/app") => Ok(json!({"id":3,"private":false,"archived":false})),
            ("GET", _) if path.starts_with("/repos/fixture/app/pulls?") => {
                if self.discover_existing.load(Ordering::SeqCst) && path.ends_with("&page=1") {
                    Ok(
                        json!([{"number":7,"state":"open","draft":false,"base":{"repo":{"id":3}},"head":{"repo":{"id":3,"private":false}}}]),
                    )
                } else {
                    Ok(json!([]))
                }
            }
            ("GET", "/repos/fixture/app/pulls/7") => Ok(
                json!({"number":7,"state":"open","draft":false,"base":{"sha":c.selected_base,"repo":{"id":3}},"head":{"sha":c.head,"repo":{"id":3,"private":false}}}),
            ),
            ("GET", _) if path.contains("/compare/") => Ok(
                json!({"base_commit":{"sha":c.selected_base},"merge_base_commit":{"sha":c.merge_base}}),
            ),
            ("GET", _) if path.contains("/check-runs?") => {
                let checks = self.checks.lock().unwrap();
                Ok(json!({"total_count":checks.len(),"check_runs":*checks}))
            }
            ("POST", "/repos/fixture/app/check-runs") => {
                let mut value = body.unwrap().clone();
                value["id"] = json!(99);
                value["app"] = json!({"id":1});
                self.checks.lock().unwrap().push(value.clone());
                Ok(value)
            }
            ("GET", "/repos/fixture/app/check-runs/99") => self
                .checks
                .lock()
                .unwrap()
                .first()
                .cloned()
                .ok_or(SetupError::Unavailable),
            ("PATCH", "/repos/fixture/app/check-runs/99") => {
                let mut checks = self.checks.lock().unwrap();
                let check = checks.first_mut().ok_or(SetupError::Conflict)?;
                for (key, value) in body.unwrap().as_object().unwrap() {
                    check[key] = value.clone();
                }
                Ok(check.clone())
            }
            ("GET", _) => self
                .objects
                .get(path)
                .cloned()
                .ok_or(SetupError::Unavailable),
            _ => panic!("Unexpected fixture request"),
        }
    }
}
struct NativeWorker {
    root: PathBuf,
    result: Arc<Mutex<Option<PublicBundle>>>,
    revoke: AtomicBool,
}
impl AppPrWorker for NativeWorker {
    fn engine_digest(&self) -> &str {
        "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
    }
    fn analyze(&self, r: &PrWorkerRequest) -> Result<PublicBundle> {
        let bundle = analyze_pr_objects(r, &self.root.join("analysis"))?.into_bundle()?;
        if self.revoke.load(Ordering::SeqCst) {
            rusqlite::Connection::open(self.root.join("state.db"))
                .unwrap()
                .execute("UPDATE app_execution_grants SET enabled=0", [])
                .unwrap();
        }
        *self.result.lock().unwrap() = Some(bundle.clone());
        Ok(bundle)
    }
}
struct Readback {
    result: Arc<Mutex<Option<PublicBundle>>>,
    fail: AtomicBool,
}
impl AppReportReadback for Readback {
    fn readback(&self, receipt: &SignedAppReceipt) -> Result<PublicBundle> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(SetupError::Unavailable);
        }
        let result = self.result.lock().unwrap().clone().unwrap();
        assert_eq!(result.manifest.public_report_id, receipt.report_id());
        Ok(result)
    }
}
struct Harness {
    f: Fixture,
    dispatcher: AppDispatcher,
    api: Arc<Api>,
    readback: Arc<Readback>,
    worker: Arc<NativeWorker>,
}
impl Harness {
    fn new() -> Self {
        Self::with_webhook(true)
    }

    fn with_webhook(webhook: bool) -> Self {
        let f = Fixture::new();
        let queue = f.queue();
        let key = signer();
        let storage =
            || crate::Storage::open(&f.root.join("state.db"), &f.root.join("artifacts")).unwrap();
        let inbox = Arc::new(
            AppWebhookInbox::new(
                storage(),
                1,
                vec![b'x'; 32],
                PublicWebhookScope::new(2, 3).unwrap(),
            )
            .unwrap(),
        );
        let repo = json!({"id":3,"private":false});
        let body=serde_json::to_vec(&json!({"action":"opened","installation":{"id":2,"app_id":1},"repository":repo,"number":7,"pull_request":{"number":7,"base":{"repo":repo},"head":{"repo":repo}}})).unwrap();
        let hkey = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &[b'x'; 32]);
        let sig = ring::hmac::sign(&hkey, &body)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        inbox
            .accept(
                "00000000-0000-0000-0000-000000000001",
                "pull_request",
                &format!("sha256={sig}"),
                &body,
            )
            .unwrap();
        let api = Arc::new(Api {
            objects: super::objects::tests::fixture_replies(&f),
            comparison: Mutex::new(f.request.input.comparison.clone()),
            calls: AtomicUsize::new(0),
            checks: Mutex::new(vec![]),
            discover_existing: AtomicBool::new(false),
        });
        let ephemeral = std::process::Command::new("openssl")
            .args([
                "genpkey",
                "-algorithm",
                "RSA",
                "-pkeyopt",
                "rsa_keygen_bits:2048",
            ])
            .output()
            .unwrap();
        assert!(ephemeral.status.success());
        let mut broker =
            GitHubInstallationBroker::new(1, "client123".into(), &ephemeral.stdout).unwrap();
        broker.transport = Box::new(api.clone());
        let result = Arc::new(Mutex::new(None));
        let worker = Arc::new(NativeWorker {
            root: f.root.clone(),
            result: result.clone(),
            revoke: AtomicBool::new(false),
        });
        let readback = Arc::new(Readback {
            result,
            fail: AtomicBool::new(false),
        });
        let reports = Arc::new(
            AppReportStore::new(
                f.root.join("reports"),
                storage(),
                queue.clone(),
                key.public_key().to_vec(),
                1,
            )
            .unwrap(),
        );
        let dispatcher = AppDispatcher::new(AppDispatchConfig {
            budget: Arc::new(AppRequestBudget::new(storage(), 1).unwrap()),
            queue,
            inbox: webhook.then_some(inbox),
            broker: Arc::new(broker),
            worker: worker.clone(),
            reports,
            readback: readback.clone(),
            signer: key,
            report_origin: "https://reports.example.test".into(),
        })
        .unwrap();
        Self {
            f,
            dispatcher,
            api,
            readback,
            worker,
        }
    }
    fn sql(&self, s: &str) {
        rusqlite::Connection::open(self.f.root.join("state.db"))
            .unwrap()
            .execute(s, [])
            .unwrap();
    }
}
#[test]
fn notification_to_native_analysis_signed_report_and_check_requires_successful_readback() {
    let h = Harness::new();
    h.sql("UPDATE app_execution_grants SET enabled=0");
    assert_eq!(h.dispatcher.tick().unwrap(), DispatchOutcome::Inactive);
    assert_eq!(h.api.calls.load(Ordering::SeqCst), 0);
    h.sql("UPDATE app_execution_grants SET enabled=1");
    assert_eq!(h.dispatcher.tick().unwrap(), DispatchOutcome::Analyzed);
    assert_eq!(h.api.checks.lock().unwrap()[0]["status"], "in_progress");
    h.readback.fail.store(true, Ordering::SeqCst);
    assert_eq!(h.dispatcher.tick().unwrap(), DispatchOutcome::Deferred);
    assert_eq!(h.api.checks.lock().unwrap()[0]["status"], "in_progress");
    assert!(h.api.checks.lock().unwrap()[0]["details_url"].is_null());
    h.sql("UPDATE app_analysis_jobs SET available_at=0");
    h.readback.fail.store(false, Ordering::SeqCst);
    assert_eq!(h.dispatcher.tick().unwrap(), DispatchOutcome::Delivered);
    assert_eq!(h.dispatcher.tick().unwrap(), DispatchOutcome::Idle);
    let checks = h.api.checks.lock().unwrap();
    assert_eq!(checks.len(), 1);
    assert_eq!(checks[0]["head_sha"], h.f.request.input.comparison.head);
    assert_eq!(checks[0]["conclusion"], "neutral");
    let url = checks[0]["details_url"].as_str().unwrap();
    assert!(url.contains("view=overview") && !url.contains("design=") && url.contains("bundle="));
    assert!(
        checks[0]["output"]["summary"]
            .as_str()
            .unwrap()
            .contains(url)
    );
}
#[test]
fn consent_revoked_during_native_analysis_never_stages_or_delivers() {
    let h = Harness::new();
    h.worker.revoke.store(true, Ordering::SeqCst);
    assert!(h.dispatcher.tick().is_err());
    assert_eq!(h.dispatcher.tick().unwrap(), DispatchOutcome::Inactive);
    assert!(
        h.api
            .checks
            .lock()
            .unwrap()
            .iter()
            .all(|c| c["status"] != "completed" && c["details_url"].is_null())
    );
    let db = rusqlite::Connection::open(h.f.root.join("state.db")).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM app_report_intents", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn delivery_has_three_durable_attempts_and_broker_requires_reserved_pass() {
    let h = Harness::new();
    assert_eq!(h.dispatcher.tick().unwrap(), DispatchOutcome::Analyzed);
    h.readback.fail.store(true, Ordering::SeqCst);
    for _ in 0..3 {
        h.sql("UPDATE app_analysis_jobs SET available_at=0");
        assert_eq!(h.dispatcher.tick().unwrap(), DispatchOutcome::Deferred);
    }
    assert_eq!(h.dispatcher.tick().unwrap(), DispatchOutcome::Idle);
    assert_eq!(h.api.checks.lock().unwrap()[0]["status"], "completed");
    assert_eq!(h.api.checks.lock().unwrap()[0]["conclusion"], "failure");
    assert!(h.api.checks.lock().unwrap()[0]["details_url"].is_null());
    let c = rusqlite::Connection::open(h.f.root.join("state.db")).unwrap();
    assert_eq!(
        c.query_row("SELECT state FROM app_analysis_jobs", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "failed"
    );
}
#[test]
fn broker_never_sends_a_request_without_remaining_tickets() {
    let ephemeral = std::process::Command::new("openssl")
        .args([
            "genpkey",
            "-algorithm",
            "RSA",
            "-pkeyopt",
            "rsa_keygen_bits:2048",
        ])
        .output()
        .unwrap();
    let f = Fixture::new();
    let api = Arc::new(Api {
        objects: BTreeMap::new(),
        comparison: Mutex::new(f.request.input.comparison.clone()),
        calls: AtomicUsize::new(0),
        checks: Mutex::new(vec![]),
        discover_existing: AtomicBool::new(false),
    });
    let mut broker =
        GitHubInstallationBroker::new(1, "client123".into(), &ephemeral.stdout).unwrap();
    broker.transport = Box::new(api.clone());
    assert!(matches!(broker.issue(2, 3), Err(SetupError::Capacity)));
    assert_eq!(api.calls.load(Ordering::SeqCst), 0);
    {
        let _pass = broker.begin_pass(1).unwrap();
        assert!(matches!(broker.issue(2, 3), Err(SetupError::Capacity)));
    }
    assert_eq!(api.calls.load(Ordering::SeqCst), 1);
    assert!(matches!(broker.issue(2, 3), Err(SetupError::Capacity)));
    assert_eq!(api.calls.load(Ordering::SeqCst), 1);
}

#[test]
fn idle_reconciliation_repairs_tracked_head_changes_without_replaying_checks() {
    let h = Harness::new();
    assert_eq!(h.dispatcher.tick().unwrap(), DispatchOutcome::Analyzed);
    assert_eq!(h.dispatcher.tick().unwrap(), DispatchOutcome::Delivered);
    h.api.comparison.lock().unwrap().head = "d".repeat(40);
    assert_eq!(h.dispatcher.tick().unwrap(), DispatchOutcome::Idle);
    let c = rusqlite::Connection::open(h.f.root.join("state.db")).unwrap();
    let raw: String = c
        .query_row(
            "SELECT input FROM app_analysis_jobs WHERE state='pending'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let input: AnalysisInput = serde_json::from_str(&raw).unwrap();
    assert_eq!(input.comparison.head, "d".repeat(40));
    assert_eq!(h.api.checks.lock().unwrap().len(), 1);
    // Restarting does not reset the 10-minute provider repair checkpoint.
    let q = AppExecutionQueue::new(
        crate::Storage::open(&h.f.root.join("state.db"), &h.f.root.join("artifacts")).unwrap(),
        1,
    )
    .unwrap();
    assert!(q.claim_reconciliation().unwrap().is_none());
    let mut n = WebhookNotification {
        delivery_id: "fixture".into(),
        installation_id: 2,
        repository_id: Some(3),
        pr_number: None,
        check_id: Some(99),
        event: "check_run".into(),
        action: "rerequested".into(),
        lease_id: "fixture".into(),
    };
    assert_eq!(q.tracked_check(&n).unwrap(), Some(7));
    n.check_id = Some(100);
    assert!(q.tracked_check(&n).unwrap().is_none());
    n.check_id = Some(99);
    n.installation_id = 4;
    assert!(q.tracked_check(&n).unwrap().is_none());
}

#[test]
fn polling_without_a_webhook_delivers_a_discovered_pr_and_ignores_queued_events() {
    let h = Harness::with_webhook(false);
    assert_eq!(h.dispatcher.tick().unwrap(), DispatchOutcome::Idle);
    h.sql("UPDATE app_pr_discovery_cursors SET next_scan_at=0");
    h.api.discover_existing.store(true, Ordering::SeqCst);
    assert_eq!(h.dispatcher.tick().unwrap(), DispatchOutcome::Idle);
    assert_eq!(h.dispatcher.tick().unwrap(), DispatchOutcome::Analyzed);
    assert_eq!(h.dispatcher.tick().unwrap(), DispatchOutcome::Delivered);
    let checks = h.api.checks.lock().unwrap();
    assert_eq!(checks.len(), 1);
    assert_eq!(checks[0]["status"], "completed");
    assert_eq!(checks[0]["head_sha"], h.f.request.input.comparison.head);
    assert_eq!(checks[0]["conclusion"], "neutral");
    assert!(
        checks[0]["details_url"]
            .as_str()
            .unwrap()
            .contains("view=overview")
    );
}
