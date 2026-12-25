use super::*;
use crate::marketplace::{Account, MarketplaceAuthority};
use axum::body::Body;
use std::sync::Arc;
use tower::ServiceExt;

struct Offline;
impl MarketplaceAuthority for Offline {
    fn account(&self, _: i64) -> Result<Account, MarketplaceError> {
        Err(MarketplaceError::Unavailable)
    }
    fn free_plan(&self, _: i64) -> bool {
        false
    }
    fn installation(&self, _: i64) -> Result<Account, MarketplaceError> {
        Err(MarketplaceError::Unavailable)
    }

    fn revoke_oauth_token(&self, _: &str) -> Result<(), MarketplaceError> {
        Err(MarketplaceError::Unavailable)
    }
    fn user_purchases(&self, _: &str) -> Result<Vec<Account>, MarketplaceError> {
        Err(MarketplaceError::Unavailable)
    }
}
fn app() -> Router {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
    let p = std::env::temp_dir().canonicalize().unwrap().join(format!(
        "csb-marketplace-http-{}-{}.sqlite",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let service =
        Arc::new(MarketplaceService::open(&p, vec![b'x'; 32], Arc::new(Offline)).unwrap());
    marketplace_router(MarketplaceRouterConfig { service })
}
#[tokio::test]
async fn duplicate_delivery_header_is_rejected_before_delivery_processing() {
    let mut request = axum::http::Request::builder()
        .method("POST")
        .uri("/v1/marketplace/webhook")
        .header("content-type", "application/json")
        .body(Body::empty())
        .unwrap();
    request.headers_mut().append(
        "x-github-delivery",
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".parse().unwrap(),
    );
    request.headers_mut().append(
        "x-github-delivery",
        "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb".parse().unwrap(),
    );
    let response = app().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}
#[tokio::test]
async fn oversized_webhook_body_is_bounded_by_router() {
    let request = axum::http::Request::builder()
        .method("POST")
        .uri("/v1/marketplace/webhook")
        .header("content-type", "application/json")
        .header("x-github-delivery", "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa")
        .header("x-github-event", "marketplace_purchase")
        .header("x-hub-signature-256", format!("sha256={}", "a".repeat(64)))
        .body(Body::from(vec![b'x'; 1024 * 1024 + 1]))
        .unwrap();
    let response = app().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
}
