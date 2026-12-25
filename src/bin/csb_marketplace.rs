#[cfg(unix)]
use flowdiff::marketplace::{
    GitHubMarketplace, GitHubMarketplaceConfig, MarketplaceBrowserConfig, MarketplaceRouterConfig,
    MarketplaceService, marketplace_onboarding_router, marketplace_router,
};
#[cfg(unix)]
use std::{collections::BTreeMap, io::Read, net::SocketAddr, path::Path, sync::Arc};

#[cfg(unix)]
fn private_file(path: &Path, limit: u64) -> Result<Vec<u8>, ()> {
    let meta = std::fs::symlink_metadata(path).map_err(|_| ())?;
    if !meta.is_file() || meta.len() > limit {
        return Err(());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o077 != 0 {
            return Err(());
        }
    }
    let file = std::fs::File::open(path).map_err(|_| ())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let after = file.metadata().map_err(|_| ())?;
        if meta.dev() != after.dev() || meta.ino() != after.ino() {
            return Err(());
        }
    }
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ())?;
    if bytes.is_empty() || bytes.len() as u64 > limit {
        return Err(());
    }
    Ok(bytes)
}
#[cfg(unix)]
fn options() -> Result<BTreeMap<String, String>, ()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() % 2 != 0 {
        return Err(());
    };
    let mut out = BTreeMap::new();
    for pair in args.chunks(2) {
        if !matches!(
            pair[0].as_str(),
            "--listen"
                | "--state"
                | "--app-id"
                | "--client-id"
                | "--private-key-file"
                | "--client-secret-file"
                | "--webhook-secret-file"
                | "--free-plan-ids"
                | "--onboard-origin"
                | "--native-setup-origin"
        ) || out.insert(pair[0].clone(), pair[1].clone()).is_some()
        {
            return Err(());
        }
    }
    let required = [
        "--listen",
        "--state",
        "--app-id",
        "--client-id",
        "--private-key-file",
        "--client-secret-file",
        "--webhook-secret-file",
        "--free-plan-ids",
    ];
    if required.iter().any(|k| !out.contains_key(*k))
        || out.contains_key("--onboard-origin") != out.contains_key("--native-setup-origin")
    {
        return Err(());
    }
    Ok(out)
}
#[cfg(unix)]
#[tokio::main]
async fn main() {
    if run().await.is_err() {
        eprintln!("csb-marketplace: configuration or service failure");
        std::process::exit(2)
    }
}
#[cfg(unix)]
async fn run() -> Result<(), ()> {
    let o = options()?;
    let address: SocketAddr = o.get("--listen").ok_or(())?.parse().map_err(|_| ())?;
    if address.port() == 0 || !address.ip().is_loopback() {
        return Err(());
    }
    let app_id: i64 = o.get("--app-id").ok_or(())?.parse().map_err(|_| ())?;
    if app_id <= 0 {
        return Err(());
    }
    let free_plan_ids = o
        .get("--free-plan-ids")
        .ok_or(())?
        .split(',')
        .map(|v| v.parse::<i64>().map_err(|_| ()))
        .collect::<Result<Vec<_>, _>>()?;
    if free_plan_ids.is_empty()
        || free_plan_ids.len() > 100
        || free_plan_ids.iter().any(|v| *v <= 0)
    {
        return Err(());
    }
    let client_id = o.get("--client-id").ok_or(())?.clone();
    let key = private_file(Path::new(o.get("--private-key-file").ok_or(())?), 16384)?;
    let secret = String::from_utf8(private_file(
        Path::new(o.get("--client-secret-file").ok_or(())?),
        1024,
    )?)
    .map_err(|_| ())?
    .trim()
    .to_owned();
    let webhook = String::from_utf8(private_file(
        Path::new(o.get("--webhook-secret-file").ok_or(())?),
        1024,
    )?)
    .map_err(|_| ())?
    .trim()
    .to_owned();
    let state = Path::new(o.get("--state").ok_or(())?);
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    if !state.is_absolute()
        || state.file_name().is_none()
        || state
            .parent()
            .ok_or(())?
            .canonicalize()
            .map_err(|_| ())?
            .as_path()
            != state.parent().ok_or(())?
    {
        return Err(());
    }
    match std::fs::symlink_metadata(state) {
        Ok(m) if m.is_dir() && m.permissions().mode() & 0o777 == 0o700 => (),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => std::fs::DirBuilder::new()
            .mode(0o700)
            .create(state)
            .map_err(|_| ())?,
        _ => return Err(()),
    }
    let db_path = state.join("marketplace.sqlite");
    let authority = Arc::new(
        GitHubMarketplace::new(GitHubMarketplaceConfig {
            app_id,
            client_id: client_id.clone(),
            private_key_pem: key,
            client_secret: secret.clone(),
            free_plan_ids,
        })
        .map_err(|_| ())?,
    );
    let service = Arc::new(
        MarketplaceService::open(&db_path, webhook.into_bytes(), authority).map_err(|_| ())?,
    );
    let mut app = marketplace_router(MarketplaceRouterConfig {
        service: service.clone(),
    });
    if let (Some(origin), Some(native_origin)) =
        (o.get("--onboard-origin"), o.get("--native-setup-origin"))
    {
        let browser = MarketplaceBrowserConfig::new(
            service.clone(),
            app_id,
            client_id,
            secret,
            origin.clone(),
            native_origin.clone(),
        )
        .map_err(|_| ())?;
        app = app.merge(marketplace_onboarding_router(browser));
    }
    let maintenance = service.clone();
    tokio::spawn(async move {
        let mut timer = tokio::time::interval(std::time::Duration::from_secs(15 * 60));
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut cursor = 0;
        loop {
            timer.tick().await;
            let maintenance = maintenance.clone();
            match tokio::task::spawn_blocking(move || maintenance.maintain(cursor)).await {
                Ok(Ok(next)) => cursor = next,
                _ => eprintln!("Marketplace maintenance deferred; no entitlement inferred"),
            }
        }
    });
    let listener = tokio::net::TcpListener::bind(address)
        .await
        .map_err(|_| ())?;
    axum::serve(listener, app).await.map_err(|_| ())
}
#[cfg(not(unix))]
fn main() {
    eprintln!("csb-marketplace is supported on Unix only");
    std::process::exit(2)
}
