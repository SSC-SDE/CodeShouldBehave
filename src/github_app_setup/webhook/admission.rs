//! Project authenticated deliveries to one operator-pinned public repository.
//! Unknown JSON fields are ignored, not materialized or copied to the inbox.
use super::{Result, SetupError};
use serde::Deserialize;

#[derive(Clone, Copy)]
pub struct PublicWebhookScope {
    pub(super) installation: i64,
    pub(super) repository: i64,
}
impl PublicWebhookScope {
    pub fn new(installation: i64, repository: i64) -> Result<Self> {
        if installation <= 0 || repository <= 0 {
            return Err(SetupError::Invalid);
        }
        Ok(Self {
            installation,
            repository,
        })
    }
}

#[derive(Deserialize)]
struct Identity {
    id: i64,
    app_id: Option<i64>,
}
#[derive(Deserialize)]
struct Repository<'a> {
    id: i64,
    private: Option<bool>,
    visibility: Option<&'a str>,
}
impl Repository<'_> {
    fn public(&self, id: i64) -> bool {
        self.id == id
            && self.private == Some(false)
            && self.visibility.is_none_or(|v| v == "public")
    }
}
#[derive(Deserialize)]
struct Side<'a> {
    #[serde(borrow)]
    repo: Option<Repository<'a>>,
}
#[derive(Deserialize)]
struct PullRequest<'a> {
    number: i64,
    #[serde(borrow)]
    base: Side<'a>,
    #[serde(borrow)]
    head: Side<'a>,
}
#[derive(Deserialize)]
struct CheckRun {
    id: i64,
    app: Identity,
}
#[derive(Deserialize)]
struct Payload<'a> {
    action: Option<&'a str>,
    installation: Option<Identity>,
    #[serde(borrow)]
    repository: Option<Repository<'a>>,
    number: Option<i64>,
    #[serde(borrow)]
    pull_request: Option<PullRequest<'a>>,
    check_run: Option<CheckRun>,
    repositories_removed: Option<Vec<Identity>>,
}

#[derive(serde::Serialize)]
pub(super) struct Notification<'a> {
    pub event: &'a str,
    pub action: &'a str,
    pub pr: Option<i64>,
    pub check: Option<i64>,
}
impl Notification<'_> {
    pub fn installation_block(&self) -> bool {
        self.event == "installation"
    }
    pub fn repository_block(&self) -> bool {
        matches!(self.event, "installation_repositories" | "repository")
    }
}

pub(super) fn project<'a>(
    event: &'a str,
    body: &'a [u8],
    app_id: i64,
    scope: PublicWebhookScope,
) -> Result<Option<Notification<'a>>> {
    let p: Payload<'_> = serde_json::from_slice(body).map_err(|_| SetupError::Invalid)?;
    if event == "ping" {
        return if p.installation.is_none() && p.repository.is_none() && p.action.is_none() {
            Ok(None)
        } else {
            Err(SetupError::Denied)
        };
    }
    let installation = p.installation.ok_or(SetupError::Denied)?;
    if installation.id != scope.installation || installation.app_id.is_some_and(|id| id != app_id) {
        return Err(SetupError::Denied);
    }
    let action = p.action.ok_or(SetupError::Invalid)?;
    let mut n = Notification {
        event,
        action,
        pr: None,
        check: None,
    };
    match event {
        "pull_request" => {
            let pr = p.pull_request.ok_or(SetupError::Invalid)?;
            let number = p
                .number
                .filter(|v| *v > 0 && *v == pr.number)
                .ok_or(SetupError::Invalid)?;
            if ![p.repository, pr.base.repo, pr.head.repo]
                .into_iter()
                .all(|repo| repo.is_some_and(|r| r.public(scope.repository)))
            {
                return Err(SetupError::Denied);
            }
            if !matches!(
                action,
                "opened"
                    | "reopened"
                    | "synchronize"
                    | "edited"
                    | "closed"
                    | "ready_for_review"
                    | "converted_to_draft"
            ) {
                return Ok(None);
            }
            n.pr = Some(number);
        }
        "check_run" => {
            let check = p.check_run.ok_or(SetupError::Invalid)?;
            if check.app.id != app_id
                || check.id <= 0
                || !p.repository.is_some_and(|r| r.public(scope.repository))
            {
                return Err(SetupError::Denied);
            }
            if action != "rerequested" {
                return Ok(None);
            }
            n.check = Some(check.id);
        }
        "installation" => {
            if p.repository.is_some()
                || p.pull_request.is_some()
                || p.check_run.is_some()
                || p.repositories_removed.is_some()
            {
                return Err(SetupError::Denied);
            }
            if !matches!(action, "deleted" | "suspend") {
                // Positive installation notifications cannot re-open a sticky block.
                return Ok(None);
            }
        }
        "installation_repositories" => {
            if p.repository.is_some() || p.pull_request.is_some() || p.check_run.is_some() {
                return Err(SetupError::Denied);
            }
            if action != "removed" {
                return Ok(None);
            }
            if !p
                .repositories_removed
                .is_some_and(|rs| rs.len() <= 1000 && rs.iter().any(|r| r.id == scope.repository))
            {
                return Err(SetupError::Denied);
            }
            // A mixed removal list can only fence the pinned ID. No other ID is retained.
        }
        "repository" => {
            let repo = p
                .repository
                .filter(|r| r.id == scope.repository)
                .ok_or(SetupError::Denied)?;
            if !matches!(action, "deleted" | "privatized") {
                return if repo.public(scope.repository) {
                    Ok(None)
                } else {
                    Err(SetupError::Denied)
                };
            }
            // Negative-only transitions may make the known public canary private.
            // No new repository metadata is retained, only a fence on the pinned ID.
        }
        _ => return Err(SetupError::Invalid),
    }
    Ok(Some(n))
}
