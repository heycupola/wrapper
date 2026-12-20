//! A quick tunnel is optional. Neither gateway startup nor an automatic
//! reconnect can install software. The sole download path follows consent.

use crate::{
    config::{Config, Remote},
    gateway,
    paths::Paths,
    ui,
};
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::env;
use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tempfile::NamedTempFile;
use wrapper_state::private_dir;

const VERSION: &str = "2026.12.0";
const MAX_SIZE: u64 = 96 * 1024 * 1024;
const QUESTION: &str = "Allow access outside your network via a temporary Cloudflare tunnel?\nCloudflare sees connection metadata, not terminal content. If needed, Wrapper will download and verify cloudflared.";

// Published release digest, then the digest after extracting macOS's .tgz.
struct Asset {
    name: &'static str,
    download: &'static str,
    executable: &'static str,
}

fn asset() -> Result<Asset> {
    Ok(match (env::consts::OS, env::consts::ARCH) {
        ("macos", "aarch64") => Asset {
            name: "cloudflared-darwin-arm64.tgz",
            download: "898c3fbb9660b56c1badc03e9cb978e9c503c206dc9ce611126da681de726d60",
            executable: "95b34a85e06aa1d11e3b62fc305fa41078f33db0774f9c6ef5a298f52b1ba9dc",
        },
        ("macos", "x86_64") => Asset {
            name: "cloudflared-darwin-amd64.tgz",
            download: "09d1bf18ac1659e14d008e4111be2e312b0227173ace39f96219c8e1fa3bf5a7",
            executable: "0a36e20797f48bf8db09baa95a99a5f1293ebdc027b46ad9bc82b3166e0d791b",
        },
        ("linux", "aarch64") => Asset {
            name: "cloudflared-linux-arm64",
            download: "113022beb797eb4bb1fa4a32f451aac7ea013dbfad1a55ee22b59c424bf2d373",
            executable: "113022beb797eb4bb1fa4a32f451aac7ea013dbfad1a55ee22b59c424bf2d373",
        },
        ("linux", "x86_64") => Asset {
            name: "cloudflared-linux-amd64",
            download: "55a73f40dfac9bee4a3bde83d8e8ff9364ba35816c4921adca949dc4fb9ba3ef",
            executable: "55a73f40dfac9bee4a3bde83d8e8ff9364ba35816c4921adca949dc4fb9ba3ef",
        },
        _ => anyhow::bail!("install cloudflared for this platform and retry"),
    })
}

fn cached(dir: &Path) -> PathBuf {
    dir.join(format!("cloudflared-{VERSION}"))
}

fn verify(file: &mut File, expected: &str) -> Result<()> {
    file.rewind()?;
    let mut hash = Sha256::new();
    let count = io::copy(&mut file.take(MAX_SIZE + 1), &mut hash)?;
    ensure!(
        count <= MAX_SIZE && format!("{:x}", hash.finalize()) == expected,
        "cloudflared checksum mismatch"
    );
    file.rewind()?;
    Ok(())
}

pub fn installed(dir: &Path) -> Result<Option<PathBuf>> {
    if let Some(path) = env::var_os("PATH") {
        for bin in env::split_paths(&path).filter(|p| p.is_absolute()) {
            let candidate = bin.join("cloudflared");
            if candidate
                .metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            {
                return Ok(Some(candidate));
            }
        }
    }
    let path = cached(dir);
    if !path.try_exists()? {
        return Ok(None);
    }
    ensure!(
        path.symlink_metadata()?.is_file(),
        "invalid cached cloudflared"
    );
    verify(&mut File::open(&path)?, asset()?.executable)?;
    Ok(Some(path))
}

#[cfg(target_os = "macos")]
fn unpack(dir: &Path, mut archive: NamedTempFile) -> Result<NamedTempFile> {
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(archive.as_file_mut()));
    for entry in tar.entries()? {
        let entry = entry?;
        if entry.header().entry_type().is_file()
            && entry.path()?.file_name() == Some("cloudflared".as_ref())
        {
            let mut exe = NamedTempFile::new_in(dir)?;
            let size = io::copy(&mut entry.take(MAX_SIZE + 1), &mut exe)?;
            ensure!(size <= MAX_SIZE, "cloudflared archive too large");
            return Ok(exe);
        }
    }
    anyhow::bail!("missing executable in cloudflared archive")
}

async fn download(dir: &Path) -> Result<()> {
    ensure!(
        ui::interactive(),
        "downloading cloudflared requires an interactive terminal"
    );
    let asset = asset()?;
    let url = format!(
        "https://github.com/cloudflare/cloudflared/releases/download/{VERSION}/{}",
        asset.name
    );
    private_dir(dir)?;
    eprintln!("Downloading and verifying cloudflared {VERSION}…");
    let client = reqwest::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(90))
        .build()?;
    let mut resp = client.get(url).send().await?.error_for_status()?;
    let mut tmp = NamedTempFile::new_in(dir)?;
    let mut bytes = 0;
    while let Some(chunk) = resp.chunk().await? {
        bytes += chunk.len() as u64;
        ensure!(bytes <= MAX_SIZE, "cloudflared download too large");
        tmp.write_all(&chunk)?;
    }
    verify(tmp.as_file_mut(), asset.download)?;
    #[cfg(target_os = "macos")]
    let mut tmp = unpack(dir, tmp)?;
    verify(tmp.as_file_mut(), asset.executable)?;
    tmp.as_file()
        .set_permissions(fs::Permissions::from_mode(0o700))?;
    tmp.persist(cached(dir))?;
    Ok(())
}

async fn set(paths: &Paths, enabled: bool) -> Result<()> {
    if enabled {
        let dir = paths.config.join("gateway");
        if installed(&dir)?.is_none() {
            download(&dir)
                .await
                .context("could not install the optional tunnel helper")?;
        }
    }
    Config::set_remote(paths, if enabled { Remote::Tunnel } else { Remote::Off })?;
    if let Some(ctrl) = gateway::running(paths).await? {
        let info = ctrl.tunnel(enabled).await?;
        eprintln!("Tunnel: {}", gateway::describe_tunnel(&info));
    }
    Ok(())
}

pub async fn configure(paths: &Paths, enabled: bool) -> Result<()> {
    if enabled && !ui::confirm(QUESTION)? {
        return Ok(());
    }
    set(paths, enabled).await?;
    if enabled {
        println!(
            "Remote access enabled while the gateway runs. Check `wrapper remote status` for availability."
        );
    } else {
        println!("Tunnel off. Local networks, VPNs and configured hosts still work.");
    }
    Ok(())
}

pub async fn first_share(paths: &Paths, current: Remote) -> Result<()> {
    if current != Remote::Ask {
        return Ok(());
    }
    if !ui::interactive() {
        eprintln!("No interactive terminal; tunnel off. To enable it, run `wrapper remote on`.");
        return Ok(());
    }
    let consent = ui::confirm(QUESTION)?;
    if let Err(e) = set(paths, consent).await {
        Config::set_remote(paths, Remote::Off)?;
        eprintln!("Tunnel off ({e:#}). Continue on your network; retry with `wrapper remote on`.");
    }
    Ok(())
}

pub async fn status(paths: &Paths) -> Result<()> {
    let setting = Config::load(paths)?.remote;
    println!(
        "Remote access: {}",
        match setting {
            Remote::Ask => "ask",
            Remote::Tunnel => "tunnel",
            Remote::Off => "off",
        }
    );
    if let Some(ctrl) = gateway::running(paths).await? {
        let info = ctrl.status().await?.tunnel;
        println!("Tunnel: {}", gateway::describe_tunnel(&info));
        if let Some(url) = info.url {
            println!("{url}");
        }
    } else {
        println!("Gateway is not running.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_modified_downloads() {
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(b"partial").unwrap();
        assert!(verify(&mut file, asset().unwrap().download).is_err());
    }
}
