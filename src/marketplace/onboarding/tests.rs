use super::*;
use axum::{body::Body, http::Request};
use std::sync::atomic::{AtomicUsize, Ordering};
use tower::ServiceExt;

struct Fixture {
    calls: AtomicUsize,
    deny: bool,
}
impl Operation for Fixture {
    fn provision(
        &self,
        code: &str,
        callback: &str,
        verifier: &str,
        installation: i64,
    ) -> Result<(), MarketplaceError> {
        assert_eq!(code, "synthetic_code");
        assert_eq!(
            callback,
            "https://marketplace.example.test/v1/github-app/callback"
        );
        assert!(valid_secret(verifier));
        assert_eq!(installation, 11);
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.deny {
            Err(MarketplaceError::Denied)
        } else {
            Ok(())
        }
    }
}

fn router(deny: bool) -> (Router, Arc<Fixture>) {
    let f = Arc::new(Fixture {
        calls: AtomicUsize::new(0),
        deny,
    });
    let config = MarketplaceBrowserConfig::configured(
        "https://marketplace.example.test".into(),
        "https://setup.example.test".into(),
        "https://marketplace.example.test/v1/github-app/callback".into(),
        "fixture".into(),
        f.clone(),
    );
    (marketplace_onboarding_router(config), f)
}

async fn start_from(app: &Router, origin: &str) -> Response {
    app.clone()
        .oneshot(
            Request::post("/v1/marketplace/login?installation_id=11")
                .header("host", "marketplace.example.test")
                .header("origin", origin)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}

fn flow(response: &Response) -> (String, String) {
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let loc = response.headers()["location"].to_str().unwrap();
    assert!(loc.starts_with("https://github.com/login/oauth/authorize?"));
    assert!(loc.contains("code_challenge_method=S256"));
    let nonce = loc.split("&state=").nth(1).unwrap().to_owned();
    let cookie = response.headers()["set-cookie"].to_str().unwrap();
    for flag in ["Path=/", "Secure", "HttpOnly", "SameSite=Lax"] {
        assert!(cookie.contains(flag));
    }
    let cookie = cookie.split(';').next().unwrap().to_owned();
    assert!(!loc.contains(cookie.split_once('=').unwrap().1));
    (nonce, cookie)
}

async fn finalize(app: &Router, state: &str, cookie: &str) -> Response {
    app.clone()
        .oneshot(
            Request::get(format!(
                "/v1/github-app/callback?state={state}&code=synthetic_code"
            ))
            .header("host", "marketplace.example.test")
            .header("cookie", cookie)
            .body(Body::empty())
            .unwrap(),
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn cross_origin_and_cross_browser_cannot_use_state_and_success_is_one_shot() {
    let (app, fixture) = router(false);
    assert_eq!(
        start_from(&app, "https://foreign.example.test")
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let (nonce, cookie) = flow(&start_from(&app, "https://marketplace.example.test").await);
    let forged = format!("{COOKIE}={}", "a".repeat(64));
    assert_eq!(
        finalize(&app, &nonce, &forged).await.status(),
        StatusCode::UNAUTHORIZED
    );
    let response = finalize(&app, &nonce, &cookie).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        response.headers()["location"],
        "https://setup.example.test/github-app/setup?installation_id=11"
    );
    assert_eq!(response.headers()["referrer-policy"], "no-referrer");
    assert!(
        response.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );
    assert_eq!(
        finalize(&app, &nonce, &cookie).await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn denied_subscription_does_not_redirect_or_grant_a_setup_session() {
    let (app, fixture) = router(true);
    let (nonce, cookie) = flow(&start_from(&app, "https://marketplace.example.test").await);
    let response = finalize(&app, &nonce, &cookie).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(!response.headers().contains_key("location"));
    assert!(
        response.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );
    assert_eq!(
        finalize(&app, &nonce, &cookie).await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 1);
}
