//! Debian and RPM packages around an already verified Linux release binary,
//! built and inspected with the distributions' own tools.

use super::{LICENSE, digest};
use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const CHECKSUMS: &str = "linux-packages-checksums.txt";
const KINDS: [&str; 2] = ["deb", "rpm"];
const CONTROL: &str = include_str!("../../../../packaging/linux/control.in");
const SPEC: &str = include_str!("../../../../packaging/linux/wrapper.spec");
const BINARY: &str = "/usr/bin/wrapper";
const DEB_LICENSE: &str = "/usr/share/doc/wrapper/copyright";
const RPM_LICENSE: &str = "/usr/share/licenses/wrapper/LICENSE";

fn filename(platform: &str, kind: &str) -> String {
    format!("wrapper-{platform}.{kind}")
}

/// Debian and RPM architecture names of a release platform.
fn arch(platform: &str) -> Result<(&'static str, &'static str)> {
    match platform {
        "linux-arm64" => Ok(("arm64", "aarch64")),
        "linux-x86_64" => Ok(("amd64", "x86_64")),
        _ => bail!("no Linux packages for {platform}"),
    }
}

/// Both formats sort `~` first, so `1.0.0~rc.1` precedes `1.0.0`.
fn version(semver: &str) -> Result<String> {
    let version = semver.replacen('-', "~", 1);
    ensure!(
        version.starts_with(|c: char| c.is_ascii_digit())
            && version
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".+~".contains(c)),
        "{semver} is not a valid Debian and RPM version"
    );
    Ok(version)
}

fn control(version: &str, arch: &str, kib: u64, depends: &str) -> String {
    CONTROL
        .replace("@VERSION@", version)
        .replace("@ARCH@", arch)
        .replace("@SIZE@", &kib.to_string())
        .replace("@DEPENDS@", depends)
}

fn run(command: &mut Command) -> Result<String> {
    let program = command.get_program().to_string_lossy().into_owned();
    let output = command
        .output()
        .with_context(|| format!("cannot run {program}; install dpkg-dev and rpm"))?;
    ensure!(
        output.status.success(),
        "{program} failed: {}{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout).trim_end()
    );
    Ok(String::from_utf8(output.stdout)?)
}

/// Writes `root/path` with `mode`, creating 0755 parents. Returns its size in KiB.
fn put(root: &Path, path: &str, contents: &[u8], mode: u32) -> Result<u64> {
    let file = root.join(path);
    let mut dir = root.to_path_buf();
    for part in Path::new(path).parent().into_iter().flat_map(Path::iter) {
        dir.push(part);
        fs::create_dir_all(&dir)?;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755))?;
    }
    fs::write(&file, contents)?;
    fs::set_permissions(&file, fs::Permissions::from_mode(mode))?;
    Ok((contents.len() as u64).div_ceil(1024))
}

fn deb(binary: &Path, platform: &str, version: &str, work: &Path) -> Result<PathBuf> {
    let root = work.join("deb");
    fs::create_dir(&root)?;
    fs::set_permissions(&root, fs::Permissions::from_mode(0o755))?;
    let kib = put(&root, &BINARY[1..], &fs::read(binary)?, 0o755)?
        + put(&root, &DEB_LICENSE[1..], LICENSE.as_bytes(), 0o644)?;
    // dpkg-shlibdeps reads debian/control from its working directory.
    let probe = work.join("shlibdeps");
    put(
        &probe,
        "debian/control",
        b"Source: wrapper\n\nPackage: wrapper\nArchitecture: any\n",
        0o644,
    )?;
    let shlibs = run(Command::new("dpkg-shlibdeps")
        .arg("-O")
        .arg(format!("-e{}", root.join(&BINARY[1..]).display()))
        .current_dir(&probe))?;
    let depends = shlibs
        .lines()
        .find_map(|line| line.strip_prefix("shlibs:Depends="))
        .context("dpkg-shlibdeps found no shared library dependencies")?;
    let (arch, _) = arch(platform)?;
    let control = control(version, arch, kib, depends);
    put(&root, "DEBIAN/control", control.as_bytes(), 0o644)?;
    let file = work.join(filename(platform, "deb"));
    // Ubuntu's dpkg-deb defaults to zstd, which Debian's dpkg < 1.21.18 cannot read.
    run(Command::new("dpkg-deb")
        .args(["--root-owner-group", "-Zxz", "--build"])
        .arg(&root)
        .arg(&file))?;
    Ok(file)
}

fn rpm(binary: &Path, platform: &str, version: &str, work: &Path) -> Result<PathBuf> {
    let (_, arch) = arch(platform)?;
    let top = work.join("rpm");
    let spec = work.join("wrapper.spec");
    let license = work.join("LICENSE");
    fs::write(&spec, SPEC)?;
    fs::write(&license, LICENSE)?;
    let defines = [
        format!("_topdir {}", top.display()),
        format!("wrapper_version {version}"),
        format!("wrapper_binary {}", binary.display()),
        format!("wrapper_license {}", license.display()),
    ];
    let mut command = Command::new("rpmbuild");
    command.args(["-bb", "--quiet", "--target", arch]);
    for define in defines {
        command.arg("--define").arg(define);
    }
    run(command.arg(&spec))?;
    Ok(top.join(format!("RPMS/{arch}/wrapper-{version}-1.{arch}.rpm")))
}

/// Member names of an ar archive, the container format of a .deb.
fn ar_members(bytes: &[u8]) -> Result<Vec<String>> {
    let mut rest = bytes
        .strip_prefix(b"!<arch>\n")
        .context("not an ar archive")?;
    let mut names = Vec::new();
    while !rest.is_empty() {
        ensure!(
            rest.len() >= 60 && &rest[58..60] == b"`\n",
            "corrupt ar header"
        );
        let name = std::str::from_utf8(&rest[..16])?.trim_end();
        let size: usize = std::str::from_utf8(&rest[48..58])?.trim().parse()?;
        names.push(name.trim_end_matches('/').to_owned());
        rest = rest[60..].get(size..).context("truncated ar member")?;
        if size % 2 == 1 {
            rest = rest.strip_prefix(b"\n").context("missing ar padding")?;
        }
    }
    Ok(names)
}

/// Regular files as `path -> mode`, rejecting anything not owned by root.
fn files<'a>(
    entries: impl Iterator<Item = (&'a str, &'a str, &'a str)>,
) -> Result<BTreeMap<String, String>> {
    let mut files = BTreeMap::new();
    for (mode, owner, path) in entries {
        ensure!(owner == "root/root", "{path} is owned by {owner}");
        if !mode.starts_with('d') {
            files.insert(path.trim_start_matches('.').to_owned(), mode.to_owned());
        }
    }
    Ok(files)
}

fn expect_files(found: &BTreeMap<String, String>, license: &str) -> Result<()> {
    let expected = BTreeMap::from([
        (BINARY.to_owned(), "-rwxr-xr-x".to_owned()),
        (license.to_owned(), "-rw-r--r--".to_owned()),
    ]);
    ensure!(found == &expected, "unexpected package files: {found:?}");
    Ok(())
}

fn verify_deb(file: &Path, arch: &str, version: &str, binary: &str) -> Result<()> {
    ensure!(
        ar_members(&fs::read(file)?)? == ["debian-binary", "control.tar.xz", "data.tar.xz"],
        "expected an xz-compressed Debian binary package"
    );
    let fields = run(Command::new("dpkg-deb").arg("--field").arg(file).args([
        "Package",
        "Version",
        "Architecture",
    ]))?;
    ensure!(
        fields == format!("Package: wrapper\nVersion: {version}\nArchitecture: {arch}\n"),
        "unexpected control fields:\n{fields}"
    );
    let contents = run(Command::new("dpkg-deb").arg("--contents").arg(file))?;
    let entries = contents.lines().map(|line| {
        let parts: Vec<_> = line.split_whitespace().collect();
        (parts[0], parts[1], parts[parts.len() - 1])
    });
    expect_files(&files(entries)?, DEB_LICENSE)?;
    let temp = tempfile::tempdir()?;
    run(Command::new("dpkg-deb")
        .arg("-x")
        .arg(file)
        .arg(temp.path()))?;
    ensure!(
        digest(&temp.path().join(&BINARY[1..]))? == binary,
        "packaged binary differs from the release binary"
    );
    ensure!(
        fs::read(temp.path().join(&DEB_LICENSE[1..]))? == LICENSE.as_bytes(),
        "Debian copyright file differs from LICENSE"
    );
    Ok(())
}

fn verify_rpm(file: &Path, arch: &str, version: &str, binary: &str) -> Result<()> {
    let query = |format: &str| run(Command::new("rpm").args(["-qp", "--qf", format]).arg(file));
    run(Command::new("rpm")
        .args(["--checksig", "--nosignature"])
        .arg(file))?;
    // File digest algorithm 8 is SHA-256.
    let header = query("%{NAME} %{VERSION} %{RELEASE} %{ARCH} %{FILEDIGESTALGO} %{LICENSE}\n")?;
    ensure!(
        header == format!("wrapper {version} 1 {arch} 8 LicenseRef-Cupola-Wrapper-1.0\n"),
        "unexpected RPM header: {header}"
    );
    let listing = query(
        "[%{FILEMODES:perms} %{FILEUSERNAME}/%{FILEGROUPNAME} %{FILEDIGESTS} %{FILENAMES}\n]",
    )?;
    let mut digests = BTreeMap::new();
    let entries = listing.lines().map(|line| {
        let parts: Vec<_> = line.splitn(4, ' ').collect();
        digests.insert(parts[3], parts[2]);
        (parts[0], parts[1], parts[3])
    });
    expect_files(&files(entries)?, RPM_LICENSE)?;
    ensure!(
        digests[BINARY] == binary,
        "packaged binary differs from the release binary"
    );
    ensure!(
        digests[RPM_LICENSE] == format!("{:x}", Sha256::digest(LICENSE)),
        "RPM license file differs from LICENSE"
    );
    Ok(())
}

/// Checks package metadata, ownership, modes and payload against the SHA-256
/// of the binary in the matching release archive.
fn verify(file: &Path, platform: &str, kind: &str, binary: &str) -> Result<()> {
    let version = version(env!("CARGO_PKG_VERSION"))?;
    let (deb, rpm) = arch(platform)?;
    match kind {
        "deb" => verify_deb(file, deb, &version, binary),
        "rpm" => verify_rpm(file, rpm, &version, binary),
        _ => bail!("unknown package kind {kind}"),
    }
}

/// Builds and checks both packages from `binary`, then copies them to `dist`.
pub fn package(binary: &Path, dist: &Path, platform: &str) -> Result<()> {
    let version = version(env!("CARGO_PKG_VERSION"))?;
    let hash = digest(binary)?;
    let work = tempfile::tempdir()?;
    let staged = work.path().join("wrapper");
    fs::copy(binary, &staged)?;
    let built = [
        deb(&staged, platform, &version, work.path())?,
        rpm(&staged, platform, &version, work.path())?,
    ];
    for (kind, built) in KINDS.into_iter().zip(built) {
        let file = dist.join(filename(platform, kind));
        verify(&built, platform, kind, &hash).with_context(|| format!("checking {kind}"))?;
        fs::copy(&built, &file)?;
        println!("{}  {}", digest(&file)?, file.display());
    }
    Ok(())
}

/// Verifies every package against its archive's binary and writes `CHECKSUMS`.
pub fn checksums(dist: &Path, binaries: &BTreeMap<&str, String>) -> Result<()> {
    let mut output = String::new();
    for (platform, binary) in binaries {
        for kind in KINDS {
            let name = filename(platform, kind);
            let file = dist.join(&name);
            verify(&file, platform, kind, binary).with_context(|| format!("checking {name}"))?;
            output.push_str(&format!("{}  {name}\n", digest(&file)?));
        }
    }
    fs::write(dist.join(CHECKSUMS), &output)?;
    print!("{output}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_release_versions_and_architectures() {
        assert_eq!(version("0.3.0").unwrap(), "0.3.0");
        assert_eq!(version("1.0.0-rc.1").unwrap(), "1.0.0~rc.1");
        assert!(version("1.0.0-rc-1").is_err());
        assert!(version("v1.0.0").is_err());
        assert_eq!(arch("linux-arm64").unwrap(), ("arm64", "aarch64"));
        assert_eq!(arch("linux-x86_64").unwrap(), ("amd64", "x86_64"));
        assert!(arch("darwin-arm64").is_err());
        let control = control("0.3.0", "arm64", 4096, "libc6 (>= 2.34)");
        assert!(!control.contains("@\n"));
        assert!(control.contains("Version: 0.3.0\nArchitecture: arm64\nMaintainer:"));
        assert!(control.contains("Installed-Size: 4096\nDepends: libc6 (>= 2.34)\n"));
    }

    #[test]
    fn reads_deb_members_and_rejects_truncation() {
        let member = |name: &str, body: &[u8]| {
            let mut header = format!(
                "{name:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
                0,
                0,
                0,
                100644,
                body.len()
            )
            .into_bytes();
            header.extend_from_slice(body);
            if body.len() % 2 == 1 {
                header.push(b'\n');
            }
            header
        };
        let mut deb = b"!<arch>\n".to_vec();
        deb.extend(member("debian-binary", b"2.0\n"));
        deb.extend(member("control.tar.xz/", b"abc"));
        assert!(ar_members(&deb[..deb.len() - 1]).is_err());
        deb.extend(member("data.tar.xz", b"data"));
        assert_eq!(
            ar_members(&deb).unwrap(),
            ["debian-binary", "control.tar.xz", "data.tar.xz"]
        );
        assert!(ar_members(&deb[..deb.len() - 2]).is_err());
        assert!(ar_members(b"not a deb").is_err());
    }

    #[test]
    fn requires_exact_root_owned_files() {
        let license = "/usr/share/doc/wrapper/copyright";
        let good = [
            ("drwxr-xr-x", "root/root", "./usr/"),
            ("-rwxr-xr-x", "root/root", "./usr/bin/wrapper"),
            (
                "-rw-r--r--",
                "root/root",
                "./usr/share/doc/wrapper/copyright",
            ),
        ];
        expect_files(&files(good.into_iter()).unwrap(), license).unwrap();
        let mut writable = good;
        writable[1].0 = "-rwxrwxrwx";
        assert!(expect_files(&files(writable.into_iter()).unwrap(), license).is_err());
        let mut owned = good;
        owned[2].1 = "runner/runner";
        assert!(files(owned.into_iter()).is_err());
        assert!(expect_files(&files(good[..2].iter().copied()).unwrap(), license).is_err());
    }
}
