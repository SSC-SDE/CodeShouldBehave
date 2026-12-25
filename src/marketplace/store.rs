use super::types::*;
use ring::{digest, hmac};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use std::{
    fs::{self, OpenOptions},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

pub(super) const RETENTION_S: i64 = 29 * 86_400;
type Result<T, E = MarketplaceError> = std::result::Result<T, E>;

pub(super) struct MarketplaceDb {
    conn: Mutex<Connection>,
}
impl MarketplaceDb {
    pub(super) fn open(path: &Path) -> Result<Self> {
        let parent = path.parent().ok_or(MarketplaceError::Invalid)?;
        if !path.is_absolute()
            || parent
                .canonicalize()
                .map_err(|_| MarketplaceError::Database)?
                != parent
        {
            return Err(MarketplaceError::Invalid);
        }
        let mode = fs::metadata(parent)
            .map_err(|_| MarketplaceError::Database)?
            .mode();
        if mode & 0o022 != 0 && mode & 0o1000 == 0 {
            return Err(MarketplaceError::Invalid);
        }
        match fs::symlink_metadata(path) {
            Ok(m) if m.is_file() && m.nlink() == 1 && m.mode() & 0o777 == 0o600 => (),
            Ok(_) => return Err(MarketplaceError::Invalid),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(path)
                    .and_then(|f| f.sync_all())
                    .map_err(|_| MarketplaceError::Database)?;
            }
            Err(_) => return Err(MarketplaceError::Database),
        }
        let conn = sql(Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        ))?;
        sql(conn.busy_timeout(std::time::Duration::from_secs(2)))?;
        sql(conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA secure_delete=ON; PRAGMA trusted_schema=OFF;
            CREATE TABLE IF NOT EXISTS marketplace_accounts(account_id INTEGER PRIMARY KEY, installation_id INTEGER UNIQUE,
                account_type TEXT NOT NULL, plan_id INTEGER NOT NULL, active INTEGER NOT NULL, effective_at INTEGER NOT NULL,
                cancellation_blocked INTEGER NOT NULL, updated_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS marketplace_deliveries(delivery_id TEXT PRIMARY KEY, digest BLOB NOT NULL, received_at INTEGER NOT NULL);
            CREATE INDEX IF NOT EXISTS marketplace_deliveries_received ON marketplace_deliveries(received_at);"))?;
        let out = Self {
            conn: Mutex::new(conn),
        };
        out.prune_expired()?;
        Ok(out)
    }

    pub(super) fn accept(&self, delivery: &str, body: &[u8], event: Event) -> Result<Receipt> {
        let now = now_s()?;
        if event.effective_at < (now - RETENTION_S) * 1000
            || event.effective_at > (now + 300) * 1000
        {
            return Err(MarketplaceError::Denied);
        }
        let fingerprint = digest::digest(&digest::SHA256, body);
        let mut conn = self.conn.lock().map_err(|_| MarketplaceError::Database)?;
        let tx = sql(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let existing: Option<Vec<u8>> = sql(tx
            .query_row(
                "SELECT digest FROM marketplace_deliveries WHERE delivery_id=?1",
                [delivery],
                |r| r.get(0),
            )
            .optional())?;
        if let Some(previous) = existing {
            if previous != fingerprint.as_ref() {
                return Err(MarketplaceError::Conflict);
            }
            return Ok(Receipt {
                duplicate: true,
                state: read(&tx, event.account_id)?.ok_or(MarketplaceError::Denied)?,
            });
        }
        let old = read(&tx, event.account_id)?;
        if old
            .as_ref()
            .is_some_and(|s| s.account_type != event.account_type)
        {
            return Err(MarketplaceError::Denied);
        }
        let full: bool = sql(tx.query_row(
            "SELECT count(*) >= 50000 FROM marketplace_deliveries",
            [],
            |r| r.get(0),
        ))?;
        let cancel = event.action == PurchaseAction::Cancelled;
        if full && !cancel {
            return Err(MarketplaceError::Capacity);
        }
        let mut state = MarketplaceState {
            account_id: event.account_id,
            account_type: event.account_type,
            plan_id: Some(event.plan.id),
            active: false,
            effective_at: event.effective_at,
            cancellation_blocked: cancel,
            provisioned: false,
            installation_id: None,
        };
        if let Some(old) = old {
            if event.effective_at < old.effective_at
                || event.effective_at == old.effective_at && (old.cancellation_blocked || !cancel)
            {
                state = old;
            } else {
                save(&tx, &state, now)?;
            }
        } else {
            let full: bool = sql(tx.query_row(
                "SELECT count(*) >= 10000 FROM marketplace_accounts",
                [],
                |r| r.get(0),
            ))?;
            if full {
                return Err(MarketplaceError::Capacity);
            }
            save(&tx, &state, now)?;
        }
        if !full {
            sql(tx.execute(
                "INSERT INTO marketplace_deliveries VALUES(?1,?2,?3)",
                params![delivery, fingerprint.as_ref(), now],
            ))?;
        }
        sql(tx.commit())?;
        Ok(Receipt {
            duplicate: false,
            state,
        })
    }

    pub(super) fn read(&self, account: i64) -> Result<MarketplaceState> {
        let conn = self.conn.lock().map_err(|_| MarketplaceError::Database)?;
        read(&conn, account)?.ok_or(MarketplaceError::Denied)
    }

    pub(super) fn complete_onboarding(&self, account: Account, installation: i64) -> Result<()> {
        let plan = account.plan.ok_or(MarketplaceError::Denied)?;
        let now = now_s()?;
        if !account.active
            || account.id <= 0
            || installation <= 0
            || plan.id <= 0
            || account.effective_at <= 0
            || account.effective_at > (now + 300) * 1000
        {
            return Err(MarketplaceError::Denied);
        }
        let mut conn = self.conn.lock().map_err(|_| MarketplaceError::Database)?;
        let tx = sql(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if let Some(current) = read(&tx, account.id)? {
            if current.account_type != account.account_type
                || account.effective_at < current.effective_at
                || current.cancellation_blocked && account.effective_at == current.effective_at
            {
                return Err(MarketplaceError::Denied);
            }
        } else if sql(tx.query_row(
            "SELECT count(*) >= 10000 FROM marketplace_accounts",
            [],
            |r| r.get::<_, bool>(0),
        ))? {
            return Err(MarketplaceError::Capacity);
        }
        save(
            &tx,
            &MarketplaceState {
                account_id: account.id,
                account_type: account.account_type,
                plan_id: Some(plan.id),
                active: true,
                effective_at: account.effective_at,
                cancellation_blocked: false,
                provisioned: true,
                installation_id: Some(installation),
            },
            now,
        )?;
        sql(tx.commit())
    }

    pub(super) fn reconcile(
        &self,
        previous: &MarketplaceState,
        fresh: Option<Account>,
    ) -> Result<MarketplaceState> {
        let now = now_s()?;
        let mut conn = self.conn.lock().map_err(|_| MarketplaceError::Database)?;
        let tx = sql(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let mut current = read(&tx, previous.account_id)?.ok_or(MarketplaceError::Denied)?;
        if current != *previous || !current.active || current.installation_id.is_none() {
            return Err(MarketplaceError::Denied);
        }
        if let Some(a) = fresh {
            if a.id != current.account_id
                || a.account_type != current.account_type
                || a.plan.map(|p| p.id) != current.plan_id
                || a.effective_at < current.effective_at
                || a.effective_at > (now + 300) * 1000
                || !a.active
            {
                return Err(MarketplaceError::Denied);
            }
        } else {
            current.active = false;
            current.cancellation_blocked = true;
            current.installation_id = None;
            current.provisioned = false;
            current.effective_at = current.effective_at.max(now * 1000);
            save(&tx, &current, now)?;
        }
        sql(tx.commit())?;
        Ok(current)
    }

    pub(super) fn batch(&self, after: i64) -> Result<Vec<i64>> {
        let conn = self.conn.lock().map_err(|_| MarketplaceError::Database)?;
        let mut query = sql(conn.prepare("SELECT account_id FROM marketplace_accounts WHERE active=1 AND account_id>? ORDER BY account_id LIMIT 8"))?;
        sql(sql(query.query_map([after], |r| r.get(0)))?.collect())
    }

    pub(super) fn prune_expired(&self) -> Result<()> {
        let conn = self.conn.lock().map_err(|_| MarketplaceError::Database)?;
        let cutoff = now_s()? - RETENTION_S;
        sql(conn.execute(
            "DELETE FROM marketplace_accounts WHERE active=0 AND updated_at<?1",
            [cutoff],
        ))?;
        sql(conn.execute(
            "DELETE FROM marketplace_deliveries WHERE received_at<?1",
            [cutoff],
        ))?;
        let busy: i64 = sql(conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0)))?;
        if busy != 0 {
            return Err(MarketplaceError::Unavailable);
        }
        Ok(())
    }
}

fn save(c: &Connection, state: &MarketplaceState, now: i64) -> Result<()> {
    sql(c.execute("INSERT INTO marketplace_accounts VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
        ON CONFLICT(account_id) DO UPDATE SET installation_id=excluded.installation_id, account_type=excluded.account_type,
        plan_id=excluded.plan_id, active=excluded.active, effective_at=excluded.effective_at,
        cancellation_blocked=excluded.cancellation_blocked, updated_at=excluded.updated_at",
        params![state.account_id,state.installation_id,state.account_type.as_str(),state.plan_id,
        state.active,state.effective_at,state.cancellation_blocked,now]))?;
    Ok(())
}
fn read(c: &Connection, id: i64) -> Result<Option<MarketplaceState>> {
    let row = sql(c.query_row("SELECT account_type,plan_id,active,effective_at,cancellation_blocked,installation_id FROM marketplace_accounts WHERE account_id=?1", [id], |r|
        Ok((r.get::<_, String>(0)?,r.get::<_, i64>(1)?,r.get::<_, bool>(2)?,r.get::<_, i64>(3)?,r.get::<_, bool>(4)?,r.get::<_, Option<i64>>(5)?))).optional())?;
    row.map(|(t, p, a, e, b, i)| {
        Ok(MarketplaceState {
            account_id: id,
            account_type: AccountType::from_api(&t)?,
            plan_id: Some(p),
            active: a,
            effective_at: e,
            cancellation_blocked: b,
            provisioned: i.is_some(),
            installation_id: i,
        })
    })
    .transpose()
}
fn sql<T>(result: rusqlite::Result<T>) -> Result<T> {
    result.map_err(|_| MarketplaceError::Database)
}
pub(super) fn now_s() -> Result<i64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .ok_or(MarketplaceError::Unavailable)
}
pub(super) fn verify(secret: &[u8], body: &[u8], value: &str) -> Result<()> {
    let bytes = value.as_bytes();
    if bytes.len() != 71
        || &bytes[..7] != b"sha256="
        || !bytes[7..].iter().all(u8::is_ascii_hexdigit)
    {
        return Err(MarketplaceError::Authentication);
    }
    let nibble = |b: u8| {
        if b.is_ascii_digit() {
            b - b'0'
        } else {
            b.to_ascii_lowercase() - b'a' + 10
        }
    };
    let mut tag = [0u8; 32];
    for (out, chunk) in tag.iter_mut().zip(bytes[7..].chunks_exact(2)) {
        *out = nibble(chunk[0]) << 4 | nibble(chunk[1]);
    }
    hmac::verify(&hmac::Key::new(hmac::HMAC_SHA256, secret), body, &tag)
        .map_err(|_| MarketplaceError::Authentication)
}
pub(super) fn valid_delivery(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

#[cfg(test)]
mod tests;
