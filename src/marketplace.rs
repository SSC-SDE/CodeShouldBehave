//! Separate, fail-closed GitHub Marketplace receiver and reconciliation core.
mod github;
mod http;
mod onboarding;
mod store;
mod types;

pub use github::{GitHubMarketplace, GitHubMarketplaceConfig};
pub use http::{MarketplaceRouterConfig, marketplace_router};
pub use onboarding::{MarketplaceBrowserConfig, marketplace_onboarding_router};
use types::Event;
pub use types::{Account, AccountType, MarketplaceError, MarketplaceState, Plan, Receipt};

use std::sync::Arc;
use store::MarketplaceDb;

const MAX_BODY: usize = 1024 * 1024;

/// Live implementation must authenticate against GitHub and fail closed on
/// unavailable or inconsistent observations. Does not grant repository access.
pub trait MarketplaceAuthority: Send + Sync + 'static {
    fn account(&self, id: i64) -> Result<Account, MarketplaceError>;
    fn installation(&self, id: i64) -> Result<Account, MarketplaceError>;
    fn free_plan(&self, plan_id: i64) -> bool;
    fn revoke_oauth_token(&self, transient_token: &str) -> Result<(), MarketplaceError>;
    fn user_purchases(&self, transient_token: &str) -> Result<Vec<Account>, MarketplaceError>;
}

pub struct MarketplaceService {
    db: MarketplaceDb,
    secret: Vec<u8>,
    authority: Arc<dyn MarketplaceAuthority>,
}
impl MarketplaceService {
    pub fn open(
        path: &std::path::Path,
        secret: Vec<u8>,
        authority: Arc<dyn MarketplaceAuthority>,
    ) -> Result<Self, MarketplaceError> {
        if !(32..=1024).contains(&secret.len()) {
            return Err(MarketplaceError::Invalid);
        }
        Ok(Self {
            db: MarketplaceDb::open(path)?,
            secret,
            authority,
        })
    }

    fn verify(&self, delivery: &str, signature: &str, body: &[u8]) -> Result<(), MarketplaceError> {
        if body.len() > MAX_BODY || !store::valid_delivery(delivery) {
            return Err(MarketplaceError::Invalid);
        }
        store::verify(&self.secret, body, signature)
    }

    pub fn accept(
        &self,
        delivery: &str,
        event_name: &str,
        signature: &str,
        body: &[u8],
    ) -> Result<Receipt, MarketplaceError> {
        if event_name != "marketplace_purchase" {
            return Err(MarketplaceError::Invalid);
        }
        self.verify(delivery, signature, body)?;
        let event = Event::parse(body)?;
        if !self.authority.free_plan(event.plan.id) {
            return Err(MarketplaceError::Denied);
        }
        self.db.accept(&delivery.to_ascii_lowercase(), body, event)
    }

    fn accept_ping(
        &self,
        delivery: &str,
        signature: &str,
        body: &[u8],
    ) -> Result<(), MarketplaceError> {
        self.verify(delivery, signature, body)?;
        let payload: serde_json::Value =
            serde_json::from_slice(body).map_err(|_| MarketplaceError::Invalid)?;
        if payload["zen"].as_str().is_none() || payload.get("marketplace_purchase").is_some() {
            return Err(MarketplaceError::Invalid);
        }
        Ok(())
    }

    /// One-shot setup credential. Always attempt to revoke it before provisioning,
    /// including failed subscription/installation lookups. Never store a user token.
    pub fn onboard_installation(
        &self,
        transient_token: &str,
        installation_id: i64,
    ) -> Result<(), MarketplaceError> {
        if !(16..=1024).contains(&transient_token.len()) || installation_id <= 0 {
            return Err(MarketplaceError::Invalid);
        }
        let readback = (|| {
            let installation = self.authority.installation(installation_id)?;
            if !installation.active {
                return Err(MarketplaceError::Denied);
            }
            let purchases = self.authority.user_purchases(transient_token)?;
            let mut matches = purchases
                .into_iter()
                .filter(|a| a.id == installation.id && a.account_type == installation.account_type);
            let selected = matches.next().ok_or(MarketplaceError::Denied)?;
            if matches.next().is_some() {
                return Err(MarketplaceError::Denied);
            }
            let fresh = self.authority.account(installation.id)?;
            if fresh.id != installation.id
                || fresh.account_type != installation.account_type
                || !fresh.active
                || fresh.plan != selected.plan
                || !self.allowed_plan(&fresh)
            {
                return Err(MarketplaceError::Denied);
            }
            Ok(fresh)
        })();
        self.authority.revoke_oauth_token(transient_token)?;
        self.db.complete_onboarding(readback?, installation_id)
    }

    /// A positive response always uses current provider evidence and the exact
    /// stored binding. Webhook receipts are never an entitlement API.
    pub fn reconcile_account(&self, account_id: i64) -> Result<MarketplaceState, MarketplaceError> {
        let previous = self.db.read(account_id)?;
        if !previous.active {
            return Err(MarketplaceError::Denied);
        }
        let installation = previous.installation_id.ok_or(MarketplaceError::Denied)?;
        let probe = (|| {
            let current = self.authority.installation(installation)?;
            if !current.active
                || current.id != account_id
                || current.account_type != previous.account_type
            {
                return Err(MarketplaceError::Denied);
            }
            let fresh = self.authority.account(account_id)?;
            if fresh.id != account_id
                || fresh.account_type != previous.account_type
                || !fresh.active
                || !self.allowed_plan(&fresh)
            {
                return Err(MarketplaceError::Denied);
            }
            Ok(fresh)
        })();
        match probe {
            Ok(value) => self.db.reconcile(&previous, Some(value)),
            Err(MarketplaceError::Denied) => self.db.reconcile(&previous, None),
            Err(err) => Err(err),
        }
    }

    /// Finite maintenance pass for missed deliveries. A provider outage does
    /// not synthesize a cancellation or provide a positive entitlement result.
    pub fn maintain(&self, after: i64) -> Result<i64, MarketplaceError> {
        self.db.prune_expired()?;
        let batch = self.db.batch(after)?;
        for &id in &batch {
            let _ = self.reconcile_account(id);
        }
        Ok(batch.last().copied().unwrap_or(0))
    }

    fn allowed_plan(&self, account: &Account) -> bool {
        account
            .plan
            .as_ref()
            .is_some_and(|p| p.price_model == "FREE" && !p.trial && self.authority.free_plan(p.id))
    }
}
