use super::*;
use crate::marketplace::{MarketplaceAuthority, MarketplaceService};
use serde_json::json;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

const KEY: &[u8] = b"synthetic-marketplace-test-signing-fixture";
const TOKEN: &str = "syntheticMarketplaceSessionNotProduction";
const ID: &str = "abcdefab-0000-4000-8000-000000000001";
const OTHER: &str = "abcdefab-0000-4000-8000-000000000002";
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "marketplace-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Provider {
    effective: i64,
    purchaser: AtomicBool,
    available: AtomicBool,
    revoked: AtomicUsize,
    revoke_works: AtomicBool,
}
impl Provider {
    fn new() -> Self {
        Self {
            effective: now_s().unwrap() * 1000 - 5000,
            purchaser: AtomicBool::new(true),
            available: AtomicBool::new(true),
            revoked: AtomicUsize::new(0),
            revoke_works: AtomicBool::new(true),
        }
    }
    fn observed(&self) -> Account {
        Account {
            id: 12,
            account_type: AccountType::Organization,
            plan: Some(Plan {
                id: 7,
                price_model: "FREE".into(),
                trial: false,
            }),
            effective_at: self.effective,
            active: true,
        }
    }
}
impl MarketplaceAuthority for Provider {
    fn account(&self, id: i64) -> Result<Account> {
        if !self.available.load(Ordering::SeqCst) {
            return Err(MarketplaceError::Unavailable);
        }
        if id != 12 {
            return Err(MarketplaceError::Denied);
        }
        Ok(self.observed())
    }
    fn installation(&self, id: i64) -> Result<Account> {
        if id != 11 {
            return Err(MarketplaceError::Denied);
        }
        Ok(self.observed())
    }
    fn free_plan(&self, id: i64) -> bool {
        id == 7
    }
    fn revoke_oauth_token(&self, tok: &str) -> Result<()> {
        assert_eq!(tok, TOKEN);
        self.revoked.fetch_add(1, Ordering::SeqCst);
        if self.revoke_works.load(Ordering::SeqCst) {
            Ok(())
        } else {
            Err(MarketplaceError::Unavailable)
        }
    }
    fn user_purchases(&self, _: &str) -> Result<Vec<Account>> {
        Ok(if self.purchaser.load(Ordering::SeqCst) {
            vec![self.observed()]
        } else {
            vec![]
        })
    }
}
fn fixture() -> (Temp, Arc<Provider>, MarketplaceService) {
    let dir = Temp::new();
    let p = Arc::new(Provider::new());
    let m =
        MarketplaceService::open(&dir.0.join("accounts.sqlite"), KEY.to_vec(), p.clone()).unwrap();
    (dir, p, m)
}
fn event(action: PurchaseAction, at: i64) -> Event {
    Event {
        action,
        account_id: 12,
        account_type: AccountType::Organization,
        plan: Plan {
            id: 7,
            price_model: String::new(),
            trial: false,
        },
        effective_at: at,
    }
}

#[test]
fn cancelled_before_purchase_and_same_time_onboarding_are_fenced() {
    let (_dir, p, m) = fixture();
    let at = p.effective;
    let cancelled =
        m.db.accept(ID, b"signed-cancel", event(PurchaseAction::Cancelled, at))
            .unwrap();
    assert!(cancelled.state.cancellation_blocked && !cancelled.state.active);
    let late =
        m.db.accept(
            OTHER,
            b"signed-purchase",
            event(PurchaseAction::Purchased, at),
        )
        .unwrap();
    assert!(!late.state.active && late.state.cancellation_blocked);
    assert_eq!(
        m.onboard_installation(TOKEN, 11),
        Err(MarketplaceError::Denied)
    );
    assert_eq!(p.revoked.load(Ordering::SeqCst), 1);
}

#[test]
fn revoked_token_and_exact_same_installation_are_required_for_entitlement() {
    let (_dir, p, m) = fixture();
    assert_eq!(
        m.onboard_installation(TOKEN, 99),
        Err(MarketplaceError::Denied)
    );
    p.purchaser.store(false, Ordering::SeqCst);
    assert_eq!(
        m.onboard_installation(TOKEN, 11),
        Err(MarketplaceError::Denied)
    );
    p.purchaser.store(true, Ordering::SeqCst);
    p.revoke_works.store(false, Ordering::SeqCst);
    assert_eq!(
        m.onboard_installation(TOKEN, 11),
        Err(MarketplaceError::Unavailable)
    );
    assert!(m.db.read(12).is_err());
    p.revoke_works.store(true, Ordering::SeqCst);
    m.onboard_installation(TOKEN, 11).unwrap();
    let current = m.reconcile_account(12).unwrap();
    assert!(current.active && current.installation_id == Some(11));
    assert_eq!(p.revoked.load(Ordering::SeqCst), 4);
    p.available.store(false, Ordering::SeqCst);
    assert_eq!(m.reconcile_account(12), Err(MarketplaceError::Unavailable));
    m.db.accept(ID, b"cancel", event(PurchaseAction::Cancelled, p.effective))
        .unwrap();
    assert!(m.db.reconcile(&current, Some(p.observed())).is_err());
    assert_eq!(m.reconcile_account(12), Err(MarketplaceError::Denied));
}

#[test]
fn delivery_conflict_and_purge_do_not_resurrect_old_subscriptions() {
    let (_dir, p, m) = fixture();
    m.db.accept(ID, b"cancel", event(PurchaseAction::Cancelled, p.effective))
        .unwrap();
    assert!(
        m.db.accept(ID, b"cancel", event(PurchaseAction::Cancelled, p.effective))
            .unwrap()
            .duplicate
    );
    assert_eq!(
        m.db.accept(
            ID,
            b"different",
            event(PurchaseAction::Purchased, p.effective)
        ),
        Err(MarketplaceError::Conflict)
    );
    let old = now_s().unwrap() - RETENTION_S - 1;
    {
        let db = m.db.conn.lock().unwrap();
        db.execute("UPDATE marketplace_accounts SET updated_at=?1", [old])
            .unwrap();
        db.execute("UPDATE marketplace_deliveries SET received_at=?1", [old])
            .unwrap();
    }
    m.maintain(0).unwrap();
    assert!(m.db.read(12).is_err());
    assert_eq!(
        m.db.accept(ID, b"cancel", event(PurchaseAction::Cancelled, old * 1000)),
        Err(MarketplaceError::Denied)
    );
}

#[test]
fn signed_unapproved_plan_and_non_hex_auth_never_touch_state() {
    let (_dir, _, m) = fixture();
    let body=serde_json::to_vec(&json!({"action":"purchased","effective_date":"2026-01-03T00:00:00Z","marketplace_purchase":{"account":{"id":12,"type":"Organization"},"plan":{"id":9},"on_free_trial":false}})).unwrap();
    let k = hmac::Key::new(hmac::HMAC_SHA256, KEY);
    let tag = hmac::sign(&k, &body);
    let sig = format!(
        "sha256={}",
        tag.as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    assert_eq!(
        m.accept(ID, "marketplace_purchase", &sig, &body),
        Err(MarketplaceError::Denied)
    );
    assert_eq!(
        m.accept(
            ID,
            "marketplace_purchase",
            &format!("sha256={}", "é".repeat(32)),
            &body
        ),
        Err(MarketplaceError::Authentication)
    );
    assert!(m.db.read(12).is_err());
}
