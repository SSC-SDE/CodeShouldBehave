use super::{AnalysisResult, MANIFEST_SCHEMA, SITE_SCHEMA, encode, incomplete, sha256};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const MANIFEST_LIMIT: u64 = 4 << 20;
const PUBLIC_LIMIT: u64 = 64 << 20;
const LOCAL_LIMIT: u64 = 1024 << 20;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestEntry {
    pub path: String,
    pub sha256: String,
    pub bytes: usize,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SiteManifest {
    pub content_sha256: String,
    pub files: Vec<ManifestEntry>,
    pub incomplete: bool,
}

pub(super) struct Writer<'a> {
    root: &'a Path,
    entries: Vec<ManifestEntry>,
    remaining: u64,
}

fn write_new(path: &Path, data: &[u8]) -> Result<(), String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(path)
        .and_then(|mut file| file.write_all(data))
        .map_err(|error| format!("Cannot create {}: {error}", path.display()))
}

impl<'a> Writer<'a> {
    pub(super) fn new(root: &'a Path) -> Self {
        Self {
            root,
            entries: Vec::new(),
            remaining: LOCAL_LIMIT,
        }
    }

    pub(super) fn add(&mut self, path: &str, data: &[u8]) -> Result<(), String> {
        let bytes = data.len() as u64;
        self.remaining = self
            .remaining
            .checked_sub(bytes)
            .ok_or("Local site exceeds 1 GiB")?;
        write_new(&self.root.join(path), data)?;
        self.entries.push(ManifestEntry {
            path: path.into(),
            bytes: data.len(),
            sha256: sha256(data),
        });
        Ok(())
    }

    pub(super) fn finish(
        mut self,
        result: &AnalysisResult,
        content_sha256: String,
    ) -> Result<SiteManifest, String> {
        self.entries.sort_by(|a, b| a.path.cmp(&b.path));
        let incomplete = incomplete(result);
        let manifest = json!({
            "schema": MANIFEST_SCHEMA,
            "generated_by": {"name": "csb", "version": env!("CARGO_PKG_VERSION")},
            "content_sha256": content_sha256,
            "baseline": result.baseline.as_str(),
            "selected_baseline": result.selected_baseline.as_str(),
            "proposal": result.proposal.as_str(),
            "incomplete": incomplete,
            "files": self.entries,
        });
        // Commit marker last: partial output is never a servable review.
        write_new(&self.root.join("manifest.json"), &encode(&manifest)?)?;
        Ok(SiteManifest {
            content_sha256,
            files: self.entries,
            incomplete,
        })
    }
}

fn read(root: &Path, name: &str, limit: u64) -> Result<Vec<u8>, String> {
    if name.len() > 512
        || name.contains(['\\', ':', '%', '?', '#'])
        || name.chars().any(char::is_control)
    {
        return Err("Unsafe site path".into());
    }
    let mut path = root.to_path_buf();
    for part in name.split('/') {
        if matches!(part, "" | "." | "..") || part.eq_ignore_ascii_case(".git") {
            return Err("Unsafe site path".into());
        }
        path.push(part);
        if path.is_symlink() {
            return Err("Linked site member refused".into());
        }
    }
    let meta = fs::symlink_metadata(&path).map_err(|_| format!("Missing artifact {name}"))?;
    if !meta.is_file() || meta.len() > limit {
        return Err(format!("Size or type mismatch for {name}"));
    }
    let mut data = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(limit + 1).read_to_end(&mut data))
        .map_err(|_| format!("Cannot read {name}"))?;
    if data.len() as u64 > limit {
        return Err(format!("Oversize artifact {name}"));
    }
    Ok(data)
}

fn checked(root: &Path, entry: &ManifestEntry) -> Result<Vec<u8>, String> {
    let bytes = read(root, &entry.path, entry.bytes as u64)?;
    if bytes.len() != entry.bytes || sha256(&bytes) != entry.sha256 {
        return Err(format!("Content hash or size mismatch for {}", entry.path));
    }
    Ok(bytes)
}

fn document(data: &[u8]) -> Result<Value, String> {
    serde_json::from_slice(data).map_err(|_| "Invalid site JSON".into())
}

fn local(root: &Path, data: &[u8]) -> Result<SiteManifest, String> {
    let manifest = document(data)?;
    if manifest["schema"] != MANIFEST_SCHEMA {
        return Err("Unsupported local manifest".into());
    }
    let bytes = read(root, "index.json", MANIFEST_LIMIT)?;
    if manifest["content_sha256"] != sha256(&bytes) {
        return Err("index.json does not match manifest content_sha256".into());
    }
    let index = document(&bytes)?;
    if index["schema"] != SITE_SCHEMA
        || ["selected_baseline", "baseline", "proposal"]
            .iter()
            .any(|key| !index[key].is_string() || index[key] != manifest[key])
    {
        return Err("Invalid local index or comparison pins".into());
    }
    let site: SiteManifest =
        serde_json::from_value(manifest).map_err(|_| "Invalid local inventory")?;
    let mut required = std::collections::BTreeSet::from_iter(
        [
            "index.html",
            "index.json",
            "review.md",
            "summary.md",
            "review.json",
        ]
        .map(String::from),
    );
    for (key, path) in [
        ("design", "design.md"),
        ("artifact", "artifact.json"),
        ("canonical", "canonical.json"),
    ] {
        if let Some(route) = index["routes"].get(key) {
            if route != path {
                return Err("Invalid local route".into());
            }
            required.insert(path.into());
        }
    }
    let files = index["files"].as_array().ok_or("Missing local files")?;
    let paths = files
        .iter()
        .map(|f| f["path"].as_str().ok_or("Invalid file path"))
        .collect::<Result<Vec<_>, _>>()?;
    for name in super::source_paths(paths.into_iter()) {
        required.insert(format!("sources/{name}"));
    }
    let mut remaining = LOCAL_LIMIT;
    for entry in &site.files {
        if !required.remove(&entry.path) {
            return Err("Unexpected or duplicate local artifact".into());
        }
        remaining = remaining
            .checked_sub(entry.bytes as u64)
            .ok_or("Local site exceeds 1 GiB")?;
        if entry.path == "index.json" {
            if entry.bytes != bytes.len() || entry.sha256 != site.content_sha256 {
                return Err("Invalid index entry".into());
            }
        } else {
            checked(root, entry)?;
        }
    }
    if !required.is_empty() {
        return Err("Incomplete local manifest".into());
    }
    Ok(site)
}

pub fn verify(directory: &Path) -> Result<SiteManifest, String> {
    if directory.is_symlink() {
        return Err("Linked review directory refused".into());
    }
    local(
        directory,
        &read(directory, "manifest.json", MANIFEST_LIMIT)?,
    )
}

pub(crate) struct Inventory {
    root: PathBuf,
    entries: BTreeMap<String, ManifestEntry>,
}

impl Inventory {
    pub(crate) fn load(directory: &Path, receipt: Option<&str>) -> Result<Self, String> {
        if directory.is_symlink() || !directory.is_dir() {
            return Err("Select a real site directory".into());
        }
        let root = directory
            .canonicalize()
            .map_err(|_| "Cannot open site root")?;
        let name = if receipt.is_some() {
            "site-manifest.json"
        } else {
            "manifest.json"
        };
        if !root.join(name).is_file() {
            return Err("No review manifest; run `csb review` first or supply a public --site-sha256 receipt".into());
        }
        let data = read(&root, name, MANIFEST_LIMIT)?;
        let digest = sha256(&data);
        let files = if let Some(expected) = receipt {
            if expected != digest {
                return Err("Public site receipt mismatch".into());
            }
            let mut site = document(&data)?;
            if site["schema_version"] != "csb-public-site-v1" {
                return Err("Not an assembled public site".into());
            }
            let files: Vec<ManifestEntry> = serde_json::from_value(site["files"].take())
                .map_err(|_| "Invalid public inventory")?;
            let mut remaining = PUBLIC_LIMIT - data.len() as u64;
            let mut previous = "";
            if files.len() > 20_000 {
                return Err("Public inventory cap exceeded".into());
            }
            for entry in &files {
                if entry.path.as_str() <= previous || entry.path == name {
                    return Err("Invalid public inventory order".into());
                }
                previous = &entry.path;
                remaining = remaining
                    .checked_sub(entry.bytes as u64)
                    .ok_or("Public site exceeds 64 MiB")?;
                checked(&root, entry)?;
            }
            files
        } else {
            local(&root, &data)?.files
        };
        let mut entries = files
            .into_iter()
            .map(|e| (e.path.clone(), e))
            .collect::<BTreeMap<_, _>>();
        if !entries.contains_key("index.html")
            || !entries.contains_key("index.json")
            || (receipt.is_some() && !entries.contains_key("workspace/index.html"))
        {
            return Err("Missing site entry point".into());
        }
        entries.insert(
            name.into(),
            ManifestEntry {
                path: name.into(),
                sha256: digest,
                bytes: data.len(),
            },
        );
        Ok(Self { root, entries })
    }

    pub(crate) fn member(&self, name: &str) -> Option<Vec<u8>> {
        checked(&self.root, self.entries.get(name)?).ok()
    }
}
