//! Lightweight updater discovery for the rolling native Windows preview.
//!
//! The CI workflow moves the `pc-rust-latest` tag only after publishing both
//! verified EXE assets. The build embeds its source commit as
//! `RUST_BUILD_SHA`, allowing the app to compare exact source revisions.

use anyhow::{bail, Context, Result};
use reqwest::blocking::Client;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
    time::Duration,
};

const MAX_INSTALLER_BYTES: u64 = 500 * 1024 * 1024;

const RELEASE_API: &str =
    "https://api.github.com/repos/pohib/playlist-player/releases/tags/pc-rust-latest";
const TAG_API: &str =
    "https://api.github.com/repos/pohib/playlist-player/git/ref/tags/pc-rust-latest";
const INSTALLER_ASSET: &str = "Playlist Player PC Rust Setup.exe";
const PORTABLE_ASSET: &str = "Playlist Player PC Rust.exe";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateInfo {
    pub current_commit: String,
    pub latest_commit: String,
    pub release_url: String,
    pub release_notes: String,
    pub portable: bool,
    pub installer_url: String,
    pub installer_sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateStatus {
    UpToDate,
    Available(UpdateInfo),
}

fn parse_tag_commit(document: &Value) -> Result<String> {
    let sha = document
        .get("object")
        .and_then(|object| object.get("sha"))
        .and_then(Value::as_str)
        .filter(|sha| sha.len() == 40 && sha.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .context("GitHub returned an invalid native release tag")?;
    Ok(sha.to_ascii_lowercase())
}

fn parse_release(document: &Value, portable: bool) -> Result<(String, String, String, String)> {
    let expected_asset = if portable {
        PORTABLE_ASSET
    } else {
        INSTALLER_ASSET
    };
    let release_url = document
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|url| url.starts_with("https://github.com/pohib/playlist-player/releases/"))
        .context("GitHub returned an invalid native release URL")?
        .to_owned();
    let installer_url = document
        .get("assets")
        .and_then(Value::as_array)
        .and_then(|assets| {
            assets.iter().find_map(|asset| {
                let name = asset.get("name").and_then(Value::as_str)?;
                let url = asset.get("browser_download_url").and_then(Value::as_str)?;
                let digest = asset.get("digest").and_then(Value::as_str)?;
                let expected_asset_url_name = expected_asset.replace(' ', "%20");
                (name == expected_asset
                    && url
                        .starts_with("https://github.com/pohib/playlist-player/releases/download/")
                    && url.rsplit('/').next() == Some(expected_asset_url_name.as_str())
                    && digest.strip_prefix("sha256:").is_some_and(|value| {
                        value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
                    }))
                .then(|| (url.to_owned(), digest[7..].to_ascii_lowercase()))
            })
        })
        .context(
            "The latest native release does not contain a SHA-256 verified Windows installer",
        )?;
    let release_notes = document
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .chars()
        .take(2400)
        .collect::<String>();
    Ok((release_url, release_notes, installer_url.0, installer_url.1))
}

/// Download the installer to a unique temporary file and verify GitHub's
/// release-asset SHA-256 digest before making it executable.
pub fn download_installer(installer_url: &str, expected_sha256: &str) -> Result<PathBuf> {
    download_installer_with_progress(installer_url, expected_sha256, |_, _| {})
}

pub fn download_installer_with_progress(
    installer_url: &str,
    expected_sha256: &str,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<PathBuf> {
    if !installer_url.starts_with("https://github.com/pohib/playlist-player/releases/download/") {
        bail!("installer URL is outside the official repository");
    }
    if expected_sha256.len() != 64 || !expected_sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        bail!("installer SHA-256 digest is malformed");
    }
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(180))
        .user_agent(concat!("PlaylistPlayerNative/", env!("CARGO_PKG_VERSION")))
        .build()
        .context("could not initialize installer download client")?;
    let mut response = client
        .get(installer_url)
        .send()
        .context("could not download the native installer")?
        .error_for_status()
        .context("native installer download failed")?;

    let final_url = response.url();
    let host = final_url.host_str().unwrap_or_default();
    if final_url.scheme() != "https"
        || !matches!(
            host,
            "github.com"
                | "release-assets.githubusercontent.com"
                | "objects.githubusercontent.com"
                | "github-releases.githubusercontent.com"
        )
    {
        bail!("installer download redirected to an untrusted host");
    }
    let expected_bytes = response.content_length();
    if expected_bytes.is_some_and(|length| length > MAX_INSTALLER_BYTES) {
        bail!("installer exceeds the 500 MiB safety limit");
    }

    let id = uuid::Uuid::new_v4();
    let directory = std::env::temp_dir();
    let partial_path = directory.join(format!("playlist-player-update-{id}.part"));
    let installer_path = directory.join(format!("playlist-player-update-{id}.exe"));
    let result = (|| -> Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&partial_path)
            .context("could not create temporary installer file")?;
        let mut hasher = Sha256::new();
        let mut total = 0_u64;
        let mut last_progress = 0_u64;
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let count = response
                .read(&mut buffer)
                .context("installer download was interrupted")?;
            if count == 0 {
                break;
            }
            total += count as u64;
            if total > MAX_INSTALLER_BYTES {
                bail!("installer exceeds the 500 MiB safety limit");
            }
            hasher.update(&buffer[..count]);
            file.write_all(&buffer[..count])
                .context("could not write installer data")?;
            if total.saturating_sub(last_progress) >= 512 * 1024
                || expected_bytes.is_some_and(|expected| total == expected)
            {
                progress(total, expected_bytes);
                last_progress = total;
            }
        }
        file.sync_all()
            .context("could not flush downloaded installer")?;
        let actual = format!("{:x}", hasher.finalize());
        if actual != expected_sha256.to_ascii_lowercase() {
            bail!("installer SHA-256 mismatch; the file was not launched");
        }
        drop(file);
        fs::rename(&partial_path, &installer_path)
            .context("could not finalize verified installer file")?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&partial_path);
        let _ = fs::remove_file(&installer_path);
    }
    result?;
    Ok(installer_path)
}

/// Replace a portable executable only after the current process exits.
/// The helper lives in the temporary directory and never touches user data.
#[cfg(windows)]
pub fn launch_portable_update(downloaded: &std::path::Path) -> Result<()> {
    let target = std::env::current_exe().context("could not locate current portable executable")?;
    if !downloaded.is_file() {
        bail!("verified portable update file does not exist");
    }
    let script_path = std::env::temp_dir().join(format!(
        "playlist-player-update-{}.cmd",
        uuid::Uuid::new_v4()
    ));
    let pid = std::process::id();
    let script = format!(
        "@echo off\r\nsetlocal\r\n:wait\r\ntasklist /FI \"PID eq {pid}\" /NH | find \"{pid}\" >nul\r\nif not errorlevel 1 (timeout /t 1 /nobreak >nul & goto wait)\r\nset /a tries=0\r\n:copy\r\ncopy /Y \"{}\" \"{}\" >nul\r\nif not errorlevel 1 goto launch\r\nset /a tries+=1\r\nif %tries% GEQ 20 exit /b 1\r\ntimeout /t 1 /nobreak >nul\r\ngoto copy\r\n:launch\r\nstart \"\" \"{}\"\r\ndel \"{}\"\r\ndel \"%~f0\"\r\n",
        downloaded.display(), target.display(), target.display(), downloaded.display()
    );
    fs::write(&script_path, script).context("could not create portable update helper")?;
    let result = std::process::Command::new("cmd.exe")
        .args(["/C", "start", "", "/MIN"])
        .arg(&script_path)
        .spawn();
    if let Err(error) = result {
        let _ = fs::remove_file(&script_path);
        return Err(error).context("could not start portable update helper");
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn launch_portable_update(_downloaded: &std::path::Path) -> Result<()> {
    bail!("portable executable replacement is supported on Windows only")
}

/// Compare this executable's embedded source revision with the rolling
/// release. Network access is performed by the caller's background worker.
pub fn check_for_updates() -> Result<UpdateStatus> {
    let current_commit = option_env!("RUST_BUILD_SHA")
        .filter(|sha| sha.len() == 40)
        .map(str::to_ascii_lowercase)
        .context(
            "This executable has no embedded build revision; update checks require a CI build",
        )?;

    let client = Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .user_agent(concat!("PlaylistPlayerNative/", env!("CARGO_PKG_VERSION")))
        .build()
        .context("could not initialize update client")?;

    let tag: Value = client
        .get(TAG_API)
        .send()
        .context("could not reach the native release tag")?
        .error_for_status()
        .context("could not read the native release tag")?
        .json()
        .context("native release tag response was invalid")?;
    let latest_commit = parse_tag_commit(&tag)?;

    if current_commit == latest_commit {
        return Ok(UpdateStatus::UpToDate);
    }

    let release: Value = client
        .get(RELEASE_API)
        .send()
        .context("could not reach the native release metadata")?
        .error_for_status()
        .context("could not read the native release metadata")?
        .json()
        .context("native release metadata was invalid")?;
    let portable = std::env::var_os("PORTABLE_EXECUTABLE_FILE").is_some()
        || std::env::current_exe()
            .ok()
            .and_then(|path| {
                path.parent()
                    .map(|parent| !parent.join("unins000.exe").exists())
            })
            .unwrap_or(true);
    let (release_url, release_notes, installer_url, installer_sha256) =
        parse_release(&release, portable)?;
    if release_url.is_empty() || installer_url.is_empty() {
        bail!("native release is missing a verified installer asset");
    }

    Ok(UpdateStatus::Available(UpdateInfo {
        current_commit,
        latest_commit,
        release_url,
        release_notes,
        portable,
        installer_url,
        installer_sha256,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_a_full_git_commit_sha() {
        let valid =
            serde_json::json!({"object": {"sha": "0123456789abcdef0123456789abcdef01234567"}});
        assert_eq!(
            parse_tag_commit(&valid).unwrap(),
            "0123456789abcdef0123456789abcdef01234567"
        );
        assert!(parse_tag_commit(&serde_json::json!({"object":{"sha":"main"}})).is_err());
    }

    #[test]
    fn release_requires_the_expected_setup_asset_and_trusted_urls() {
        let release = serde_json::json!({
            "html_url": "https://github.com/pohib/playlist-player/releases/tag/pc-rust-latest",
            "assets": [{
                "name": INSTALLER_ASSET,
                "browser_download_url": "https://github.com/pohib/playlist-player/releases/download/pc-rust-latest/Playlist%20Player%20PC%20Rust%20Setup.exe",
                "digest": "sha256:4fdfb28357a80ac1a173de28ec7ec58c80c16f1aae6dd736d2929be0a44fbeb7"
            }]
        });
        let (page, _notes, installer, digest) = parse_release(&release, false).unwrap();
        assert!(page.ends_with("pc-rust-latest"));
        assert!(installer.ends_with("Playlist%20Player%20PC%20Rust%20Setup.exe"));
        assert_eq!(
            digest,
            "4fdfb28357a80ac1a173de28ec7ec58c80c16f1aae6dd736d2929be0a44fbeb7"
        );

        let missing = serde_json::json!({
            "html_url": "https://github.com/pohib/playlist-player/releases/tag/pc-rust-latest",
            "assets": []
        });
        assert!(parse_release(&missing, false).is_err());
    }

    #[test]
    fn release_selects_portable_asset_when_requested() {
        let release = serde_json::json!({
            "html_url": "https://github.com/pohib/playlist-player/releases/tag/pc-rust-latest",
            "body": "Native portable release notes",
            "assets": [{
                "name": PORTABLE_ASSET,
                "browser_download_url": "https://github.com/pohib/playlist-player/releases/download/pc-rust-latest/Playlist%20Player%20PC%20Rust.exe",
                "digest": "sha256:4fdfb28357a80ac1a173de28ec7ec58c80c16f1aae6dd736d2929be0a44fbeb7"
            }]
        });
        let (_, notes, portable, _) = parse_release(&release, true).unwrap();
        assert_eq!(notes, "Native portable release notes");
        assert!(portable.ends_with("Playlist%20Player%20PC%20Rust.exe"));
        assert!(parse_release(&release, false).is_err());
    }

    #[test]
    fn release_asset_name_matches_the_installer_published_by_windows_ci() {
        let release = serde_json::json!({
            "html_url": "https://github.com/pohib/playlist-player/releases/tag/pc-rust-latest",
            "assets": [{
                "name": "Playlist Player PC Rust Setup.exe",
                "browser_download_url": "https://github.com/pohib/playlist-player/releases/download/pc-rust-latest/Playlist%20Player%20PC%20Rust%20Setup.exe",
                "digest": "sha256:4fdfb28357a80ac1a173de28ec7ec58c80c16f1aae6dd736d2929be0a44fbeb7"
            }]
        });
        assert!(parse_release(&release, false).is_ok());

        let mismatched = serde_json::json!({
            "html_url": "https://github.com/pohib/playlist-player/releases/tag/pc-rust-latest",
            "assets": [{
                "name": "Playlist.Player.PC.Rust.Setup.exe",
                "browser_download_url": "https://github.com/pohib/playlist-player/releases/download/pc-rust-latest/Playlist.Player.PC.Rust.Setup.exe",
                "digest": "sha256:4fdfb28357a80ac1a173de28ec7ec58c80c16f1aae6dd736d2929be0a44fbeb7"
            }]
        });
        assert!(parse_release(&mismatched, false).is_err());
    }

    #[test]
    fn release_rejects_missing_or_malformed_sha256_digest() {
        let base = serde_json::json!({
            "html_url": "https://github.com/pohib/playlist-player/releases/tag/pc-rust-latest",
            "assets": [{
                "name": INSTALLER_ASSET,
                "browser_download_url": "https://github.com/pohib/playlist-player/releases/download/pc-rust-latest/Playlist.Player.PC.Rust.Setup.exe",
                "digest": "sha256:not-a-valid-digest"
            }]
        });
        assert!(parse_release(&base, false).is_err());

        let without_digest = serde_json::json!({
            "html_url": "https://github.com/pohib/playlist-player/releases/tag/pc-rust-latest",
            "assets": [{
                "name": INSTALLER_ASSET,
                "browser_download_url": "https://github.com/pohib/playlist-player/releases/download/pc-rust-latest/Playlist.Player.PC.Rust.Setup.exe"
            }]
        });
        assert!(parse_release(&without_digest, false).is_err());
    }

    #[test]
    fn rejects_release_urls_outside_the_official_repository() {
        let release = serde_json::json!({
            "html_url": "https://example.com/release",
            "assets": [{
                "name": INSTALLER_ASSET,
                "browser_download_url": "https://example.com/setup.exe",
                "digest": "sha256:4fdfb28357a80ac1a173de28ec7ec58c80c16f1aae6dd736d2929be0a44fbeb7"
            }]
        });
        assert!(parse_release(&release, false).is_err());
    }
}
