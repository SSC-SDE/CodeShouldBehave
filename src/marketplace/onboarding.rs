//! Browser-only Marketplace bootstrap. No OAuth token crosses an HTTP request boundary here.
use super::{MarketplaceError, MarketplaceService};
use crate::github_app_setup::{
    GitHubWebProvider, SetupConfig, cookie, encode, pkce_challenge, secret, set_cookie,
    valid_secret,
};
use axum::{
    Router,
    extract::{Query, State, rejection::QueryRejection},
    http::{HeaderMap, HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use ring::digest::{SHA256, digest};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

const COOKIE: &str = "__Host-csb_marketplace";
const BROWSER_TTL: i64 = 600;
const MAX_PENDING: usize = 64;
type StateKey = [u8; 32];
type PendingStates = Mutex<BTreeMap<StateKey, Pending>>;

struct Pending {
    browser: StateKey,
    installation: i64,
    expires: Instant,
}

trait Operation: Send + Sync {
    fn provision(
        &self,
        code: &str,
        callback: &str,
        verifier: &str,
        installation: i64,
    ) -> Result<(), MarketplaceError>;
}
struct Provision {
    service: Arc<MarketplaceService>,
    oauth: GitHubWebProvider,
}
impl Operation for Provision {
    fn provision(
        &self,
        code: &str,
        callback: &str,
        verifier: &str,
        installation: i64,
    ) -> Result<(), MarketplaceError> {
        let token = self
            .oauth
            .marketplace_oauth_token(code, callback, verifier)
            .map_err(|_| MarketplaceError::Authentication)?;
        self.service.onboard_installation(&token, installation)
    }
}

pub struct MarketplaceBrowserConfig {
    origin: String,
    host: String,
    native_origin: String,
    callback: String,
    client_id: String,
    operation: Arc<dyn Operation>,
    pending: PendingStates,
    exchanges: Arc<Semaphore>,
}
impl MarketplaceBrowserConfig {
    pub fn new(
        service: Arc<MarketplaceService>,
        app_id: i64,
        client_id: String,
        client_secret: String,
        origin: String,
        native_origin: String,
    ) -> Result<Self, MarketplaceError> {
        let cfg = SetupConfig::new(app_id, client_id.clone(), origin.clone())
            .map_err(|_| MarketplaceError::Invalid)?;
        SetupConfig::new(app_id, client_id.clone(), native_origin.clone())
            .map_err(|_| MarketplaceError::Invalid)?;
        if origin.eq_ignore_ascii_case(&native_origin) {
            return Err(MarketplaceError::Invalid);
        }
        let callback = cfg.callback_url();
        let oauth =
            GitHubWebProvider::new(cfg, client_secret).map_err(|_| MarketplaceError::Invalid)?;
        Ok(Self::configured(
            origin,
            native_origin,
            callback,
            client_id,
            Arc::new(Provision { service, oauth }),
        ))
    }
    fn configured(
        origin: String,
        native_origin: String,
        callback: String,
        client_id: String,
        operation: Arc<dyn Operation>,
    ) -> Self {
        Self {
            host: origin.trim_start_matches("https://").to_owned(),
            origin,
            native_origin,
            callback,
            client_id,
            operation,
            pending: Mutex::new(BTreeMap::new()),
            exchanges: Arc::new(Semaphore::new(4)),
        }
    }
}

pub fn marketplace_onboarding_router(config: MarketplaceBrowserConfig) -> Router {
    Router::new()
        .route("/github-app/setup", get(page))
        .route("/v1/marketplace/login", post(start))
        .route("/v1/github-app/callback", get(callback))
        .layer(middleware::from_fn(headers))
        .with_state(Arc::new(config))
}

async fn headers(req: axum::extract::Request, next: Next) -> Response {
    let mut response = next.run(req).await;
    for (name, value) in [
        ("cache-control", "no-store"),
        ("referrer-policy", "no-referrer"),
        ("x-content-type-options", "nosniff"),
        (
            "content-security-policy",
            "default-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
        ),
    ] {
        response
            .headers_mut()
            .insert(name, HeaderValue::from_static(value));
    }
    response
}

fn exact_header(headers: &HeaderMap, field: &str, expected: &str) -> bool {
    let mut values = headers.get_all(field).iter();
    values.next().and_then(|v| v.to_str().ok()) == Some(expected) && values.next().is_none()
}
fn key(s: &str) -> StateKey {
    digest(&SHA256, s.as_bytes())
        .as_ref()
        .try_into()
        .expect("SHA-256 width")
}
fn refused(status: StatusCode) -> Response {
    (
        status,
        "Marketplace setup could not be verified. Restart setup from GitHub.",
    )
        .into_response()
}

#[derive(Deserialize)]
struct InstallationQuery {
    installation_id: i64,
}
#[derive(Deserialize)]
struct CallbackQuery {
    state: Option<String>,
    code: Option<String>,
    error: Option<String>,
}

async fn page(
    State(state): State<Arc<MarketplaceBrowserConfig>>,
    headers: HeaderMap,
    query: Result<Query<InstallationQuery>, QueryRejection>,
) -> Response {
    let Ok(Query(q)) = query else {
        return refused(StatusCode::BAD_REQUEST);
    };
    if q.installation_id <= 0 || !exact_header(&headers, "host", &state.host) {
        return refused(StatusCode::FORBIDDEN);
    }
    Html(format!("<!doctype html><html lang=en><meta charset=utf-8><title>Set up CodeShouldBehave</title><main><h1>Set up CodeShouldBehave</h1><p>Verify your free Marketplace plan through GitHub. This does not authorize repository access, analysis, or publication.</p><form method=post action=\"/v1/marketplace/login?installation_id={}\"><button>Continue with GitHub</button></form></main></html>", q.installation_id)).into_response()
}

async fn start(
    State(state): State<Arc<MarketplaceBrowserConfig>>,
    headers: HeaderMap,
    query: Result<Query<InstallationQuery>, QueryRejection>,
) -> Response {
    let Ok(Query(q)) = query else {
        return refused(StatusCode::BAD_REQUEST);
    };
    if q.installation_id <= 0
        || !exact_header(&headers, "host", &state.host)
        || !exact_header(&headers, "origin", &state.origin)
    {
        return refused(StatusCode::FORBIDDEN);
    }
    let (Ok(nonce), Ok(browser)) = (secret(), secret()) else {
        return refused(StatusCode::SERVICE_UNAVAILABLE);
    };
    let now = Instant::now();
    {
        let Ok(mut pending) = state.pending.lock() else {
            return refused(StatusCode::SERVICE_UNAVAILABLE);
        };
        pending.retain(|_, p| p.expires > now);
        if pending.len() >= MAX_PENDING {
            return refused(StatusCode::TOO_MANY_REQUESTS);
        }
        pending.insert(
            key(&nonce),
            Pending {
                browser: key(&browser),
                installation: q.installation_id,
                expires: now + Duration::from_secs(BROWSER_TTL as u64),
            },
        );
    }
    let mut response = Redirect::to(&format!("https://github.com/login/oauth/authorize?client_id={}&redirect_uri={}&code_challenge_method=S256&code_challenge={}&state={nonce}",
        state.client_id, encode(&state.callback), pkce_challenge(&browser))).into_response();
    set_cookie(&mut response, COOKIE, &browser, BROWSER_TTL);
    response
}

async fn callback(
    State(state): State<Arc<MarketplaceBrowserConfig>>,
    headers: HeaderMap,
    query: Result<Query<CallbackQuery>, QueryRejection>,
) -> Response {
    let Ok(Query(q)) = query else {
        return refused(StatusCode::BAD_REQUEST);
    };
    if !exact_header(&headers, "host", &state.host) {
        return refused(StatusCode::FORBIDDEN);
    }
    let (Some(nonce), Ok(browser)) = (
        q.state.filter(|s| valid_secret(s)),
        cookie(&headers, COOKIE),
    ) else {
        return refused(StatusCode::UNAUTHORIZED);
    };
    let Ok(permit) = state.exchanges.clone().try_acquire_owned() else {
        return refused(StatusCode::TOO_MANY_REQUESTS);
    };
    let installation = {
        let Ok(mut pending) = state.pending.lock() else {
            return refused(StatusCode::SERVICE_UNAVAILABLE);
        };
        let index = key(&nonce);
        if !pending
            .get(&index)
            .is_some_and(|p| p.expires > Instant::now() && p.browser == key(&browser))
        {
            return refused(StatusCode::UNAUTHORIZED);
        }
        pending.remove(&index).map(|p| p.installation)
    };
    let code = q.code.filter(|s| {
        !s.is_empty()
            && s.len() <= 512
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    });
    let mut response = if let (Some(installation), Some(code), None) = (installation, code, q.error)
    {
        let target = format!(
            "{}/github-app/setup?installation_id={installation}",
            state.native_origin
        );
        let result = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            state
                .operation
                .provision(&code, &state.callback, &browser, installation)
        })
        .await;
        if matches!(result, Ok(Ok(()))) {
            Redirect::to(&target).into_response()
        } else {
            refused(StatusCode::FORBIDDEN)
        }
    } else {
        refused(StatusCode::UNAUTHORIZED)
    };
    set_cookie(&mut response, COOKIE, "", 0);
    response
}

#[cfg(test)]
mod tests;
