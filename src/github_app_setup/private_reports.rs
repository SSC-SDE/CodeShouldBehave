//! Private viewer service. Mounted only by its dedicated host; no worker,
//! publication, setup mutation, or repository admission routes are registered.
use super::*;
use std::{collections::BTreeSet, path::Path, sync::Arc, time::Duration};

mod budget;
mod routes;
mod store;
#[cfg(test)]
mod tests;

pub use routes::private_report_router;
pub use store::{PrivateReportInput, PrivateReportStore, PrivateResource, PrivateResourceInput};

pub(super) const READ_TICKETS: usize = 12;

pub trait PrivateReportProvider: GitHubSetupProvider {
    /// Authenticate the current numeric viewer and exact installation/repo
    /// intersection. No cached positive decisions or administrator requirement.
    fn authorize_private_repository(
        &self,
        credential: &UserCredential,
        installation: i64,
        repository: i64,
    ) -> Result<()>;
}

pub struct PrivateReportHost<P> {
    auth: AppSetupHost<P>,
    reports: PrivateReportStore,
    admission: Arc<tokio::sync::Semaphore>,
    logout_admission: Arc<tokio::sync::Semaphore>,
    pending_login: Mutex<BTreeSet<String>>,
}

impl<P: PrivateReportProvider> PrivateReportHost<P> {
    pub fn open(
        root: &Path,
        config: SetupConfig,
        provider: P,
        artifact_key: [u8; 32],
    ) -> Result<Self> {
        require_app_schema()?;
        let reports = PrivateReportStore::open(root, config.app_id, artifact_key)?;
        let state = root.join("viewer");
        private_directory(&state)?;
        let db_path = state.join("sessions.sqlite");
        private_session_file(&db_path)?;
        let storage =
            Storage::open(&db_path, &state.join("unused")).map_err(|_| SetupError::Unavailable)?;
        storage
            .connection
            .busy_timeout(Duration::from_millis(250))
            .map_err(db)?;
        budget::initialize(&storage, config.app_id)?;
        Ok(Self {
            auth: AppSetupHost::new(storage, provider, config),
            reports,
            admission: Arc::new(tokio::sync::Semaphore::new(4)),
            logout_admission: Arc::new(tokio::sync::Semaphore::new(2)),
            pending_login: Mutex::new(BTreeSet::new()),
        })
    }

    fn login(
        &self,
        state: &str,
        browser: &str,
        code: &str,
        old: Option<&str>,
        source: std::net::IpAddr,
    ) -> Result<LoginComplete> {
        let at = now()?;
        let browser_key = digest(browser);
        {
            let mut pending = self
                .pending_login
                .lock()
                .map_err(|_| SetupError::Unavailable)?;
            if self
                .auth
                .claim_login_state(state, browser, code, at)?
                .is_some()
            {
                return Err(SetupError::Authentication);
            }
            pending.insert(browser_key.clone());
        }
        let credential = budget::reserve_attempt(&self.auth.storage, source, true, at)
            .and_then(|()| budget::reserve(&self.auth.storage, 0, 2, at))
            .and_then(|()| {
                self.auth
                    .provider
                    .exchange_code(code, &self.auth.config.callback_url(), browser)
            });
        let mut pending = self
            .pending_login
            .lock()
            .map_err(|_| SetupError::Unavailable)?;
        if !pending.remove(&browser_key) {
            return Err(SetupError::Authentication);
        }
        let credential = credential?;
        if let Some(old) = old {
            self.auth.logout(old)?;
        }
        // A successful sign-in alone grants no artifact access.
        self.auth.issue_session(credential, None, at)
    }

    fn logout(&self, token: Option<&str>, browser: Option<&str>) -> Result<()> {
        if token.is_none() && browser.is_none() {
            return Err(SetupError::Authentication);
        }
        let mut pending = self
            .pending_login
            .lock()
            .map_err(|_| SetupError::Unavailable)?;
        if let Some(token) = token {
            self.auth.logout(token)?;
        }
        if let Some(browser) = browser {
            let browser_key = digest(browser);
            pending.remove(&browser_key);
            let storage = self
                .auth
                .storage
                .lock()
                .map_err(|_| SetupError::Unavailable)?;
            storage
                .connection
                .execute(
                    "DELETE FROM app_setup_oauth_states WHERE browser_digest=?1",
                    [&browser_key],
                )
                .map_err(db)?;
        }
        Ok(())
    }

    fn read(&self, token: &str, id: &str, resource: PrivateResource) -> Result<Vec<u8>> {
        let at = now()?;
        let session = self.auth.session(token, at)?;
        let viewer = session.credential.user_id;
        let grant = self.reports.grant(id, viewer, resource, at)?;
        budget::reserve(&self.auth.storage, grant.installation, READ_TICKETS, at)?;
        self.auth.provider.authorize_private_repository(
            &session.credential,
            grant.installation,
            grant.repository,
        )?;
        // Fence logout and recheck the durable grant after the network call.
        let sessions = self
            .auth
            .sessions
            .lock()
            .map_err(|_| SetupError::Unavailable)?;
        let current = sessions
            .get(&digest(token))
            .ok_or(SetupError::Authentication)?;
        let at = now()?;
        if current.credential.user_id != viewer || current.expires_at_s <= at {
            return Err(SetupError::Authentication);
        }
        let bytes = self.reports.read(id, viewer, resource, &grant, at)?;
        if current.expires_at_s <= now()? {
            return Err(SetupError::Authentication);
        }
        Ok(bytes)
    }
}

fn private_session_file(path: &Path) -> Result<()> {
    use std::fs::{self, OpenOptions};
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
    {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => return Err(SetupError::Unavailable),
    }
    let metadata = fs::symlink_metadata(path).map_err(|_| SetupError::Unavailable)?;
    if !metadata.is_file() || metadata.nlink() != 1 || metadata.mode() & 0o077 != 0 {
        return Err(SetupError::Invalid);
    }
    Ok(())
}

fn private_directory(path: &Path) -> Result<()> {
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    match builder.create(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => return Err(SetupError::Unavailable),
    }
    let metadata = fs::symlink_metadata(path).map_err(|_| SetupError::Unavailable)?;
    if !metadata.is_dir() {
        return Err(SetupError::Invalid);
    }
    #[cfg(unix)]
    if metadata.permissions().mode() & 0o077 != 0 {
        return Err(SetupError::Invalid);
    }
    Ok(())
}
