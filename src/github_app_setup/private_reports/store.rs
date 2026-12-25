use super::super::{Result, SetupError, db, now, secret, valid_secret};
use ring::signature::{ED25519, UnparsedPublicKey};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::{self, OpenOptions},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::Path,
    sync::Mutex,
};

const MAX_VIEWERS: usize = 100;
const MAX_RESOURCES: usize = 32;
const MAX_BODY: usize = 1024 * 1024;
const MAX_ARTIFACTS: i64 = 10_000;
const MAX_TOTAL_BYTES: i64 = 512 * 1024 * 1024;
const MAX_LIFETIME: i64 = 7 * 24 * 60 * 60;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PrivateResource {
    Metadata,
    Detail,
    Chunk { number: u32 },
    Export,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PrivateResourceInput {
    pub resource: PrivateResource,
    pub body: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PrivateReportInput {
    pub schema: String,
    pub app_id: i64,
    pub engine_sha256: String,
    pub baseline: String,
    pub proposal: String,
    pub installation_id: i64,
    pub repository_id: i64,
    pub viewer_ids: Vec<i64>,
    pub expires_at_s: i64,
    pub scope_sha256: String,
    pub resources: Vec<PrivateResourceInput>,
}

pub struct PrivateReportStore {
    app: i64,
    artifact_key: [u8; 32],
    connection: Mutex<Connection>,
}

pub(super) struct Grant {
    pub(super) installation: i64,
    pub(super) repository: i64,
    scope_sha256: String,
    expires_at_s: i64,
}

impl PrivateReportStore {
    pub fn open(root: &Path, app: i64, artifact_key: [u8; 32]) -> Result<Self> {
        if app <= 0 || !root.is_absolute() || root.file_name().is_none() {
            return Err(SetupError::Invalid);
        }
        let parent = root.parent().ok_or(SetupError::Invalid)?;
        let canonical_parent = parent.canonicalize().map_err(|_| SetupError::Unavailable)?;
        let parent_mode = fs::metadata(parent)
            .map_err(|_| SetupError::Unavailable)?
            .mode();
        if canonical_parent != parent || (parent_mode & 0o022 != 0 && parent_mode & 0o1000 == 0) {
            return Err(SetupError::Invalid);
        }
        let root_exists = match fs::symlink_metadata(root) {
            Ok(metadata) => {
                if !metadata.is_dir()
                    || metadata.file_type().is_symlink()
                    || metadata.mode() & 0o777 != 0o700
                {
                    return Err(SetupError::Invalid);
                }
                true
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                fs::DirBuilder::new()
                    .mode(0o700)
                    .create(root)
                    .map_err(|_| SetupError::Unavailable)?;
                false
            }
            Err(_) => return Err(SetupError::Unavailable),
        };
        let db_path = root.join("private-artifacts.sqlite3");
        let db_exists = match fs::symlink_metadata(&db_path) {
            Ok(metadata) => {
                if !metadata.is_file() || metadata.nlink() != 1 || metadata.mode() & 0o777 != 0o600
                {
                    return Err(SetupError::Invalid);
                }
                true
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(_) => return Err(SetupError::Unavailable),
        };
        if root_exists && !db_exists {
            return Err(SetupError::Unavailable);
        }
        if !db_exists {
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&db_path)
                .map_err(|_| SetupError::Unavailable)?;
            file.sync_all().map_err(|_| SetupError::Unavailable)?;
            drop(file);
        }
        let connection = Connection::open_with_flags(
            &db_path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .map_err(db)?;
        connection
            .busy_timeout(std::time::Duration::from_millis(250))
            .map_err(db)?;
        connection
            .execute_batch(
                "PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON; PRAGMA secure_delete=ON;",
            )
            .map_err(db)?;
        if !db_exists {
            connection.execute_batch(
                "BEGIN IMMEDIATE;
                 CREATE TABLE binding (singleton INTEGER PRIMARY KEY CHECK(singleton=1), app_id INTEGER NOT NULL, artifact_key BLOB NOT NULL);
                 CREATE TABLE artifacts (
                   id TEXT PRIMARY KEY CHECK(length(id)=64), app_id INTEGER NOT NULL,
                   installation_id INTEGER NOT NULL, repository_id INTEGER NOT NULL,
                   scope_sha256 TEXT NOT NULL, expires_at_s INTEGER NOT NULL,
                   revoked INTEGER NOT NULL DEFAULT 0 CHECK(revoked IN (0,1)),
                   byte_count INTEGER NOT NULL,
                   receipt_sha256 TEXT NOT NULL UNIQUE
                 );
                 CREATE TABLE viewers (artifact_id TEXT NOT NULL REFERENCES artifacts(id) ON DELETE CASCADE, viewer_id INTEGER NOT NULL,
                   PRIMARY KEY(artifact_id,viewer_id));
                 CREATE TABLE resources (artifact_id TEXT NOT NULL REFERENCES artifacts(id) ON DELETE CASCADE, resource TEXT NOT NULL,
                   body BLOB NOT NULL, body_sha256 TEXT NOT NULL, PRIMARY KEY(artifact_id,resource));
                 PRAGMA user_version=2;"
            ).map_err(db)?;
            connection
                .execute(
                    "INSERT INTO binding VALUES(1,?1,?2)",
                    params![app, artifact_key.as_slice()],
                )
                .map_err(db)?;
            connection.execute_batch("COMMIT;").map_err(db)?;
        } else {
            let version: i64 = connection
                .query_row("PRAGMA user_version", [], |row| row.get(0))
                .map_err(db)?;
            if version != 2 {
                return Err(SetupError::Denied);
            }
            let bound: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM binding WHERE singleton=1 AND app_id=?1 AND artifact_key=?2)",
                params![app, artifact_key.as_slice()], |row| row.get(0),
            ).map_err(db)?;
            if !bound {
                return Err(SetupError::Denied);
            }
            for (table, expected) in [
                ("binding", &["singleton", "app_id", "artifact_key"][..]),
                (
                    "artifacts",
                    &[
                        "id",
                        "app_id",
                        "installation_id",
                        "repository_id",
                        "scope_sha256",
                        "expires_at_s",
                        "revoked",
                        "byte_count",
                        "receipt_sha256",
                    ][..],
                ),
                ("viewers", &["artifact_id", "viewer_id"][..]),
                (
                    "resources",
                    &["artifact_id", "resource", "body", "body_sha256"][..],
                ),
            ] {
                let mut statement = connection
                    .prepare(&format!("PRAGMA table_info({table})"))
                    .map_err(db)?;
                let columns = statement
                    .query_map([], |row| row.get::<_, String>(1))
                    .map_err(db)?
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(db)?;
                if columns
                    .iter()
                    .map(String::as_str)
                    .ne(expected.iter().copied())
                {
                    return Err(SetupError::Unavailable);
                }
            }
        }
        Ok(Self {
            app,
            artifact_key,
            connection: Mutex::new(connection),
        })
    }

    /// Verify a detached Ed25519 signature over the exact input file, before
    /// parsing or writing any report. Signing keys are never accepted here.
    pub fn stage(&self, payload: &[u8], signature: &[u8]) -> Result<String> {
        if payload.len() > 4 * 1024 * 1024 || signature.len() != 64 {
            return Err(SetupError::Invalid);
        }
        UnparsedPublicKey::new(&ED25519, self.artifact_key)
            .verify(payload, signature)
            .map_err(|_| SetupError::Denied)?;
        let input: PrivateReportInput =
            serde_json::from_slice(payload).map_err(|_| SetupError::Invalid)?;
        let at = now()?;
        if input.schema != "csb-private-report-input-v1"
            || input.app_id != self.app
            || !valid_secret(&input.engine_sha256)
            || !valid_oid(&input.baseline)
            || !valid_oid(&input.proposal)
            || input.installation_id <= 0
            || input.repository_id <= 0
            || input.viewer_ids.is_empty()
            || input.viewer_ids.len() > MAX_VIEWERS
            || input.viewer_ids.iter().any(|id| *id <= 0)
            || input
                .viewer_ids
                .iter()
                .copied()
                .collect::<HashSet<_>>()
                .len()
                != input.viewer_ids.len()
            || input.expires_at_s <= at
            || input.expires_at_s > at.saturating_add(MAX_LIFETIME)
            || !valid_secret(&input.scope_sha256)
            || input.resources.is_empty()
            || input.resources.len() > MAX_RESOURCES
        {
            return Err(SetupError::Invalid);
        }

        let mut resources = Vec::with_capacity(input.resources.len());
        let mut seen = HashSet::with_capacity(input.resources.len());
        let mut bytes = 0usize;
        for item in input.resources {
            let key = serde_json::to_string(&item.resource).map_err(|_| SetupError::Invalid)?;
            if !seen.insert(key.clone()) || item.body.is_empty() || item.body.len() > MAX_BODY {
                return Err(SetupError::Invalid);
            }
            match item.resource {
                PrivateResource::Export => {
                    if item.body.len() > 256 * 1024 {
                        return Err(SetupError::Invalid);
                    }
                }
                _ => {
                    serde_json::from_str::<serde_json::Value>(&item.body)
                        .map_err(|_| SetupError::Invalid)?;
                }
            }
            bytes = bytes
                .checked_add(item.body.len())
                .ok_or(SetupError::Capacity)?;
            resources.push((key, item.body.into_bytes()));
        }
        let total = i64::try_from(bytes).map_err(|_| SetupError::Capacity)?;
        let id = secret()?;
        if !valid_secret(&id) {
            return Err(SetupError::Unavailable);
        }
        let mut connection = self
            .connection
            .lock()
            .map_err(|_| SetupError::Unavailable)?;
        let tx = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db)?;
        let binding: i64 = tx
            .query_row("SELECT app_id FROM binding WHERE singleton=1", [], |r| {
                r.get(0)
            })
            .map_err(db)?;
        if binding != self.app {
            return Err(SetupError::Denied);
        }
        tx.execute(
            "DELETE FROM artifacts WHERE app_id=?1 AND expires_at_s<=?2",
            params![self.app, at],
        )
        .map_err(db)?;
        let (count, stored_bytes): (i64, i64) = tx
            .query_row(
                "SELECT count(*), coalesce(sum(byte_count),0) FROM artifacts WHERE app_id=?1",
                [self.app],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(db)?;
        if count >= MAX_ARTIFACTS || stored_bytes.saturating_add(total) > MAX_TOTAL_BYTES {
            return Err(SetupError::Capacity);
        }
        tx.execute("INSERT INTO artifacts(id,app_id,installation_id,repository_id,scope_sha256,expires_at_s,byte_count,receipt_sha256) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![id,self.app,input.installation_id,input.repository_id,input.scope_sha256,input.expires_at_s,total,crate::csb_site::sha256(payload)]).map_err(db)?;
        for viewer in input.viewer_ids {
            tx.execute(
                "INSERT INTO viewers(artifact_id,viewer_id) VALUES(?1,?2)",
                params![id, viewer],
            )
            .map_err(db)?;
        }
        for (resource, body) in resources {
            tx.execute(
                "INSERT INTO resources(artifact_id,resource,body,body_sha256) VALUES(?1,?2,?3,?4)",
                params![id, resource, body, crate::csb_site::sha256(&body)],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)?;
        Ok(id)
    }

    /// Delete up to one bounded batch; expiry denies reads independently.
    pub fn prune_expired(&self) -> Result<usize> {
        self.prune_at(now()?)
    }

    pub(super) fn prune_at(&self, at: i64) -> Result<usize> {
        self.connection
            .lock()
            .map_err(|_| SetupError::Unavailable)?
            .execute(
                "DELETE FROM artifacts WHERE id IN (
                 SELECT id FROM artifacts WHERE app_id=?1 AND expires_at_s<=?2
                 ORDER BY expires_at_s, id LIMIT 32
             )",
                params![self.app, at],
            )
            .map_err(db)
    }

    pub fn revoke(&self, id: &str) -> Result<()> {
        if !valid_secret(id) {
            return Err(SetupError::Invalid);
        }
        let mut connection = self
            .connection
            .lock()
            .map_err(|_| SetupError::Unavailable)?;
        let tx = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db)?;
        let changed = tx
            .execute(
                "UPDATE artifacts SET revoked=1, byte_count=0 WHERE app_id=?1 AND id=?2",
                params![self.app, id],
            )
            .map_err(db)?;
        if changed == 0 {
            return Err(SetupError::Denied);
        }
        tx.execute("DELETE FROM resources WHERE artifact_id=?1", [id])
            .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub(super) fn grant(
        &self,
        id: &str,
        viewer: i64,
        resource: PrivateResource,
        at: i64,
    ) -> Result<Grant> {
        if !valid_secret(id) || viewer <= 0 || at < 0 {
            return Err(SetupError::Invalid);
        }
        let connection = self
            .connection
            .lock()
            .map_err(|_| SetupError::Unavailable)?;
        let row = connection.query_row(
            "SELECT a.installation_id,a.repository_id,a.scope_sha256,a.expires_at_s FROM artifacts a
             JOIN viewers v ON v.artifact_id=a.id WHERE a.app_id=?1 AND a.id=?2 AND v.viewer_id=?3 AND a.revoked=0 AND a.expires_at_s>?4
             AND EXISTS(SELECT 1 FROM resources r WHERE r.artifact_id=a.id AND r.resource=?5)",
            params![self.app,id,viewer,at,serde_json::to_string(&resource).map_err(|_| SetupError::Invalid)?],
            |r| Ok(Grant { installation:r.get(0)?, repository:r.get(1)?, scope_sha256:r.get(2)?, expires_at_s:r.get(3)? }),
        ).optional().map_err(db)?.ok_or(SetupError::Denied)?;
        if !valid_secret(&row.scope_sha256) {
            return Err(SetupError::Unavailable);
        }
        Ok(row)
    }

    pub(super) fn read(
        &self,
        id: &str,
        viewer: i64,
        resource: PrivateResource,
        grant: &Grant,
        at: i64,
    ) -> Result<Vec<u8>> {
        if !valid_secret(id) || viewer <= 0 || at < 0 {
            return Err(SetupError::Invalid);
        }
        let key = serde_json::to_string(&resource).map_err(|_| SetupError::Invalid)?;
        let connection = self
            .connection
            .lock()
            .map_err(|_| SetupError::Unavailable)?;
        let at = at.max(now()?);
        let (body, expected): (Vec<u8>, String) = connection
            .query_row(
                "SELECT r.body,r.body_sha256 FROM artifacts a JOIN resources r ON r.artifact_id=a.id
             WHERE a.app_id=?1 AND a.id=?2 AND a.revoked=0 AND a.expires_at_s>?3
             AND EXISTS(SELECT 1 FROM viewers WHERE artifact_id=a.id AND viewer_id=?4)
             AND r.resource=?5 AND a.installation_id=?6 AND a.repository_id=?7
             AND a.scope_sha256=?8 AND a.expires_at_s=?9 AND length(r.body)<=?10",
                params![
                    self.app,
                    id,
                    at,
                    viewer,
                    key,
                    grant.installation,
                    grant.repository,
                    grant.scope_sha256,
                    grant.expires_at_s,
                    MAX_BODY as i64
                ],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db)?
            .ok_or(SetupError::Denied)?;
        if grant.expires_at_s <= now()? || crate::csb_site::sha256(&body) != expected {
            return Err(SetupError::Denied);
        }
        Ok(body)
    }
}

fn valid_oid(value: &str) -> bool {
    valid_secret(value)
        || (value.len() == 40
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}
