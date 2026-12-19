use aws_lc_rs::{digest, signature};
use serde_json::Value;
use std::time::Duration;
use ureq::Agent;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAX: usize = 32 * 1024 * 1024;
const ASSET: &str = "JuLing-IME-Setup.exe";
const LATEST: &str = "https://api.github.com/repos/kay5124/JuLing-IME/releases/latest";

pub struct Package {
    pub tag: String,
    pub data: Vec<u8>,
    pub signature: Vec<u8>,
}

fn version(input: &str) -> Option<[u32; 3]> {
    let mut parts = input.split('.');
    let mut result = [0; 3];
    for n in &mut result {
        let part = parts.next()?;
        *n = part.parse().ok()?;
        if n.to_string() != part {
            return None;
        }
    }
    parts.next().is_none().then_some(result)
}

pub fn newer(tag: &str, current: &str) -> bool {
    matches!((tag.strip_prefix('v').and_then(version), version(current)),
        (Some(a), Some(b)) if a > b)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn decode(input: &str, n: usize) -> Option<Vec<u8>> {
    if input.len() != n * 2 || !input.is_ascii() {
        return None;
    }
    (0..n)
        .map(|i| u8::from_str_radix(&input[i * 2..i * 2 + 2], 16).ok())
        .collect()
}

fn hash(bytes: &[u8]) -> String {
    hex(digest::digest(&digest::SHA256, bytes).as_ref())
}

impl Package {
    pub fn verify(tag: String, data: Vec<u8>, signature: Vec<u8>) -> Option<Self> {
        version(tag.strip_prefix('v')?)?;
        if data.len() > MAX || !data.starts_with(b"MZ") {
            return None;
        }
        let key = decode(include_str!("../public-key.hex").trim(), 65)?;
        let message = format!("{tag} {ASSET} {}", hash(&data));
        signature::UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_FIXED, key)
            .verify(message.as_bytes(), &signature)
            .ok()?;
        Some(Self {
            tag,
            data,
            signature,
        })
    }
}

fn allowed_redirect(url: &str) -> bool {
    url.starts_with("https://release-assets.githubusercontent.com/")
        || url.starts_with("https://objects.githubusercontent.com/")
}

fn fetch(agent: &Agent, url: &str, limit: usize) -> Option<Vec<u8>> {
    let mut response = agent.get(url).call().ok()?;
    if response.status().is_redirection() {
        let location = response.headers().get("location")?.to_str().ok()?;
        if !allowed_redirect(location) {
            return None;
        }
        response = agent.get(location).call().ok()?;
    }
    if response.status() != 200 {
        return None;
    }
    response
        .body_mut()
        .with_config()
        .limit(limit as u64)
        .read_to_vec()
        .ok()
}

fn asset<'a>(release: &'a Value, name: &str) -> Option<&'a Value> {
    let mut matches = release["assets"]
        .as_array()?
        .iter()
        .filter(|a| a["name"] == name);
    let first = matches.next()?;
    (matches.next().is_none() && first["state"] == "uploaded").then_some(first)
}

fn metadata(release: &Value) -> Option<(usize, &str)> {
    if release["draft"] != false || release["prerelease"] != false {
        return None;
    }
    let exe = asset(release, ASSET)?;
    let size = usize::try_from(exe["size"].as_u64()?).ok()?;
    let digest = exe["digest"].as_str()?.strip_prefix("sha256:")?;
    decode(digest, 32)?;
    if !(2..=MAX).contains(&size) || asset(release, &format!("{ASSET}.sig"))?["size"] != 64 {
        return None;
    }
    Some((size, digest))
}

pub fn download(check_current: bool) -> Option<Option<Package>> {
    let agent: Agent = Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .user_agent("JuLing-IME-Updater")
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(180)))
        .build()
        .into();
    let release: Value = serde_json::from_slice(&fetch(&agent, LATEST, 1024 * 1024)?).ok()?;
    let tag = release["tag_name"].as_str()?;
    version(tag.strip_prefix('v')?)?;
    let (size, expected) = metadata(&release)?;
    if !newer(tag, VERSION) && !(check_current && tag == format!("v{VERSION}")) {
        return Some(None);
    }
    let url = format!("https://github.com/kay5124/JuLing-IME/releases/download/{tag}/{ASSET}");
    let sig = fetch(&agent, &format!("{url}.sig"), 64)?;
    let data = fetch(&agent, &url, size)?;
    if data.len() != size || hash(&data) != expected {
        return None;
    }
    Package::verify(tag.to_owned(), data, sig).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn release_requires_exact_assets_bounded_size_and_digest() {
        let mut r = json!({"draft": false, "prerelease": false, "assets": [
            {"name": ASSET, "state":"uploaded", "size": 123, "digest":format!("sha256:{}", "00".repeat(32))},
            {"name":format!("{ASSET}.sig"), "state":"uploaded", "size":64}
        ]});
        assert_eq!(metadata(&r).unwrap().0, 123);
        for (key, value) in [
            ("size", json!(MAX + 1)),
            ("digest", json!("")),
            ("name", json!("other.exe")),
        ] {
            let mut bad = r.clone();
            bad["assets"][0][key] = value;
            assert!(metadata(&bad).is_none());
        }
        r["prerelease"] = json!(true);
        assert!(metadata(&r).is_none());
    }

    #[test]
    fn rejects_forged_package_and_external_redirects() {
        assert!(Package::verify("v1.0.0".into(), b"MZ".to_vec(), vec![0; 64]).is_none());
        assert!(allowed_redirect(
            "https://release-assets.githubusercontent.com/file"
        ));
        assert!(!allowed_redirect(
            "http://objects.githubusercontent.com/file"
        ));
        assert!(!allowed_redirect(
            "https://objects.githubusercontent.com.example.org/file"
        ));
    }
}
