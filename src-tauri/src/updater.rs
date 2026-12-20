//! Release notifications for the Personal fork. No remote code or download URL
//! is accepted by the application. The user installs from the release page.
use serde::{Deserialize, Serialize};
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/yingjinghuang/Voconly/releases/latest";

fn get_current_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildInfo {
    pub version: String,
    pub channel: String,
    pub commit: String,
}

/// Return enough build identity to distinguish a public release from a CI/dev
/// installer. GitHub Actions exposes GITHUB_SHA at compile time; local builds
/// intentionally fall back to "local".
#[tauri::command]
pub fn get_build_info() -> BuildInfo {
    let commit = option_env!("VOCONLY_SOURCE_REV")
        .or(option_env!("GITHUB_SHA"))
        .map(|value| value.chars().take(7).collect::<String>())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "local".to_string());

    let channel = if option_env!("CODEX_RELEASE_BUILD") == Some("true") {
        "release"
    } else if option_env!("GITHUB_SHA").is_some() {
        "ci"
    } else {
        "dev"
    };

    BuildInfo {
        version: get_current_version(),
        channel: channel.to_string(),
        commit,
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: u64,
}

fn version_parts(value: &str) -> Option<[u32; 3]> {
    let mut parts = value.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next()?;
        if !part.bytes().all(|c| c.is_ascii_digit()) || (part.starts_with('0') && part.len() > 1) {
            return None;
        }
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

fn installer(version: &str, mac: bool) -> String {
    if mac {
        format!("Voconly_{version}_aarch64.dmg")
    } else {
        format!("Voconly_{version}_x64-setup.exe")
    }
}

fn available_version(release: Release, current: &str) -> Result<Option<String>, String> {
    for_platform(release, current, cfg!(target_os = "macos"))
}

fn for_platform(release: Release, current: &str, mac: bool) -> Result<Option<String>, String> {
    if release.draft || release.prerelease {
        return Err("Not a stable release".into());
    }
    let version = release
        .tag_name
        .strip_prefix("codex-v")
        .ok_or("Wrong channel")?;
    let remote = version_parts(version).ok_or("Invalid release version")?;
    if remote <= version_parts(current).ok_or("Invalid build version")? {
        return Ok(None);
    }
    let name = installer(version, mac);
    if mac && !release.assets.iter().any(|a| a.name == name) {
        // A Windows-only release is not an update to this Mac.
        return Ok(None);
    }
    if !release
        .assets
        .iter()
        .any(|a| a.name == name && a.state == "uploaded" && a.size > 0)
    {
        return Err("Installer unavailable".into());
    }
    Ok(Some(version.to_owned()))
}

#[tauri::command]
pub async fn check_for_updates() -> Result<Option<String>, String> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(8))
        .user_agent(concat!("Voconly/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| "Update client unavailable")?;
    let response = client
        .get(LATEST)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "Release check failed")?;
    if !response.status().is_success() {
        return Err(format!("Release check HTTP {}", response.status().as_u16()));
    }
    let release = response
        .json::<Release>()
        .await
        .map_err(|_| "Invalid release information")?;
    available_version(release, &get_current_version())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Release {
        let mut release: Release = serde_json::from_str(
            r#"{
            "tag_name":"codex-v0.6.12", "draft":false, "prerelease":false,
            "assets":[{"name":"Voconly_0.6.12_x64-setup.exe","size":1000,"state":"uploaded"}]
        }"#,
        )
        .unwrap();
        release.assets[0].name = installer("0.6.12", cfg!(target_os = "macos"));
        release
    }

    #[test]
    fn mac_requires_a_matching_uploaded_dmg() {
        let mut r = fixture();
        r.assets[0].name = "Voconly_0.6.12_x64-setup.exe".into();
        assert_eq!(for_platform(r, "0.6.11", true).unwrap(), None);
        let mut r = fixture();
        r.assets[0].name = "Voconly_0.6.12_aarch64.dmg".into();
        assert_eq!(
            for_platform(r, "0.6.11", true).unwrap().as_deref(),
            Some("0.6.12")
        );
        let mut r = fixture();
        r.assets[0].name = "Voconly_0.6.12_aarch64.dmg".into();
        r.assets[0].size = 0;
        assert!(for_platform(r, "0.6.11", true).is_err());
    }

    #[test]
    fn compares_numeric_versions_and_never_downgrades() {
        assert_eq!(
            available_version(fixture(), "0.6.9").unwrap().as_deref(),
            Some("0.6.12")
        );
        for current in ["0.6.12", "0.6.120", "0.7.0", "1.0.0"] {
            assert_eq!(available_version(fixture(), current).unwrap(), None);
        }
    }

    #[test]
    fn rejects_other_channels_and_incomplete_uploads() {
        for tag in [
            "v0.6.12",
            "codex-v0.6.12-beta",
            "codex-v0.06.12",
            "codex-v0.6",
            "codex-v0.6.12/x",
        ] {
            let mut r = fixture();
            r.tag_name = tag.to_owned();
            assert!(available_version(r, "0.6.11").is_err());
        }
        for change in 0..6 {
            let mut r = fixture();
            match change {
                0 => r.draft = true,
                1 => r.prerelease = true,
                2 => r.assets[0].size = 0,
                3 => r.assets[0].state = "new".into(),
                4 => r.assets[0].name = "Voconly_0.6.11_x64-setup.exe".into(),
                _ => r.assets.clear(),
            }
            let result = available_version(r, "0.6.11");
            if cfg!(target_os = "macos") && change >= 4 {
                assert_eq!(result.unwrap(), None);
            } else {
                assert!(result.is_err());
            }
        }
    }
}
