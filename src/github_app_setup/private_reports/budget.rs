use super::*;

// Reserve worst-case GitHub operations before contact. These private limits
// never alter the public App's budgets. No retries, refunds or paid fallback.
const GLOBAL_LIMIT: i64 = 1000;
const INSTALLATION_LIMIT: i64 = 400;
const LOGIN_LIMIT: i64 = 100;
const GLOBAL: i64 = -1;

pub(super) fn initialize(storage: &Storage, app: i64) -> Result<()> {
    let c = &storage.connection;
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS private_viewer_app(app INTEGER NOT NULL CHECK(app>0), singleton INTEGER PRIMARY KEY CHECK(singleton=1));
         CREATE TABLE IF NOT EXISTS private_viewer_budget(scope INTEGER PRIMARY KEY, day INTEGER NOT NULL, used INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS private_viewer_login_attempt(day INTEGER NOT NULL, source TEXT NOT NULL, exchange INTEGER NOT NULL, used INTEGER NOT NULL, PRIMARY KEY(source,exchange));",
    ).map_err(db)?;
    c.execute(
        "INSERT OR IGNORE INTO private_viewer_app VALUES(?1,1)",
        [app],
    )
    .map_err(db)?;
    let bound: i64 = c
        .query_row(
            "SELECT app FROM private_viewer_app WHERE singleton=1",
            [],
            |row| row.get(0),
        )
        .map_err(db)?;
    if bound != app {
        return Err(SetupError::Denied);
    }
    Ok(())
}

// The dedicated ingress must overwrite the source header with its direct
// peer address. Aggregate IPv6 by /64 and bound storage before allocating a
// requester row. This limit grants no authority to the reported address.
pub(super) fn reserve_attempt(
    storage: &Mutex<Storage>,
    source: std::net::IpAddr,
    exchange: bool,
    at: i64,
) -> Result<()> {
    let day = at / 86400;
    let source = match source {
        std::net::IpAddr::V4(ip) => ip.to_string(),
        std::net::IpAddr::V6(ip) => ip
            .to_ipv4_mapped()
            .map_or_else(|| (u128::from(ip) >> 64).to_string(), |ip| ip.to_string()),
    };
    let key = digest(&format!("{day}:{source}"));
    let mut storage = storage.lock().map_err(|_| SetupError::Unavailable)?;
    let tx = storage
        .connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db)?;
    let (last, total): (Option<i64>, i64) = tx.query_row(
        "SELECT max(day),coalesce(sum(CASE WHEN day=?1 THEN used ELSE 0 END),0) FROM private_viewer_login_attempt",
        [day], |row| Ok((row.get(0)?, row.get(1)?))).map_err(db)?;
    if last.is_some_and(|last| last > day) || total >= 1024 {
        return Err(SetupError::Capacity);
    }
    tx.execute(
        "DELETE FROM private_viewer_login_attempt WHERE day<?1",
        [day],
    )
    .map_err(db)?;
    let affected = tx
        .execute(
            "INSERT INTO private_viewer_login_attempt VALUES(?1,?2,?3,1)
         ON CONFLICT(source,exchange) DO UPDATE SET used=used+1 WHERE used<?4",
            params![day, key, exchange, if exchange { 4 } else { 8 }],
        )
        .map_err(db)?;
    if affected != 1 {
        return Err(SetupError::Capacity);
    }
    tx.commit().map_err(db)
}

pub(super) fn reserve(
    storage: &Mutex<Storage>,
    installation: i64,
    tickets: usize,
    at: i64,
) -> Result<()> {
    let mut storage = storage.lock().map_err(|_| SetupError::Unavailable)?;
    let tx = storage
        .connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db)?;
    let day = at / 86400;
    let latest: Option<i64> = tx
        .query_row(
            "SELECT day FROM private_viewer_budget WHERE scope=?1",
            [GLOBAL],
            |row| row.get(0),
        )
        .optional()
        .map_err(db)?;
    if latest.is_some_and(|latest| latest > day) {
        return Err(SetupError::Unavailable);
    }
    tx.execute("DELETE FROM private_viewer_budget WHERE day<?1", [day])
        .map_err(db)?;
    let limit = if installation == 0 {
        LOGIN_LIMIT
    } else {
        INSTALLATION_LIMIT
    };
    for (scope, limit) in [(GLOBAL, GLOBAL_LIMIT), (installation, limit)] {
        let used: i64 = tx
            .query_row(
                "SELECT used FROM private_viewer_budget WHERE scope=?1",
                [scope],
                |row| row.get(0),
            )
            .optional()
            .map_err(db)?
            .unwrap_or(0);
        let next = used + tickets as i64;
        if next > limit {
            return Err(SetupError::Capacity);
        }
        tx.execute("INSERT INTO private_viewer_budget VALUES(?1,?2,?3) ON CONFLICT(scope) DO UPDATE SET used=excluded.used", params![scope, day, next]).map_err(db)?;
    }
    tx.commit().map_err(db)
}
