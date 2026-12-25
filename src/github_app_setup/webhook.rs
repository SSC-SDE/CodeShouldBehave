//! Authenticated, bounded notification inbox. A delivery never grants analysis access.
use super::*;
use std::sync::Arc;
use tokio::sync::Semaphore;
mod admission;
mod ingress;
pub use admission::PublicWebhookScope;
pub use ingress::webhook_router;

const MAX_BODY: usize = 1024 * 1024;
pub struct AppWebhookInbox {
    storage: Mutex<Storage>,
    app_id: i64,
    secret: Vec<u8>,
    scope: PublicWebhookScope,
    ingress: Arc<Semaphore>,
}
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct WebhookReceipt {
    pub duplicate: bool,
    pub activation: &'static str,
}
#[derive(Debug)]
pub struct WebhookNotification {
    pub delivery_id: String,
    pub installation_id: i64,
    pub repository_id: Option<i64>,
    pub pr_number: Option<i64>,
    pub check_id: Option<i64>,
    pub event: String,
    pub action: String,
    pub lease_id: String,
}
impl AppWebhookInbox {
    pub fn new(
        storage: Storage,
        app_id: i64,
        secret: Vec<u8>,
        scope: PublicWebhookScope,
    ) -> Result<Self> {
        if app_id <= 0 || secret.len() < 32 || secret.len() > 1024 {
            return Err(SetupError::Invalid);
        }
        Ok(Self {
            storage: Mutex::new(storage),
            app_id,
            secret,
            scope,
            ingress: Arc::new(Semaphore::new(4)),
        })
    }
    pub fn accept(
        &self,
        delivery: &str,
        event: &str,
        signature: &str,
        body: &[u8],
    ) -> Result<WebhookReceipt> {
        if body.len() > MAX_BODY || !delivery_id(delivery) || !supported_event(event) {
            return Err(SetupError::Invalid);
        }
        crate::provider::verify_signature(&self.secret, body, signature)
            .map_err(|_| SetupError::Authentication)?;
        let Some(notification) = admission::project(event, body, self.app_id, self.scope)? else {
            return Ok(WebhookReceipt {
                duplicate: false,
                activation: "off",
            });
        };
        let PublicWebhookScope {
            installation,
            repository,
        } = self.scope;
        let action = notification.action;
        let withdrawal = notification.installation_block() || notification.repository_block();
        // Fingerprint only the accepted projection, never the source payload, even
        // for signed revocations carrying metadata from the former public repository.
        let body_digest = digest_bytes(
            &serde_json::to_vec(&(installation, repository, &notification))
                .map_err(|_| SetupError::Invalid)?,
        );
        let mut storage = self.storage.lock().map_err(|_| SetupError::Unavailable)?;
        let tx = storage
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db)?;
        let known: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM app_setup_repositories WHERE app_id=?1 AND installation_id=?2 AND repository_id=?3)",
            params![self.app_id, installation, repository], |r| r.get(0),
        ).map_err(db)?;
        if !known {
            return Err(SetupError::Denied);
        }
        let blocked: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM app_installation_blocks WHERE app_id=?1 AND installation_id=?2) OR EXISTS(SELECT 1 FROM app_repository_blocks WHERE app_id=?1 AND installation_id=?2 AND repository_id=?3)",
            params![self.app_id, installation, repository], |r| r.get(0),
        ).map_err(db)?;
        if blocked && !withdrawal {
            return Err(SetupError::Denied);
        }
        let existing: Option<String> = tx
            .query_row(
                "SELECT body_digest FROM app_webhook_inbox WHERE app_id=?1 AND delivery_id=?2",
                params![self.app_id, delivery],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)?;
        if let Some(old) = existing {
            return if old == body_digest {
                Ok(WebhookReceipt {
                    duplicate: true,
                    activation: "off",
                })
            } else {
                Err(SetupError::Conflict)
            };
        }
        let at = now()?;
        if notification.installation_block() {
            tx.execute("INSERT INTO app_installation_blocks VALUES(?1,?2,?3,?4) ON CONFLICT(app_id,installation_id) DO UPDATE SET reason=excluded.reason,changed_at_s=excluded.changed_at_s",params![self.app_id,installation,action,at]).map_err(db)?;
        }
        if notification.repository_block() {
            tx.execute("INSERT INTO app_repository_blocks VALUES(?1,?2,?3,?4,?5) ON CONFLICT(app_id,installation_id,repository_id) DO UPDATE SET reason=excluded.reason,changed_at_s=excluded.changed_at_s",params![self.app_id,installation,repository,action,at]).map_err(db)?;
        }
        if withdrawal {
            tx.execute("UPDATE app_webhook_inbox SET state='blocked',lease_id=NULL,lease_expires_at_s=NULL WHERE app_id=?1 AND installation_id=?2 AND (repository_id=?3 OR ?4) AND state IN ('pending','leased')",params![self.app_id,installation,repository,notification.installation_block()]).map_err(db)?;
            tx.execute("UPDATE app_analysis_jobs SET state='cancelled',lease=NULL,lease_until=NULL WHERE app_id=?1 AND installation_id=?2 AND (repository_id=?3 OR ?4) AND state IN ('pending','leased','staged','published')",params![self.app_id,installation,repository,notification.installation_block()]).map_err(db)?;
        }
        let count: i64 = tx
            .query_row(
                "SELECT count(*) FROM app_webhook_inbox WHERE app_id=?1",
                [self.app_id],
                |r| r.get(0),
            )
            .map_err(db)?;
        if count >= 1000 {
            // Persist safety blocks even when the inbox is full; GitHub may retry the notification.
            tx.commit().map_err(db)?;
            return Err(SetupError::Capacity);
        }
        tx.execute("INSERT INTO app_webhook_inbox(app_id,delivery_id,event,body_digest,installation_id,repository_id,pr_number,check_id,action,received_at_s,state) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",params![self.app_id,delivery,event,body_digest,installation,repository,notification.pr,notification.check,action,at,if withdrawal{"blocked"}else{"pending"}]).map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(WebhookReceipt {
            duplicate: false,
            activation: "off",
        })
    }
    /// Claims metadata for reconciliation only. There is deliberately no analyzer,
    /// provider token, grant mutation or publication operation in this adapter.
    pub fn claim(&self) -> Result<Option<WebhookNotification>> {
        let mut storage = self.storage.lock().map_err(|_| SetupError::Unavailable)?;
        let tx = storage
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db)?;
        let at = now()?;
        tx.execute("UPDATE app_webhook_inbox SET state=CASE WHEN attempt>=5 THEN 'blocked' ELSE 'pending' END,lease_id=NULL,lease_expires_at_s=NULL WHERE app_id=?1 AND state='leased' AND lease_expires_at_s<=?2 AND installation_id=?3 AND repository_id=?4",params![self.app_id,at,self.scope.installation,self.scope.repository]).map_err(db)?;
        type PendingRow = (
            String,
            i64,
            Option<i64>,
            Option<i64>,
            Option<i64>,
            String,
            String,
        );
        let row:Option<PendingRow>=tx.query_row("SELECT delivery_id,installation_id,repository_id,pr_number,check_id,event,action FROM app_webhook_inbox n WHERE app_id=?1 AND state='pending' AND installation_id=?2 AND repository_id=?3 AND NOT EXISTS(SELECT 1 FROM app_installation_blocks b WHERE b.app_id=n.app_id AND b.installation_id=n.installation_id) AND NOT EXISTS(SELECT 1 FROM app_repository_blocks b WHERE b.app_id=n.app_id AND b.installation_id=n.installation_id AND b.repository_id=n.repository_id) ORDER BY attempt,received_at_s,delivery_id LIMIT 1",params![self.app_id,self.scope.installation,self.scope.repository],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?))).optional().map_err(db)?;
        let Some((delivery_id, installation_id, repository_id, pr_number, check_id, event, action)) =
            row
        else {
            tx.commit().map_err(db)?;
            return Ok(None);
        };
        let lease_id = secret()?;
        tx.execute("UPDATE app_webhook_inbox SET state='leased',attempt=attempt+1,lease_id=?3,lease_expires_at_s=?4 WHERE app_id=?1 AND delivery_id=?2",params![self.app_id,delivery_id,lease_id,at+60]).map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(Some(WebhookNotification {
            delivery_id,
            installation_id,
            repository_id,
            pr_number,
            check_id,
            event,
            action,
            lease_id,
        }))
    }
    pub fn finish(&self, notification: &WebhookNotification) -> Result<()> {
        let storage = self.storage.lock().map_err(|_| SetupError::Unavailable)?;
        let changed=storage.connection.execute("UPDATE app_webhook_inbox SET state='processed',lease_id=NULL,lease_expires_at_s=NULL WHERE app_id=?1 AND delivery_id=?2 AND installation_id=?3 AND state='leased' AND lease_id=?4 AND lease_expires_at_s>?5 AND repository_id=?6",params![self.app_id,notification.delivery_id,self.scope.installation,notification.lease_id,now()?,self.scope.repository]).map_err(db)?;
        if changed == 1 {
            Ok(())
        } else {
            Err(SetupError::Conflict)
        }
    }
}
fn digest_bytes(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn supported_event(event: &str) -> bool {
    matches!(
        event,
        "installation"
            | "installation_repositories"
            | "pull_request"
            | "check_run"
            | "repository"
            | "ping"
    )
}
fn delivery_id(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
