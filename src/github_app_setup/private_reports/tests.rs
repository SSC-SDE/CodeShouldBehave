use super::*;
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use http_body_util::BodyExt;
use ring::signature::{Ed25519KeyPair, KeyPair};
use std::sync::atomic::{AtomicUsize, Ordering};
use tower::ServiceExt;

const ORIGIN: &str = "https://private.example.test";
const AUTHORITY: &str = "private.example.test";
const SESSION: &str = "__Host-csb-private-session";
const LOGIN: &str = "__Host-csb-private-login";
const SENTINEL: &str = "synthetic-private-source";

type Hook = Box<dyn FnOnce() + Send>;
#[derive(Default)]
struct Provider {
    result: Mutex<Option<SetupError>>,
    hook: Mutex<Option<Hook>>,
    exchange_hook: Mutex<Option<Hook>>,
    checks: AtomicUsize,
}
impl GitHubSetupProvider for Provider {
    fn exchange_code(&self, code: &str, callback: &str, nonce: &str) -> Result<UserCredential> {
        assert_eq!(callback, format!("{ORIGIN}/v1/github-app/callback"));
        assert!(valid_secret(nonce));
        if code != "synthetic_code" {
            return Err(SetupError::Authentication);
        }
        if let Some(hook) = self.exchange_hook.lock().unwrap().take() {
            hook();
        }
        UserCredential::verified("synthetic_provider_token".into(), 7, now()? + 1800)
    }
    fn current_access(&self, _: &UserCredential) -> Result<AccessSnapshot> {
        panic!("private viewers must not depend on public admin access")
    }
}
impl PrivateReportProvider for Provider {
    fn authorize_private_repository(
        &self,
        credential: &UserCredential,
        installation: i64,
        repository: i64,
    ) -> Result<()> {
        assert_eq!((credential.user_id, installation, repository), (7, 20, 30));
        self.checks.fetch_add(1, Ordering::SeqCst);
        if let Some(hook) = self.hook.lock().unwrap().take() {
            hook();
        }
        self.result.lock().unwrap().map_or(Ok(()), Err)
    }
}

fn signer() -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[42; 32]).unwrap()
}
fn artifact_key() -> [u8; 32] {
    signer().public_key().as_ref().try_into().unwrap()
}

struct Fixture {
    root: std::path::PathBuf,
    host: Arc<PrivateReportHost<Provider>>,
    router: Router,
    id: String,
    expires: i64,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("csb-private-{}", secret().unwrap()));
        let setup = SetupConfig::new(10, "fixture".into(), ORIGIN.into()).unwrap();
        let host = Arc::new(
            PrivateReportHost::open(&root, setup, Provider::default(), artifact_key()).unwrap(),
        );
        let expires = now().unwrap() + 120;
        let payload = serde_json::to_vec(&input(expires)).unwrap();
        let id = host
            .reports
            .stage(&payload, signer().sign(&payload).as_ref())
            .unwrap();
        let router = private_report_router(host.clone());
        Self {
            root,
            host,
            router,
            id,
            expires,
        }
    }
    fn session(&self, user: i64) -> String {
        let at = now().unwrap();
        self.host
            .auth
            .issue_session(
                UserCredential::verified("synthetic_provider_token".into(), user, at + 600)
                    .unwrap(),
                None,
                at,
            )
            .unwrap()
            .session_cookie
    }
    fn report(&self, suffix: &str) -> String {
        format!("/reports/{}{suffix}", self.id)
    }
    async fn response(&self, uri: &str, token: Option<&str>) -> axum::response::Response {
        let mut b = Request::builder().uri(uri).header(header::HOST, AUTHORITY);
        if let Some(token) = token {
            b = b.header(header::COOKIE, format!("{SESSION}={token}"));
        }
        self.router
            .clone()
            .oneshot(b.body(Body::empty()).unwrap())
            .await
            .unwrap()
    }
    async fn denied(&self, uri: &str, token: Option<&str>) {
        let r = self.response(uri, token).await;
        assert_eq!(r.status(), StatusCode::NOT_FOUND, "{uri}");
        assert!(
            !r.headers()
                .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        );
        assert_eq!(r.headers()[header::CACHE_CONTROL], "no-store, private");
        assert_eq!(
            r.into_body().collect().await.unwrap().to_bytes(),
            "Not found\n"
        );
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn input(expires: i64) -> PrivateReportInput {
    PrivateReportInput {
        schema: "csb-private-report-input-v1".into(),
        app_id: 10,
        engine_sha256: "b".repeat(64),
        baseline: "c".repeat(40),
        proposal: "d".repeat(40),
        installation_id: 20,
        repository_id: 30,
        viewer_ids: vec![7],
        expires_at_s: expires,
        scope_sha256: "a".repeat(64),
        resources: [
            PrivateResource::Metadata,
            PrivateResource::Detail,
            PrivateResource::Chunk { number: 1 },
            PrivateResource::Export,
        ]
        .into_iter()
        .map(|resource| PrivateResourceInput {
            resource,
            body: if resource == PrivateResource::Export {
                SENTINEL.into()
            } else {
                format!("{{\"fixture\":\"{SENTINEL}\"}}")
            },
        })
        .collect(),
    }
}

#[tokio::test]
async fn every_resource_requires_its_own_session_scope_and_provider_check() {
    let f = Fixture::new();
    let viewer = f.session(7);
    let other = f.session(8);
    for suffix in ["", "/detail", "/chunks/1", "/export"] {
        let route = f.report(suffix);
        f.denied(&route, None).await;
        f.denied(&route, Some(&other)).await;
        let response = f.response(&route, Some(&viewer)).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers()[header::CACHE_CONTROL],
            "no-store, private"
        );
        assert_eq!(
            response.headers()[header::X_CONTENT_TYPE_OPTIONS],
            "nosniff"
        );
        if suffix == "/export" {
            assert!(response.headers().contains_key(header::CONTENT_DISPOSITION));
        }
        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert!(std::str::from_utf8(&body).unwrap().contains(SENTINEL));
    }
    assert_eq!(f.host.auth.provider.checks.load(Ordering::SeqCst), 4);
    for route in [
        format!("/reports/{}", "d".repeat(64)),
        f.report("/chunks/2"),
        f.report("/chunks/01"),
        "/index.json".into(),
        "/reviews/anything/detail".into(),
        "/github-app/setup".into(),
        "/workspace/".into(),
    ] {
        f.denied(&route, Some(&viewer)).await;
    }
    let head = Request::head(f.report("/detail"))
        .header(header::HOST, AUTHORITY)
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        f.router.clone().oneshot(head).await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
    let wrong_host = Request::get(f.report(""))
        .header(header::HOST, "public.example.test")
        .header(header::COOKIE, format!("{SESSION}={viewer}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        f.router.clone().oneshot(wrong_host).await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(f.host.auth.provider.checks.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn expiry_withdrawal_outage_and_logout_during_authorization_fail_closed() {
    let f = Fixture::new();
    let viewer = f.session(7);
    let expired = f.session(7);
    f.host
        .auth
        .sessions
        .lock()
        .unwrap()
        .get_mut(&digest(&expired))
        .unwrap()
        .expires_at_s = now().unwrap();
    f.denied(&f.report(""), Some(&expired)).await;
    assert!(matches!(
        f.host
            .reports
            .grant(&f.id, 7, PrivateResource::Metadata, f.expires),
        Err(SetupError::Denied)
    ));
    for error in [
        SetupError::Unavailable,
        SetupError::Denied,
        SetupError::Capacity,
    ] {
        *f.host.auth.provider.result.lock().unwrap() = Some(error);
        f.denied(&f.report("/chunks/1"), Some(&viewer)).await;
    }
    *f.host.auth.provider.result.lock().unwrap() = None;
    let host = Arc::downgrade(&f.host);
    let token = viewer.clone();
    *f.host.auth.provider.hook.lock().unwrap() = Some(Box::new(move || {
        host.upgrade().unwrap().auth.logout(&token).unwrap()
    }));
    f.denied(&f.report("/export"), Some(&viewer)).await;
    let viewer = f.session(7);
    let id = f.id.clone();
    let root = f.root.clone();
    *f.host.auth.provider.hook.lock().unwrap() = Some(Box::new(move || {
        PrivateReportStore::open(&root, 10, artifact_key())
            .unwrap()
            .revoke(&id)
            .unwrap()
    }));
    f.denied(&f.report("/detail"), Some(&viewer)).await;
    f.denied(&f.report("/chunks/1"), Some(&viewer)).await;
    let reopened = PrivateReportStore::open(&f.root, 10, artifact_key()).unwrap();
    assert!(matches!(
        reopened.grant(&f.id, 7, PrivateResource::Detail, now().unwrap()),
        Err(SetupError::Denied)
    ));
    assert!(PrivateReportStore::open(&f.root, 11, artifact_key()).is_err());
    assert!(PrivateReportStore::open(&f.root, 10, [0; 32]).is_err());
}

#[tokio::test]
async fn budget_blocks_provider_access_before_returning_any_resource() {
    let f = Fixture::new();
    let token = f.session(7);
    for _ in 0..(400 / READ_TICKETS) {
        assert_eq!(
            f.response(&f.report(""), Some(&token)).await.status(),
            StatusCode::OK
        );
    }
    f.denied(&f.report("/export"), Some(&token)).await;
    let setup = SetupConfig::new(10, "fixture".into(), ORIGIN.into()).unwrap();
    let host =
        PrivateReportHost::open(&f.root, setup, Provider::default(), artifact_key()).unwrap();
    assert!(matches!(
        host.read(&token, &f.id, PrivateResource::Metadata),
        Err(SetupError::Authentication)
    ));
    assert!(matches!(
        host.read(
            &host
                .auth
                .issue_session(
                    UserCredential::verified(
                        "synthetic_provider_token".into(),
                        7,
                        now().unwrap() + 60
                    )
                    .unwrap(),
                    None,
                    now().unwrap()
                )
                .unwrap()
                .session_cookie,
            &f.id,
            PrivateResource::Metadata
        ),
        Err(SetupError::Capacity)
    ));
    assert_eq!(host.auth.provider.checks.load(Ordering::SeqCst), 0);
}

#[test]
fn signed_input_binds_app_scope_and_content_and_cannot_replay_after_revocation() {
    let f = Fixture::new();
    let payload = serde_json::to_vec(&input(f.expires)).unwrap();
    let sig = signer().sign(&payload);
    let mut changed = payload.clone();
    changed.push(b' ');
    assert!(matches!(
        f.host.reports.stage(&changed, sig.as_ref()),
        Err(SetupError::Denied)
    ));
    let wrong = Ed25519KeyPair::from_seed_unchecked(&[43; 32]).unwrap();
    assert!(matches!(
        f.host
            .reports
            .stage(&payload, wrong.sign(&payload).as_ref()),
        Err(SetupError::Denied)
    ));
    let mut foreign = input(f.expires);
    foreign.app_id = 11;
    let foreign = serde_json::to_vec(&foreign).unwrap();
    assert!(matches!(
        f.host
            .reports
            .stage(&foreign, signer().sign(&foreign).as_ref()),
        Err(SetupError::Invalid)
    ));
    let grant = f
        .host
        .reports
        .grant(&f.id, 7, PrivateResource::Metadata, now().unwrap())
        .unwrap();
    let c = rusqlite::Connection::open(f.root.join("private-artifacts.sqlite3")).unwrap();
    c.execute(
        "UPDATE resources SET body=?1 WHERE artifact_id=?2 AND resource=?3",
        params![
            b"{\"changed\":true}".as_slice(),
            f.id,
            "{\"kind\":\"metadata\"}"
        ],
    )
    .unwrap();
    assert!(matches!(
        f.host
            .reports
            .read(&f.id, 7, PrivateResource::Metadata, &grant, now().unwrap()),
        Err(SetupError::Denied)
    ));
    f.host.reports.revoke(&f.id).unwrap();
    assert!(f.host.reports.stage(&payload, sig.as_ref()).is_err());
    assert_eq!(f.host.reports.prune_at(f.expires).unwrap(), 1);
    assert_eq!(
        c.query_row("SELECT count(*) FROM resources", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn logout_fences_pending_exchange_even_when_provider_slots_are_exhausted() {
    let f = Fixture::new();
    let cookie = f.session(7);
    let pending = f.host.auth.begin_login(None).unwrap();
    let state = pending
        .authorize_url
        .split("&state=")
        .nth(1)
        .unwrap()
        .to_owned();
    let browser = pending.browser_cookie;
    let host = Arc::downgrade(&f.host);
    let browser_for_hook = browser.clone();
    *f.host.auth.provider.exchange_hook.lock().unwrap() = Some(Box::new(move || {
        host.upgrade()
            .unwrap()
            .logout(None, Some(&browser_for_hook))
            .unwrap()
    }));
    assert!(matches!(
        f.host.login(
            &state,
            &browser,
            "synthetic_code",
            None,
            "192.0.2.1".parse().unwrap()
        ),
        Err(SetupError::Authentication)
    ));
    let _provider_permits = f.host.admission.clone().try_acquire_many_owned(4).unwrap();
    let response = f
        .router
        .clone()
        .oneshot(
            Request::post("/v1/github-app/logout")
                .header(header::HOST, AUTHORITY)
                .header(header::ORIGIN, ORIGIN)
                .header(header::COOKIE, format!("{SESSION}={cookie}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert!(f.host.auth.session(&cookie, now().unwrap()).is_err());
}

#[test]
fn login_limits_aggregate_ipv6_and_leave_capacity_for_other_requesters() {
    let f = Fixture::new();
    let at = now().unwrap();
    let first = "2001:db8:5::1".parse().unwrap();
    let same_prefix = "2001:db8:5::2".parse().unwrap();
    let different = "2001:db8:6::1".parse().unwrap();
    for _ in 0..4 {
        assert!(budget::reserve_attempt(&f.host.auth.storage, first, true, at).is_ok());
    }
    assert_eq!(
        budget::reserve_attempt(&f.host.auth.storage, same_prefix, true, at),
        Err(SetupError::Capacity)
    );
    assert!(budget::reserve_attempt(&f.host.auth.storage, different, true, at).is_ok());
}
#[tokio::test]
async fn public_projection_does_not_serve_private_ids_or_sessions() {
    let f = Fixture::new();
    let public = f.root.join("public-test");
    std::fs::create_dir(&public).unwrap();
    let db_path = public.join("public.sqlite");
    let artifact_path = public.join("artifacts");
    let storage = || Storage::open(&db_path, &artifact_path).unwrap();
    let queue = Arc::new(AppExecutionQueue::new(storage(), 10).unwrap());
    let public_store =
        AppReportStore::new(public.join("site"), storage(), queue, vec![1; 32], 10).unwrap();
    let router = app_report_router(Arc::new(public_store));
    let viewer = f.session(7);
    assert_eq!(
        f.response(&f.report("/detail"), Some(&viewer))
            .await
            .status(),
        StatusCode::OK
    );
    for (uri, status) in [
        ("/workspace/".into(), StatusCode::OK),
        (f.report("/detail"), StatusCode::NOT_FOUND),
        (
            format!("/reviews/{}/manifest.json", f.id),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let response = router
            .clone()
            .oneshot(
                Request::get(uri)
                    .header(header::COOKIE, format!("{SESSION}={viewer}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), status);
        assert!(response.headers().get(header::SET_COOKIE).is_none());
        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert!(!String::from_utf8_lossy(&body).contains(SENTINEL));
    }
}

#[tokio::test]
async fn oauth_cookie_is_private_bound_and_single_use() {
    let f = Fixture::new();
    let login = |origin: &str| {
        Request::post("/v1/github-app/login")
            .header(header::HOST, AUTHORITY)
            .header(header::ORIGIN, origin)
            .header("x-csb-client-ip", "192.0.2.1")
            .body(Body::empty())
            .unwrap()
    };
    let cross_site = f
        .router
        .clone()
        .oneshot(login("https://other.example.test"))
        .await
        .unwrap();
    assert_eq!(cross_site.status(), StatusCode::NOT_FOUND);
    assert!(cross_site.headers().get(header::SET_COOKIE).is_none());
    let start = f.router.clone().oneshot(login(ORIGIN)).await.unwrap();
    assert_eq!(start.status(), StatusCode::SEE_OTHER);
    let location = start.headers()[header::LOCATION].to_str().unwrap();
    assert!(location.contains("code_challenge_method=S256"));
    let state = location.split("&state=").nth(1).unwrap();
    let nonce = start.headers()[header::SET_COOKIE].to_str().unwrap();
    assert!(nonce.contains("Secure; HttpOnly; SameSite=Lax"));
    let nonce = nonce.split(';').next().unwrap();
    assert!(nonce.starts_with(LOGIN));
    let callback = |browser: &str| {
        Request::get(format!(
            "/v1/github-app/callback?state={state}&code=synthetic_code"
        ))
        .header(header::HOST, AUTHORITY)
        .header(header::COOKIE, browser)
        .header("x-csb-client-ip", "192.0.2.1")
        .body(Body::empty())
        .unwrap()
    };
    let wrong = f
        .router
        .clone()
        .oneshot(callback(&format!("{LOGIN}={}", "c".repeat(64))))
        .await
        .unwrap();
    assert!(
        !wrong
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .any(|h| h.to_str().unwrap().starts_with(SESSION))
    );
    let response = f.router.clone().oneshot(callback(nonce)).await.unwrap();
    let cookie = response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap())
        .find(|h| h.starts_with(SESSION))
        .unwrap();
    let token = cookie.split(';').next().unwrap().split('=').nth(1).unwrap();
    assert_eq!(
        f.response(&f.report(""), Some(token)).await.status(),
        StatusCode::OK
    );
    let replay = f.router.clone().oneshot(callback(nonce)).await.unwrap();
    assert!(
        !replay
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .any(|h| h.to_str().unwrap().starts_with(SESSION))
    );
    for origin in ["https://other.example.test", ORIGIN] {
        let request = Request::post("/v1/github-app/logout")
            .header(header::HOST, AUTHORITY)
            .header(header::ORIGIN, origin)
            .header(header::COOKIE, format!("{SESSION}={token}"))
            .body(Body::empty())
            .unwrap();
        let response = f.router.clone().oneshot(request).await.unwrap();
        assert_eq!(
            response.status(),
            if origin == ORIGIN {
                StatusCode::SEE_OTHER
            } else {
                StatusCode::NOT_FOUND
            }
        );
    }
    f.denied(&f.report(""), Some(token)).await;
}
