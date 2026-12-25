use super::{MAX_BODY, MarketplaceError, MarketplaceService, store::valid_delivery};
use axum::{
    Router,
    body::to_bytes,
    extract::{Request, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use serde_json::json;
use std::{sync::Arc, time::Duration};
use tokio::sync::Semaphore;

pub struct MarketplaceRouterConfig {
    pub service: Arc<MarketplaceService>,
}
struct Ingress {
    service: Arc<MarketplaceService>,
    slots: Arc<Semaphore>,
}
pub fn marketplace_router(config: MarketplaceRouterConfig) -> Router {
    Router::new()
        .route("/v1/marketplace/webhook", post(webhook))
        .with_state(Arc::new(Ingress {
            service: config.service,
            slots: Arc::new(Semaphore::new(4)),
        }))
}
async fn webhook(State(ingress): State<Arc<Ingress>>, req: Request) -> Response {
    let headers = req.headers();
    let mime = one(headers, "content-type").map(|s| s.split(';').map(str::trim));
    if !mime.is_some_and(|mut m| {
        m.next()
            .is_some_and(|v| v.eq_ignore_ascii_case("application/json"))
            && m.next()
                .is_none_or(|v| v.eq_ignore_ascii_case("charset=utf-8"))
            && m.next().is_none()
    }) || headers.contains_key("content-encoding")
    {
        return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
    }
    let (Some(id), Some(event), Some(signature)) = (
        one(headers, "x-github-delivery").filter(|v| valid_delivery(v)),
        one(headers, "x-github-event").filter(|v| matches!(*v, "ping" | "marketplace_purchase")),
        one(headers, "x-hub-signature-256").filter(|v| v.len() == 71),
    ) else {
        return failure(MarketplaceError::Invalid);
    };
    if req.uri().query().is_some() {
        return failure(MarketplaceError::Invalid);
    }
    let Ok(slot) = ingress.slots.clone().try_acquire_owned() else {
        return failure(MarketplaceError::Capacity);
    };
    let (id, event, signature) = (id.to_owned(), event.to_owned(), signature.to_owned());
    let body =
        match tokio::time::timeout(Duration::from_secs(5), to_bytes(req.into_body(), MAX_BODY))
            .await
        {
            Ok(Ok(b)) => b,
            Ok(Err(_)) => return StatusCode::PAYLOAD_TOO_LARGE.into_response(),
            Err(_) => return StatusCode::REQUEST_TIMEOUT.into_response(),
        };
    match tokio::task::spawn_blocking(move || {
        let _slot = slot;
        if event == "ping" {
            ingress.service.accept_ping(&id, &signature, &body)
        } else {
            ingress
                .service
                .accept(&id, &event, &signature, &body)
                .map(|_| ())
        }
    })
    .await
    {
        Ok(Ok(())) => StatusCode::ACCEPTED.into_response(),
        Ok(Err(e)) => failure(e),
        Err(_) => failure(MarketplaceError::Unavailable),
    }
}
fn one<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}
fn failure(error: MarketplaceError) -> Response {
    let status = match error {
        MarketplaceError::Invalid => StatusCode::BAD_REQUEST,
        MarketplaceError::Authentication => StatusCode::UNAUTHORIZED,
        MarketplaceError::Denied => StatusCode::FORBIDDEN,
        MarketplaceError::Conflict => StatusCode::CONFLICT,
        MarketplaceError::Capacity => StatusCode::TOO_MANY_REQUESTS,
        MarketplaceError::Unavailable | MarketplaceError::Database => {
            StatusCode::SERVICE_UNAVAILABLE
        }
    };
    (
        status,
        axum::Json(json!({"error":"marketplace_request_rejected"})),
    )
        .into_response()
}
#[cfg(test)]
mod tests {
    include!("http_tests.rs");
}
