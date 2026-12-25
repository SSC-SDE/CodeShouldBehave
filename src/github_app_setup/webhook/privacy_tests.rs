use super::*;
use serde_json::json;

const DELIVERY: &str = "00000000-0000-0000-0000-000000000001";
const NEXT: &str = "00000000-0000-0000-0000-000000000002";

fn submit(
    queue: &AppWebhookInbox,
    delivery: &str,
    event: &str,
    value: &serde_json::Value,
) -> super::super::Result<WebhookReceipt> {
    let (body, signature) = signed(value);
    queue.accept(delivery, event, &signature, &body)
}
fn rows(f: &Fixture) -> i64 {
    f.host
        .storage
        .lock()
        .unwrap()
        .connection
        .query_row("SELECT count(*) FROM app_webhook_inbox", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn rejects_private_foreign_malformed_and_fork_metadata_before_durable_intake() {
    let f = Fixture::new();
    selected(&f);
    let queue = inbox(&f);
    for (pointer, value) in [
        ("/installation/id", json!(21)),
        ("/repository/id", json!(31)),
        ("/repository/private", json!(true)),
        ("/repository/visibility", json!("internal")),
        ("/pull_request/base/repo/id", json!(31)),
        ("/pull_request/head/repo/id", json!(31)),
        ("/pull_request/head/repo/private", json!(true)),
        ("/pull_request/head/repo", json!(null)),
        ("/repository/private", json!(null)),
    ] {
        let mut p = webhook_pr();
        *p.pointer_mut(pointer).unwrap() = value;
        p["repository"]["full_name"] = json!("PRIVATE_METADATA_SENTINEL");
        assert_eq!(
            submit(&queue, DELIVERY, "pull_request", &p).err(),
            Some(SetupError::Denied),
            "{pointer}"
        );
    }
    let mut mislabeled = webhook_pr();
    mislabeled["action"] = json!("deleted");
    assert_eq!(
        submit(&queue, DELIVERY, "installation", &mislabeled).err(),
        Some(SetupError::Denied)
    );
    assert_eq!(rows(&f), 0);
    assert!(queue.claim().unwrap().is_none());
    assert!(f.provider.source_reads.lock().unwrap().is_empty());
    assert!(submit(&queue, DELIVERY, "pull_request", &webhook_pr()).is_ok());
}

#[test]
fn accepts_signed_ping_without_writing_and_deduplicates_only_the_public_projection() {
    let f = Fixture::new();
    selected(&f);
    let queue = inbox(&f);
    assert!(submit(&queue, DELIVERY, "ping", &json!({"zen":"synthetic"})).is_ok());
    assert_eq!(rows(&f), 0);
    let mut p = webhook_pr();
    let accepted = submit(&queue, DELIVERY, "pull_request", &p).unwrap();
    assert!(!accepted.duplicate);
    p["pull_request"]["body"] = json!("UNPERSISTED_BODY_SENTINEL");
    p["sender"] = json!({"login":"UNPERSISTED_SENDER_SENTINEL"});
    assert!(
        submit(&queue, DELIVERY, "pull_request", &p)
            .unwrap()
            .duplicate
    );
    p["action"] = json!("closed");
    assert_eq!(
        submit(&queue, DELIVERY, "pull_request", &p).err(),
        Some(SetupError::Conflict)
    );
    assert_eq!(rows(&f), 1);
}

#[test]
fn privatization_fences_existing_work_without_persisting_foreign_removal_entries() {
    let f = Fixture::new();
    selected(&f);
    let queue = inbox(&f);
    assert!(submit(&queue, DELIVERY, "pull_request", &webhook_pr()).is_ok());
    let lease = queue.claim().unwrap().unwrap();
    let removed_foreign = json!({"action":"removed","installation":{"id":20},"repositories_removed":[{"id":999,"full_name":"FOREIGN_PRIVATE"}]});
    assert_eq!(
        submit(&queue, NEXT, "installation_repositories", &removed_foreign).err(),
        Some(SetupError::Denied)
    );
    let privatized = json!({"action":"privatized","installation":{"id":20},"repository":{"id":30,"private":true,"full_name":"FORMER_PUBLIC"}});
    assert!(submit(&queue, NEXT, "repository", &privatized).is_ok());
    assert_eq!(queue.finish(&lease).err(), Some(SetupError::Conflict));
    assert!(queue.claim().unwrap().is_none());
    assert_eq!(
        submit(&queue, DELIVERY, "pull_request", &webhook_pr()).err(),
        Some(SetupError::Denied)
    );
    let storage = f.host.storage.lock().unwrap();
    let block: (i64, String) = storage
        .connection
        .query_row(
            "SELECT repository_id,reason FROM app_repository_blocks",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(block, (30, "privatized".into()));
}

#[tokio::test]
async fn http_rejects_queries_encodings_and_oversized_streams_without_writing() {
    let f = Fixture::new();
    selected(&f);
    let app = webhook_router(Arc::new(inbox(&f)));
    let (body, signature) = signed(&webhook_pr());
    for (path, encoding, data, expected) in [
        (
            "/v1/github-app/webhook?data=PRIVATE",
            None,
            body.clone(),
            StatusCode::BAD_REQUEST,
        ),
        (
            "/v1/github-app/webhook",
            Some("gzip"),
            body.clone(),
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
        ),
        (
            "/v1/github-app/webhook",
            None,
            vec![b' '; 1024 * 1024 + 1],
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
    ] {
        let mut b = Request::builder()
            .method("POST")
            .uri(path)
            .header("content-type", "application/json")
            .header("x-github-delivery", DELIVERY)
            .header("x-github-event", "pull_request")
            .header("x-hub-signature-256", &signature);
        if let Some(enc) = encoding {
            b = b.header("content-encoding", enc);
        }
        let result = app
            .clone()
            .oneshot(b.body(Body::from(data)).unwrap())
            .await
            .unwrap();
        assert_eq!(result.status(), expected);
        assert!(
            !String::from_utf8_lossy(&result.into_body().collect().await.unwrap().to_bytes())
                .contains("PRIVATE")
        );
    }
    assert_eq!(rows(&f), 0);
}
