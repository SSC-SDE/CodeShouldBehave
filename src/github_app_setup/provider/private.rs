use super::*;
use crate::github_app_setup::private_reports::{PrivateReportProvider, READ_TICKETS};

impl PrivateReportProvider for GitHubWebProvider {
    fn authorize_private_repository(
        &self,
        credential: &UserCredential,
        installation: i64,
        repository: i64,
    ) -> Result<()> {
        if credential.expires_at_s <= now()? || installation <= 0 || repository <= 0 {
            return Err(SetupError::Authentication);
        }
        let _permit = self.permit()?;
        let mut pass = Pass::bounded(self.transport.as_ref(), READ_TICKETS);
        let token = credential.token();
        if id(&pass.get("/user", token)?, "id")? != credential.user_id {
            return Err(SetupError::Authentication);
        }
        let installations = pass.pages("/user/installations", "installations", token, 100)?;
        let selected = installations
            .iter()
            .find(|entry| entry["id"].as_i64() == Some(installation))
            .ok_or(SetupError::Denied)?;
        if id(selected, "app_id")? != self.config.app_id
            || !selected.get("suspended_at").is_some_and(Value::is_null)
            || !["metadata", "contents", "pull_requests"]
                .into_iter()
                .all(|key| {
                    matches!(
                        selected["permissions"][key].as_str(),
                        Some("read" | "write")
                    )
                })
        {
            return Err(SetupError::Denied);
        }
        let repositories = pass.pages(
            &format!("/user/installations/{installation}/repositories"),
            "repositories",
            token,
            MAX_REPOSITORIES,
        )?;
        let selected = repositories
            .iter()
            .find(|entry| entry["id"].as_i64() == Some(repository))
            .ok_or(SetupError::Denied)?;
        if selected["private"].as_bool() != Some(true)
            || selected["visibility"].as_str() != Some("private")
            || selected["archived"].as_bool() != Some(false)
            || selected
                .pointer("/permissions/pull")
                .and_then(Value::as_bool)
                != Some(true)
        {
            return Err(SetupError::Denied);
        }
        if credential.expires_at_s <= now()? {
            return Err(SetupError::Authentication);
        }
        Ok(())
    }
}
