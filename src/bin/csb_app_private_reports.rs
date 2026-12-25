//! Separate local operator surface. Never starts a worker or App dispatcher.

#[cfg(unix)]
fn main() {
    unix::main();
}

#[cfg(not(unix))]
fn main() {
    eprintln!("The hosted private viewer requires Unix file permissions and a Unix host.");
    std::process::exit(1);
}

#[cfg(unix)]
mod unix {
    use flowdiff::github_app_setup::{
        GitHubWebProvider, SetupConfig,
        private_reports::{PrivateReportHost, PrivateReportStore, private_report_router},
    };
    use std::{
        collections::BTreeMap, fs::File, io::Read, net::SocketAddr, os::unix::fs::MetadataExt,
        path::Path, sync::Arc,
    };

    fn arguments() -> Result<(String, BTreeMap<String, String>), ()> {
        let mut args = std::env::args().skip(1);
        let command = args.next().ok_or(())?;
        let allowed: &[&str] = match command.as_str() {
            "serve" => &[
                "--listen",
                "--state",
                "--app-id",
                "--client-id",
                "--origin",
                "--client-secret-file",
                "--artifact-key-file",
            ],
            "stage" => &[
                "--state",
                "--app-id",
                "--input",
                "--signature-file",
                "--artifact-key-file",
            ],
            "revoke" => &["--state", "--app-id", "--report", "--artifact-key-file"],
            "prune-expired" => &["--state", "--app-id", "--artifact-key-file"],
            _ => return Err(()),
        };
        let mut options = BTreeMap::new();
        while let Some(name) = args.next() {
            if !allowed.contains(&name.as_str())
                || options.insert(name, args.next().ok_or(())?).is_some()
            {
                return Err(());
            }
        }
        if options.len() != allowed.len() {
            return Err(());
        }
        Ok((command, options))
    }

    fn private_input(path: &Path, maximum: u64) -> Result<Vec<u8>, ()> {
        if !path.is_absolute() {
            return Err(());
        }
        let meta = std::fs::symlink_metadata(path).map_err(|_| ())?;
        if !meta.is_file() || meta.mode() & 0o077 != 0 || meta.nlink() != 1 || meta.len() > maximum
        {
            return Err(());
        }
        let file = File::open(path).map_err(|_| ())?;
        let actual = file.metadata().map_err(|_| ())?;
        if (meta.dev(), meta.ino()) != (actual.dev(), actual.ino()) {
            return Err(());
        }
        let mut data = Vec::new();
        file.take(maximum + 1)
            .read_to_end(&mut data)
            .map_err(|_| ())?;
        if data.len() as u64 > maximum {
            return Err(());
        }
        Ok(data)
    }

    async fn run() -> Result<(), ()> {
        let (command, args) = arguments()?;
        let root = Path::new(&args["--state"]);
        let app = args["--app-id"].parse().map_err(|_| ())?;
        let artifact_key: [u8; 32] = private_input(Path::new(&args["--artifact-key-file"]), 32)?
            .try_into()
            .map_err(|_| ())?;
        match command.as_str() {
            "serve" => {
                let address: SocketAddr = args["--listen"].parse().map_err(|_| ())?;
                if !address.ip().is_loopback() || address.port() == 0 {
                    return Err(());
                }
                let config =
                    SetupConfig::new(app, args["--client-id"].clone(), args["--origin"].clone())
                        .map_err(|_| ())?;
                let secret = private_input(Path::new(&args["--client-secret-file"]), 1024)?;
                let secret = std::str::from_utf8(&secret).map_err(|_| ())?.trim();
                let provider =
                    GitHubWebProvider::new(config.clone(), secret.into()).map_err(|_| ())?;
                let host = PrivateReportHost::open(root, config, provider, artifact_key)
                    .map_err(|_| ())?;
                let listener = tokio::net::TcpListener::bind(address)
                    .await
                    .map_err(|_| ())?;
                eprintln!("Private viewer listening on loopback; no App admission or dispatch");
                axum::serve(listener, private_report_router(Arc::new(host)))
                    .await
                    .map_err(|_| ())
            }
            "stage" => {
                let data = private_input(Path::new(&args["--input"]), 4 * 1024 * 1024)?;
                let signature = private_input(Path::new(&args["--signature-file"]), 64)?;
                let reports = PrivateReportStore::open(root, app, artifact_key).map_err(|_| ())?;
                let report = reports.stage(&data, &signature).map_err(|_| ())?;
                println!("{report}");
                Ok(())
            }
            "revoke" => PrivateReportStore::open(root, app, artifact_key)
                .and_then(|store| store.revoke(&args["--report"]))
                .map_err(|_| ()),
            "prune-expired" => PrivateReportStore::open(root, app, artifact_key)
                .and_then(|store| store.prune_expired())
                .map(|_| ())
                .map_err(|_| ()),
            _ => Err(()),
        }
    }

    #[tokio::main]
    pub async fn main() {
        if run().await.is_err() {
            eprintln!(
                "Private report operation denied or unavailable. Check command, state, permissions and bounds."
            );
            eprintln!(
                "  serve --state DIR --app-id ID --listen LOOPBACK:PORT --origin HTTPS_ORIGIN --client-id ID --client-secret-file FILE --artifact-key-file KEY"
            );
            eprintln!(
                "  stage --state DIR --app-id ID --input FILE --signature-file SIG --artifact-key-file KEY"
            );
            eprintln!(
                "  revoke --state DIR --app-id ID --report REPORT_ID --artifact-key-file KEY"
            );
            eprintln!("  prune-expired --state DIR --app-id ID --artifact-key-file KEY");
            std::process::exit(1);
        }
    }
}
