use super::brief::behaviour_signal;
use flowdiff::{AnalysisResult, Grant, csb_site};
use serde::Serialize;
use std::{
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub(super) fn private_root(path: &Path, repository: &Path) -> Result<PathBuf, &'static str> {
    const ERROR: &str = "--reports-dir must be an existing private directory at an absolute path outside the repository.";
    if !path.is_absolute() {
        return Err(ERROR);
    }
    let metadata = fs::symlink_metadata(path).map_err(|_| ERROR)?;
    if !metadata.is_dir() {
        return Err(ERROR);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(ERROR);
        }
    }
    let root = path.canonicalize().map_err(|_| ERROR)?;
    if root.starts_with(repository) || root.to_str().is_none() {
        return Err(ERROR);
    }
    Ok(root)
}

#[derive(Serialize)]
pub(super) struct InteractiveReport {
    html_path: String,
    html_url: Option<String>,
    entry_fragment: String,
    base: String,
    head: String,
    outcome: &'static str,
    incomplete: bool,
}

// Preserve the original filesystem path separately for clients that block file links.
fn file_url(path: &str, fragment: &str) -> Option<String> {
    if !path.starts_with('/') {
        return None;
    }
    let mut url = String::from("file://");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'.' | b'_' | b'~') {
            url.push(char::from(byte));
        } else {
            let _ = write!(url, "%{byte:02X}");
        }
    }
    url.push('#');
    url.push_str(fragment);
    Some(url)
}

impl InteractiveReport {
    pub(super) fn generate(
        root: &Path,
        result: &AnalysisResult,
        grants: &[Grant],
    ) -> Result<Self, &'static str> {
        const ERROR: &str =
            "Could not write an interactive report to the configured private directory.";
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| ERROR)?
            .as_nanos();
        let dir = root.join(format!("review-{}-{stamp}", std::process::id()));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir).map_err(|_| ERROR)?;
        let (manifest, _) = csb_site::emit(&dir, result, grants).map_err(|_| {
            let _ = fs::remove_dir_all(&dir);
            ERROR
        })?;
        let outcome = result.canonical.outcome();
        let html_path = dir.join("index.html").display().to_string();
        let entry_fragment = behaviour_signal(result).map_or_else(
            || "change".into(),
            |(finding, _, _)| format!("finding-{}", finding.id),
        );
        let html_url = file_url(&html_path, &entry_fragment);
        Ok(Self {
            html_path,
            html_url,
            entry_fragment,
            base: result.baseline.as_str().into(),
            head: result.proposal.as_str().into(),
            outcome,
            incomplete: manifest.incomplete || !outcome.starts_with("SUCCESS_"),
        })
    }

    pub(super) fn text(&self) -> String {
        let coverage = if self.incomplete {
            "Analysis incomplete; inspect the coverage warnings."
        } else {
            "Static analysis only; runtime behaviour is not verified."
        };
        let entry = self.html_url.as_deref().unwrap_or(&self.html_path);
        format!(
            "Open this local Architectural Storyboard in your browser:\n{entry}\n{coverage}\nThe report may contain source code; keep the report directory private."
        )
    }
}
