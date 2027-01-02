#[path = "csb_mcp/brief.rs"]
mod brief;
#[path = "csb_mcp/report.rs"]
mod report;
#[path = "csb_mcp/stdio.rs"]
mod stdio;

use flowdiff::{
    Action, AnalysisResult, Cancellation, ComparisonMode, Grant, PathScope, PrincipalId,
    ReviewRequest, ScopeRecord, ScopeVersion, SecurityDomain, analyze_review, local_repository_id,
    resolve_to_exact_sha, select_local_review_root,
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeSet, env, io, path::PathBuf, process::ExitCode, sync::mpsc, thread,
    time::Duration,
};

const USAGE: &str = "Usage: csb-mcp --repo <absolute trusted Git root> --cache-dir <absolute private cache directory> [--reports-dir <absolute private report directory>]";
const MCP_VERSION: &str = "0.2.0-dev";

fn incomplete(result: &AnalysisResult) -> bool {
    flowdiff::csb_site::incomplete(result) || !result.canonical.outcome().starts_with("SUCCESS_")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Commits {
    base: String,
    head: String,
}

struct Reviewer {
    request: ReviewRequest,
    reports: Option<PathBuf>,
}

impl Reviewer {
    fn new(
        repository: PathBuf,
        cache_dir: PathBuf,
        reports: Option<PathBuf>,
    ) -> Result<Self, String> {
        if !repository.is_absolute() || !cache_dir.is_absolute() {
            return Err(USAGE.into());
        }
        let repository = select_local_review_root(&repository)?;
        let reports = reports
            .map(|path| report::private_root(&path, &repository))
            .transpose()?;
        // Bind before receiving MCP requests. Filesystem paths are not tool input.
        let principal = PrincipalId::new("local-mcp-user")?;
        let repository_id = local_repository_id(&repository, SecurityDomain::new("local-mcp")?)?;
        let scope = ScopeRecord {
            version: ScopeVersion::local_default(),
            primary_repository: repository_id.clone(),
            primary_paths: PathScope::all(),
            contexts: vec![],
            contracts: BTreeSet::new(),
            export_allowed: false,
            model_destinations: BTreeSet::new(),
        };
        let mut actions = BTreeSet::from([Action::Index, Action::Graph, Action::Source]);
        if reports.is_some() {
            actions.insert(Action::Export);
        }
        let grant = Grant {
            principal: principal.clone(),
            repository: repository_id,
            actions,
            paths: PathScope::all(),
        };
        Ok(Self {
            request: ReviewRequest {
                repository,
                baseline: String::new(),
                proposal: String::new(),
                comparison: ComparisonMode::Exact,
                principal,
                scope,
                current_grants: vec![grant],
                context_manifest: None,
                cache_dir,
            },
            reports,
        })
    }

    fn call(
        &mut self,
        tool: stdio::Tool,
        arguments: &Value,
    ) -> Result<stdio::ToolOutput, &'static str> {
        match tool {
            stdio::Tool::Review => {
                let result = self.analyze(arguments, false)?;
                Ok(stdio::ToolOutput::Brief(brief::Brief::from_review(&result)))
            }
            stdio::Tool::Report => {
                let result = self.analyze(arguments, true)?;
                let root = self
                    .reports
                    .as_ref()
                    .ok_or("Interactive reports are not enabled.")?;
                if report::private_root(root, &self.request.repository)? != *root {
                    return Err("The configured report directory changed; restart the server.");
                }
                report::InteractiveReport::generate(root, &result, &self.request.current_grants)
                    .map(stdio::ToolOutput::Report)
            }
        }
    }

    fn analyze(&mut self, arguments: &Value, export: bool) -> Result<AnalysisResult, &'static str> {
        let Commits { base, head } = Commits::deserialize(arguments)
            .map_err(|_| "Pass only base and head as full 40-character commit IDs.")?;
        let root = select_local_review_root(&self.request.repository)
            .map_err(|_| "The configured repository is no longer accessible.")?;
        if root != self.request.repository {
            return Err("The configured repository root changed; restart the server.");
        }
        let exact = |id: &str| {
            resolve_to_exact_sha(&root, id)
                .map_err(|_| "Both inputs must be exact 40-character commit IDs present in the configured repository.")
        };
        self.request.baseline = exact(&base)?;
        self.request.proposal = exact(&head)?;
        self.request.scope.export_allowed = export;
        if self.request.baseline == self.request.proposal {
            return Err("Base and head must be different commits.");
        }
        let cancellation = Cancellation::default();
        let result = thread::scope(|scope| {
            let (done, wait) = mpsc::channel::<()>();
            let deadline = &cancellation;
            scope.spawn(move || {
                if wait
                    .recv_timeout(Duration::from_secs(45))
                    .is_err_and(|err| err == mpsc::RecvTimeoutError::Timeout)
                {
                    deadline.cancel();
                }
            });
            let result = analyze_review(&self.request, &cancellation);
            let _ = done.send(());
            result
        });
        if cancellation.is_cancelled() {
            return Err("Review exceeded the analysis time budget.");
        }
        result.map_err(
            |_| "Review failed. Check the configured repository and private cache directory.",
        )
    }
}

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let result = match (args.next(), args.next(), args.next(), args.next()) {
        (Some(repo), Some(path), Some(cache), Some(dir))
            if repo == "--repo" && cache == "--cache-dir" =>
        {
            let reports = match (args.next(), args.next(), args.next()) {
                (None, None, None) => Ok(None),
                (Some(flag), Some(path), None) if flag == "--reports-dir" => Ok(Some(path.into())),
                _ => Err(USAGE.to_string()),
            };
            reports
                .and_then(|reports| Reviewer::new(path.into(), dir.into(), reports))
                .and_then(|mut reviewer| {
                    stdio::serve(
                        io::stdin().lock(),
                        io::stdout().lock(),
                        reviewer.reports.is_some(),
                        |tool, args| reviewer.call(tool, args),
                    )
                    .map_err(|err| err.to_string())
                })
        }
        (Some(version), None, None, None) if version == "--version" => {
            println!(
                "csb-mcp {MCP_VERSION} (engine {})",
                env!("CARGO_PKG_VERSION")
            );
            Ok(())
        }
        (Some(help), None, None, None) if help == "--help" || help == "-h" => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("csb-mcp: {error}");
            ExitCode::FAILURE
        }
    }
}
