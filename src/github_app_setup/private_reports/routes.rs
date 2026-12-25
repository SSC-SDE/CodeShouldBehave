use super::*;
use axum::{
    Router,
    extract::{Path, Query, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use serde::Deserialize;

const LOGIN: &str = "__Host-csb-private-login";
const SESSION: &str = "__Host-csb-private-session";

pub fn private_report_router<P: PrivateReportProvider>(host: Arc<PrivateReportHost<P>>) -> Router {
    let authority = host
        .auth
        .config
        .origin
        .trim_start_matches("https://")
        .to_owned();
    Router::new()
        .route("/", get(|| async { Html(concat!(
            "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">",
            "<title>CodeShouldBehave private reports</title><h1>Private reports</h1>",
            "<p>Sign in with GitHub, then reopen the private report link provided by your operator.</p>",
            "<form method=\"post\" action=\"/v1/github-app/login\"><button>Sign in with GitHub</button></form>",
            "<form method=\"post\" action=\"/v1/github-app/logout\"><button>Sign out</button></form></html>"
        )) }))
        .route("/v1/github-app/login", post(login::<P>))
        .route("/v1/github-app/callback", get(callback::<P>).head(|| async { denied() }))
        .route("/v1/github-app/logout", post(logout::<P>))
        .route("/reports/{id}", get(metadata::<P>))
        .route("/reports/{id}/detail", get(detail::<P>))
        .route("/reports/{id}/chunks/{number}", get(chunk::<P>))
        .route("/reports/{id}/export", get(export::<P>))
        .fallback(|| async { denied() })
        .with_state(host)
        .layer(middleware::from_fn(move |request: Request, next: Next| {
            let allowed = exact_header(request.headers(), header::HOST, &authority);
            async move {
                let mut response = if allowed { next.run(request).await } else { denied() };
                for (key, value) in [
                    ("cache-control", "no-store, private"),
                    ("content-security-policy", "default-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'"),
                    ("cross-origin-resource-policy", "same-origin"),
                    ("referrer-policy", "no-referrer"),
                    ("x-content-type-options", "nosniff"),
                ] {
                    response.headers_mut().insert(key, HeaderValue::from_static(value));
                }
                response
            }
        }))
}

fn exact_header(headers: &HeaderMap, name: header::HeaderName, expected: &str) -> bool {
    let mut values = headers.get_all(name).iter();
    values.next().and_then(|value| value.to_str().ok()) == Some(expected) && values.next().is_none()
}

fn source(headers: &HeaderMap) -> Option<std::net::IpAddr> {
    let mut values = headers.get_all("x-csb-client-ip").iter();
    let ip = values.next()?.to_str().ok()?.parse().ok()?;
    values.next().is_none().then_some(ip)
}

fn denied() -> Response {
    (StatusCode::NOT_FOUND, "Not found\n").into_response()
}

async fn login<P: PrivateReportProvider>(
    State(host): State<Arc<PrivateReportHost<P>>>,
    headers: HeaderMap,
) -> Response {
    if !exact_header(&headers, header::ORIGIN, &host.auth.config.origin) {
        return denied();
    }
    let Some(source) = source(&headers) else {
        return denied();
    };
    let previous = http::cookie(&headers, LOGIN).ok();
    let Ok(permit) = host.admission.clone().try_acquire_owned() else {
        return denied();
    };
    match tokio::task::spawn_blocking(move || {
        let _permit = permit;
        budget::reserve_attempt(&host.auth.storage, source, false, now()?)?;
        if let Some(previous) = previous {
            host.logout(None, Some(&previous))?;
        }
        host.auth.begin_login(None)
    })
    .await
    {
        Ok(Ok(start)) => {
            let mut response = Redirect::to(&start.authorize_url).into_response();
            http::set_cookie(&mut response, LOGIN, &start.browser_cookie, STATE_TTL);
            response
        }
        _ => denied(),
    }
}

#[derive(Deserialize)]
struct Callback {
    state: String,
    code: String,
    error: Option<String>,
}

async fn callback<P: PrivateReportProvider>(
    State(host): State<Arc<PrivateReportHost<P>>>,
    headers: HeaderMap,
    query: std::result::Result<Query<Callback>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let mut response = Redirect::to("/").into_response();
    http::set_cookie(&mut response, LOGIN, "", 0);
    if let (Ok(Query(q)), Ok(browser), Ok(permit), Some(source)) = (
        query,
        http::cookie(&headers, LOGIN),
        host.admission.clone().try_acquire_owned(),
        source(&headers),
    ) {
        if q.error.is_some() {
            return response;
        }
        let old = http::cookie(&headers, SESSION).ok();
        if let Ok(Ok(login)) = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            host.login(&q.state, &browser, &q.code, old.as_deref(), source)
        })
        .await
        {
            http::set_cookie(&mut response, SESSION, &login.session_cookie, SESSION_TTL);
        }
    }
    response
}

async fn logout<P: PrivateReportProvider>(
    State(host): State<Arc<PrivateReportHost<P>>>,
    headers: HeaderMap,
) -> Response {
    if !exact_header(&headers, header::ORIGIN, &host.auth.config.origin) {
        return denied();
    }
    let token = http::cookie(&headers, SESSION).ok();
    let browser = http::cookie(&headers, LOGIN).ok();
    let Ok(permit) = host.logout_admission.clone().try_acquire_owned() else {
        return denied();
    };
    if !matches!(
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            host.logout(token.as_deref(), browser.as_deref())
        })
        .await,
        Ok(Ok(()))
    ) {
        return denied();
    }
    let mut response = Redirect::to("/").into_response();
    http::set_cookie(&mut response, SESSION, "", 0);
    http::set_cookie(&mut response, LOGIN, "", 0);
    response
}

async fn metadata<P: PrivateReportProvider>(
    State(host): State<Arc<PrivateReportHost<P>>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    resource(host, headers, id, PrivateResource::Metadata).await
}
async fn detail<P: PrivateReportProvider>(
    State(host): State<Arc<PrivateReportHost<P>>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    resource(host, headers, id, PrivateResource::Detail).await
}
async fn chunk<P: PrivateReportProvider>(
    State(host): State<Arc<PrivateReportHost<P>>>,
    Path((id, number)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let Ok(chunk) = number.parse::<u32>() else {
        return denied();
    };
    if chunk.to_string() != number {
        return denied();
    }
    resource(host, headers, id, PrivateResource::Chunk { number: chunk }).await
}
async fn export<P: PrivateReportProvider>(
    State(host): State<Arc<PrivateReportHost<P>>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    resource(host, headers, id, PrivateResource::Export).await
}

async fn resource<P: PrivateReportProvider>(
    host: Arc<PrivateReportHost<P>>,
    headers: HeaderMap,
    id: String,
    resource: PrivateResource,
) -> Response {
    let Ok(token) = http::cookie(&headers, SESSION) else {
        return denied();
    };
    if !valid_secret(&id) {
        return denied();
    }
    let Ok(permit) = host.admission.clone().try_acquire_owned() else {
        return denied();
    };
    match tokio::task::spawn_blocking(move || {
        let _permit = permit;
        host.read(&token, &id, resource)
    })
    .await
    {
        Ok(Ok(bytes)) if resource == PrivateResource::Export => (
            [
                (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=review.md",
                ),
            ],
            bytes,
        )
            .into_response(),
        Ok(Ok(bytes)) => ([(header::CONTENT_TYPE, "application/json")], bytes).into_response(),
        _ => denied(),
    }
}
