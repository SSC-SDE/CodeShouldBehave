//! Minimal read-only HTTP server for a generated review site. It binds to
//! loopback by default and serves only hash-checked inventory members.
//! It is not an authenticated host or a public artifact exporter.

use crate::csb_site::Inventory;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, TcpListener};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const MAX_REQUEST_LINE: usize = 8192;
const READ_TIMEOUT: Duration = Duration::from_secs(10);

pub fn serve(directory: &Path, host: &str, port: u16, open: bool) -> Result<(), String> {
    serve_with_receipt(directory, host, port, open, None)
}

pub fn serve_with_receipt(
    directory: &Path,
    host: &str,
    port: u16,
    open: bool,
    receipt: Option<&str>,
) -> Result<(), String> {
    let site = Arc::new(Inventory::load(directory, receipt)?);
    let host = if host.eq_ignore_ascii_case("localhost") {
        IpAddr::from([127, 0, 0, 1])
    } else {
        host.parse::<IpAddr>()
            .map_err(|_| "Use a numeric bind address or localhost")?
    };
    let listener = TcpListener::bind((host, port))
        .map_err(|error| format!("Cannot bind {host}:{port}: {error}"))?;
    let address = listener
        .local_addr()
        .map_err(|error| format!("Cannot read listener address: {error}"))?;
    let url = format!("http://{address}/");
    println!("{url}");
    let _ = std::io::stdout().flush();
    if open {
        open_browser(&url);
    }
    for stream in listener.incoming() {
        match stream {
            Ok(mut stream) => {
                if Arc::strong_count(&site) > 8 {
                    continue;
                }
                let site = Arc::clone(&site);
                std::thread::spawn(move || {
                    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
                    let _ = stream.set_write_timeout(Some(READ_TIMEOUT));
                    if let Ok(input) = stream.try_clone() {
                        handle(input, &mut stream, &site, host);
                    }
                });
            }
            Err(error) => eprintln!("csb: connection failed: {error}"),
        }
    }
    Ok(())
}

fn handle(input: impl Read, stream: &mut impl Write, site: &Inventory, host: IpAddr) {
    let mut reader = BufReader::new(input.take(32 * 1024));
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() || line.len() > MAX_REQUEST_LINE {
        return;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    let head = method == "HEAD";
    if !matches!(method, "GET" | "HEAD") {
        respond(stream, 405, "text/plain", b"Method not allowed\n", false);
        return;
    }
    // Only the selected address or loopback, never an arbitrary DNS origin.
    let mut host_seen = false;
    let mut header = String::new();
    loop {
        header.clear();
        match reader.read_line(&mut header) {
            Ok(0) | Err(_) => return,
            Ok(_) if header == "\r\n" || header == "\n" => break,
            Ok(_) => {}
        }
        let Some((key, value)) = header.split_once(':') else {
            return;
        };
        if key.eq_ignore_ascii_case("Host") {
            let value = value.trim();
            let address = value
                .parse::<std::net::SocketAddr>()
                .map(|s| s.ip())
                .or_else(|_| value.parse::<IpAddr>());
            let local = value == "localhost"
                || value
                    .strip_prefix("localhost:")
                    .is_some_and(|port| port.parse::<u16>().is_ok());
            if host_seen || !(local || address.is_ok_and(|ip| ip.is_loopback() || ip == host)) {
                respond(stream, 400, "text/plain", b"Invalid Host\n", head);
                return;
            }
            host_seen = true;
        }
    }
    if !host_seen {
        return;
    }
    let Some(path) = decode(target.split(['?', '#']).next().unwrap_or("")) else {
        respond(stream, 400, "text/plain", b"Bad request\n", head);
        return;
    };
    let Some(name) = path.strip_prefix('/') else {
        respond(stream, 404, "text/plain", b"Not found\n", head);
        return;
    };
    // Resolve directory indexes only against the checked inventory.
    let index;
    let name = if name.is_empty() {
        "index.html"
    } else if name.ends_with('/') {
        index = format!("{name}index.html");
        &index
    } else {
        name
    };
    if let Some(bytes) = site.member(name) {
        respond(stream, 200, content_type(Path::new(name)), &bytes, head);
    } else {
        respond(stream, 404, "text/plain", b"Not found\n", head);
    }
}

fn respond(stream: &mut impl Write, status: u16, content_type: &str, body: &[u8], head_only: bool) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Error",
    };
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    if !head_only {
        let _ = stream.write_all(body);
    }
    let _ = stream.flush();
}

fn decode(target: &str) -> Option<String> {
    let mut out = Vec::with_capacity(target.len());
    let bytes = target.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' => {
                let high = *bytes.get(index + 1)?;
                let low = *bytes.get(index + 2)?;
                out.push((hex(high)? << 4) | hex(low)?);
                index += 3;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(out)
        .ok()
        .filter(|value| !value.contains('\0'))
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" => "text/html; charset=utf-8",
        "json" => "application/json",
        "md" => "text/markdown; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn open_browser(url: &str) {
    #[cfg(target_os = "macos")]
    let (program, arguments) = ("open", vec![url]);
    #[cfg(target_os = "windows")]
    let (program, arguments) = ("cmd", vec!["/C", "start", "", url]);
    #[cfg(all(unix, not(target_os = "macos")))]
    let (program, arguments) = ("xdg-open", vec![url]);
    let _ = std::process::Command::new(program).args(arguments).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_workspace_requires_receipt_and_rechecks_members() {
        use crate::csb_site::sha256;
        use serde_json::json;
        use std::fs;
        let root = std::env::temp_dir().join(format!("csb-public-preview-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("workspace")).unwrap();
        let files = [
            ("index.html", "landing"),
            ("index.json", "{}"),
            ("workspace/index.html", "workspace"),
        ];
        let entries = files.map(|(path, body)| {
            fs::write(root.join(path), body).unwrap();
            json!({"path":path,"bytes":body.len(),"sha256":sha256(body.as_bytes())})
        });
        let data = json!({"schema_version":"csb-public-site-v1","files":entries,"observed_at":"2026-01-01T00:00:00Z"}).to_string();
        fs::write(root.join("site-manifest.json"), &data).unwrap();
        fs::write(root.join("private.json"), "not public").unwrap();
        assert!(Inventory::load(&root, None).is_err());
        assert!(Inventory::load(&root, Some(&"a".repeat(64))).is_err());
        let site = Inventory::load(&root, Some(&sha256(data.as_bytes()))).unwrap();
        let request = |method: &str, path: &str, host: &str| {
            let mut out = Vec::new();
            let input = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\n\r\n");
            handle(
                input.as_bytes(),
                &mut out,
                &site,
                IpAddr::from([127, 0, 0, 1]),
            );
            String::from_utf8(out).unwrap()
        };
        let get = |path| request("GET", path, "127.0.0.1:8080");
        assert!(get("/").ends_with("landing"));
        let page = get("/workspace/?review=1");
        assert!(page.ends_with("workspace") && !page.contains("Access-Control-Allow-Origin"));
        assert!(get("/workspace").starts_with("HTTP/1.1 404"));
        assert!(request("HEAD", "/index.json", "localhost").ends_with("\r\n\r\n"));
        assert!(request("POST", "/", "localhost").starts_with("HTTP/1.1 405"));
        assert!(request("GET", "/", "other.invalid").starts_with("HTTP/1.1 400"));
        for path in [
            "/private.json",
            "/%2e%2e/index.html",
            "/workspace/../index.html",
        ] {
            assert!(get(path).starts_with("HTTP/1.1 404"));
        }
        fs::write(root.join("index.html"), "changed").unwrap();
        assert!(get("/").starts_with("HTTP/1.1 404"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn decodes_percent_paths_and_rejects_bad_escapes() {
        assert_eq!(decode("/a%20b.json").as_deref(), Some("/a b.json"));
        assert_eq!(decode("/%2e%2e/secret").as_deref(), Some("/../secret"));
        assert_eq!(decode("/bad%2"), None);
        assert_eq!(decode("/bad%zz"), None);
    }

    #[test]
    fn content_types_cover_review_artifacts() {
        assert_eq!(
            content_type(Path::new("index.html")),
            "text/html; charset=utf-8"
        );
        assert_eq!(content_type(Path::new("index.json")), "application/json");
        assert_eq!(
            content_type(Path::new("a.unknown")),
            "application/octet-stream"
        );
    }
}
