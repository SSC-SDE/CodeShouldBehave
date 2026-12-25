use super::{AppWebhookInbox, MAX_BODY, delivery_id, supported_event};
use crate::github_app_setup::SetupError;
use axum::{
    Json, Router,
    body::to_bytes,
    extract::{Request, State},
    http::{HeaderMap, StatusCode, header},
    routing::post,
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};

pub fn webhook_router(inbox: Arc<AppWebhookInbox>) -> Router {
    Router::new()
        .route("/v1/github-app/webhook", post(deliver))
        .with_state(inbox)
}
fn unique<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}
fn reject(code: StatusCode) -> (StatusCode, Json<Value>) {
    (code, Json(json!({"error":"webhook_not_accepted"})))
}

async fn deliver(
    State(inbox): State<Arc<AppWebhookInbox>>,
    request: Request,
) -> (StatusCode, Json<Value>) {
    let headers = request.headers();
    let Some(media_type) = unique(headers, "content-type") else {
        return reject(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    };
    let mut media = media_type.split(';').map(str::trim);
    if !media
        .next()
        .is_some_and(|m| m.eq_ignore_ascii_case("application/json"))
        || media
            .next()
            .is_some_and(|m| !m.eq_ignore_ascii_case("charset=utf-8"))
        || media.next().is_some()
        || headers.contains_key(header::CONTENT_ENCODING)
    {
        return reject(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    let (Some(id), Some(event), Some(signature)) = (
        unique(headers, "x-github-delivery").filter(|v| delivery_id(v)),
        unique(headers, "x-github-event").filter(|v| supported_event(v)),
        unique(headers, "x-hub-signature-256").filter(|v| v.len() == 71),
    ) else {
        return reject(StatusCode::BAD_REQUEST);
    };
    if request.uri().query().is_some() {
        return reject(StatusCode::BAD_REQUEST);
    }
    let Ok(permit) = inbox.ingress.clone().try_acquire_owned() else {
        return reject(StatusCode::TOO_MANY_REQUESTS);
    };
    let (id, event, signature) = (id.to_owned(), event.to_owned(), signature.to_owned());
    let body = match tokio::time::timeout(
        Duration::from_secs(5),
        to_bytes(request.into_body(), MAX_BODY),
    )
    .await
    {
        Ok(Ok(body)) => body,
        Ok(Err(_)) => return reject(StatusCode::PAYLOAD_TOO_LARGE),
        Err(_) => return reject(StatusCode::REQUEST_TIMEOUT),
    };
    match tokio::task::spawn_blocking(move || {
        let _permit = permit;
        inbox.accept(&id, &event, &signature, &body)
    })
    .await
    {
        Ok(Ok(receipt)) => (StatusCode::ACCEPTED, Json(json!(receipt))),
        Ok(Err(SetupError::Authentication | SetupError::Denied)) => reject(StatusCode::FORBIDDEN),
        Ok(Err(SetupError::Capacity)) => reject(StatusCode::TOO_MANY_REQUESTS),
        Ok(Err(SetupError::Conflict)) => reject(StatusCode::CONFLICT),
        Ok(Err(SetupError::Invalid)) => reject(StatusCode::BAD_REQUEST),
        _ => reject(StatusCode::SERVICE_UNAVAILABLE),
    }
}
