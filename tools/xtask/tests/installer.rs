//! Run the actual curl installer against a local, disposable release.
use flate2::{Compression, write::GzEncoder};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};

const INSTALLER: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../apps/cli/scripts/install.sh"
);

fn build(dir: &Path, members: &[&str]) -> String {
    let tar = dir.join("wrapper-darwin-arm64.tar.gz");
    let mut bundle = tar::Builder::new(GzEncoder::new(
        File::create(&tar).unwrap(),
        Compression::fast(),
    ));
    for &name in members {
        let mut header = tar::Header::new_ustar();
        header.set_mode(0o755);
        header.set_size(7);
        header.set_cksum();
        bundle
            .append_data(&mut header, name, b"wrapper".as_slice())
            .unwrap();
    }
    bundle.into_inner().unwrap().finish().unwrap();
    let hash = Sha256::digest(fs::read(tar).unwrap());
    let line = format!("{hash:x}  wrapper-darwin-arm64.tar.gz\n");
    fs::write(dir.join("checksums.txt"), &line).unwrap();
    line
}

fn install(dir: &Path) -> Output {
    install_version(dir, "v1.2.3", "latest")
}

fn install_version(dir: &Path, latest: &str, requested: &str) -> Output {
    let programs = [
        (
            "uname",
            "case $1 in -s) echo Darwin ;; -m) echo arm64 ;; esac",
        ),
        (
            "curl",
            r#"while [ "$#" -gt 0 ]; do
  case $1 in
    https://api.github.com/*) printf '{"tag_name":"%s"}\n' "$TEST_LATEST"; exit ;;
    https://github.com/heycupola/wrapper/releases/download/v1.2.3/*) file=${1##*/} ;;
    -o) cp "$HOME/$file" "$2"; exit ;;
  esac
  shift
done
exit 1"#,
        ),
    ];
    for (name, script) in programs {
        let path = dir.join(name);
        fs::write(&path, format!("#!/bin/sh\nset -eu\n{script}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    Command::new("/bin/bash")
        .arg(INSTALLER)
        .env_clear()
        .env("HOME", dir)
        .env("SHELL", "/bin/zsh")
        .env("TMPDIR", dir)
        .env("TEST_LATEST", latest)
        .env("WRAPPER_VERSION", requested)
        .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
        .output()
        .unwrap()
}

#[test]
fn leaves_classic_in_place_for_both_latest_and_pinned_releases() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let bin = home.join(".wrapper/bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("wrapper"), b"classic").unwrap();
    for (latest, requested) in [("v0.2.4", "latest"), ("v1.2.3", "0.2.4")] {
        let out = install_version(home, latest, requested);
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("Wrapper Classic"));
        assert_eq!(fs::read(bin.join("wrapper")).unwrap(), b"classic");
        assert!(!home.join(".zshrc").exists());
    }
}

#[test]
fn installs_once_and_refuses_bad_or_unexpected_archives() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("a user's directory");
    fs::create_dir(&home).unwrap();
    let bin = home.join(".wrapper/bin/wrapper");
    let sum = build(&home, &["bin/wrapper"]);
    for _ in 0..2 {
        let out = install(&home);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(fs::read(&bin).unwrap(), b"wrapper");
        assert_eq!(bin.metadata().unwrap().permissions().mode() & 0o777, 0o755);
    }
    let rc = home.join(".zshrc");
    assert_eq!(
        fs::read_to_string(&rc)
            .unwrap()
            .matches("export PATH")
            .count(),
        1
    );
    let output = Command::new("/bin/bash")
        .arg("-c")
        .arg(". \"$1\"; printf %s \"$PATH\"")
        .arg("bash")
        .arg(rc)
        .env_clear()
        .env("PATH", "/bin")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("{}/.wrapper/bin:/bin", home.display())
    );

    fs::write(&bin, b"previous").unwrap();
    fs::write(home.join("checksums.txt"), sum.repeat(2)).unwrap();
    assert!(!install(&home).status.success());
    fs::write(home.join("checksums.txt"), sum).unwrap();
    fs::write(home.join("wrapper-darwin-arm64.tar.gz"), b"tampered").unwrap();
    assert!(!install(&home).status.success());
    for entries in [&["bin/wrapper", "extra"], &["bin/wrapper", "bin/wrapper"]] {
        build(&home, entries);
        assert!(!install(&home).status.success());
    }
    assert_eq!(fs::read(&bin).unwrap(), b"previous");
}
