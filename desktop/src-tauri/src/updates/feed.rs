use super::*;
use serde::Deserialize;
use std::collections::BTreeMap;
use tauri::Url;

pub(super) const FEED: &str = "https://raw.githubusercontent.com/CAATZ/bimmerstein-tuning-suite/rust-preview/updates/windows.json";
pub(super) const RELEASES: &str = "https://github.com/CAATZ/bimmerstein-tuning-suite/releases";
pub(super) const MAX_FEED: usize = 256 * 1024;

// No URL, command, path or key comes from a WebView or from the signed payload.
pub(super) fn github_url(input: &str) -> Result<Url, String> {
    let url = Url::parse(input).map_err(|_| "Invalid update URL.")?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.fragment().is_some()
        || !matches!(
            url.host_str(),
            Some(
                "raw.githubusercontent.com"
                    | "github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            )
        )
    {
        return Err("The update service returned an unexpected redirect.".into());
    }
    Ok(url)
}

pub(super) fn version(input: &str) -> Result<semver::Version, String> {
    let error = "Unsupported editor update version.";
    let number = semver::Version::parse(input).map_err(|_| error)?;
    if input.len() > 64
        || !number.build.is_empty()
        || !(number.pre.is_empty()
            || number.pre.strip_prefix("beta.").is_some_and(|n| {
                !n.is_empty() && !n.starts_with('0') && n.bytes().all(|c| c.is_ascii_digit())
            }))
    {
        return Err(error.into());
    }
    Ok(number)
}

pub(super) fn parse_keys(pins: &str) -> Vec<Vec<u8>> {
    pins.split(';')
        .filter_map(|pin| BASE64_STANDARD.decode(pin).ok())
        .filter(|key| matches!(key.len(), 384 | 512))
        .collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    payload: String,
    signature: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u8,
    product: String,
    channel: String,
    version: String,
    tag: String,
    notes: String,
    files: BTreeMap<String, Asset>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Asset {
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug)]
pub(super) struct Package {
    pub filename: String,
    pub version: String,
    pub notes: String,
    pub asset: Asset,
}

impl Build {
    pub(super) fn select(&self, raw: &[u8]) -> Result<Option<Package>, String> {
        let invalid = "The editor update manifest is invalid.";
        if raw.len() > MAX_FEED {
            return Err(invalid.into());
        }
        let envelope: Envelope = serde_json::from_slice(raw).map_err(|_| invalid)?;
        let data = BASE64_STANDARD
            .decode(envelope.payload)
            .map_err(|_| invalid)?;
        let signature = BASE64_STANDARD
            .decode(envelope.signature)
            .map_err(|_| invalid)?;
        let digest = Sha256::digest(&data);
        if !self
            .keys
            .iter()
            .any(|key| native::verify(key, &digest, &signature))
        {
            return Err("Editor update signature verification failed.".into());
        }
        let mut manifest: Manifest = serde_json::from_slice(&data).map_err(|_| invalid)?;
        if manifest.schema != 1
            || manifest.product != "CAATZ/bimmerstein-tuning-suite"
            || manifest.channel != "rust-preview"
            || manifest.tag != format!("v{}", manifest.version)
            || manifest.notes.trim().is_empty()
            || manifest.notes.len() > 65536
        {
            return Err(invalid.into());
        }
        if version(&manifest.version)? <= version(self.current)? {
            return Ok(None);
        }
        let suffix = if self.installed { "-Setup.exe" } else { ".zip" };
        let filename = format!(
            "BimmerStein-Tuning-Suite-{}-{}{suffix}",
            manifest.version, self.platform
        );
        let asset = manifest
            .files
            .remove(&filename)
            .ok_or("This release has no matching package. Check the release page.")?;
        if !(1..=256 * 1024 * 1024).contains(&asset.size)
            || asset.sha256.len() != 64
            || !asset
                .sha256
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        {
            return Err(invalid.into());
        }
        Ok(Some(Package {
            version: manifest.version,
            filename,
            notes: manifest.notes,
            asset,
        }))
    }
}
