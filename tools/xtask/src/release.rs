use anyhow::{Context, Result, bail, ensure};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;
use std::process::Command;
use tar::{Archive, Builder, Header};

mod linux;

const PLATFORMS: [&str; 4] = [
    "darwin-arm64",
    "darwin-x86_64",
    "linux-arm64",
    "linux-x86_64",
];
/// Homebrew's name for each platform. A macOS bottle also installs on every
/// newer macOS, so the tag is the oldest release to support.
const BOTTLE_TAGS: [(&str, &str); 4] = [
    (PLATFORMS[0], "arm64_monterey"),
    (PLATFORMS[1], "monterey"),
    (PLATFORMS[2], "arm64_linux"),
    (PLATFORMS[3], "x86_64_linux"),
];
const BOTTLE_CHECKSUMS: &str = "bottle-checksums.txt";
const MEMBER: &str = "bin/wrapper";
const LICENSE: &str = include_str!("../../../LICENSE");

fn filename(platform: &str) -> String {
    format!("wrapper-{platform}.tar.gz")
}

fn bottle_filename(version: &str, tag: &str) -> String {
    format!("wrapper-{version}.{tag}.bottle.tar.gz")
}

fn digest(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut File::open(path)?, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

fn platform() -> Result<&'static str> {
    match (env::consts::OS, env::consts::ARCH) {
        ("macos", "aarch64") => Ok(PLATFORMS[0]),
        ("macos", "x86_64") => Ok(PLATFORMS[1]),
        ("linux", "aarch64") => Ok(PLATFORMS[2]),
        ("linux", "x86_64") => Ok(PLATFORMS[3]),
        _ => bail!("unsupported release platform"),
    }
}

fn archive(binary: &Path, path: &Path) -> Result<()> {
    write_archive(path, MEMBER, binary.metadata()?.len(), File::open(binary)?)
}

fn write_archive(path: &Path, member: &str, size: u64, binary: impl Read) -> Result<()> {
    let mut writer = Builder::new(GzEncoder::new(File::create(path)?, Compression::best()));
    let mut header = Header::new_ustar();
    header.set_mode(0o755);
    header.set_size(size);
    header.set_cksum();
    writer.append_data(&mut header, member, binary)?;
    writer.into_inner()?.finish()?;
    Ok(())
}

/// Checks the archive and returns the SHA-256 of its binary.
fn verify(file: &Path, target: &str) -> Result<String> {
    let mut archive = Archive::new(GzDecoder::new(File::open(file)?));
    let mut entries = archive.entries()?;
    let mut item = entries.next().context("empty archive")??;
    ensure!(
        item.header().entry_type().is_file()
            && item.path_bytes().as_ref() == MEMBER.as_bytes()
            && item.header().mode()? == 0o755,
        "expected one executable {MEMBER}"
    );
    // The filename must agree with the actual Mach-O/ELF architecture.
    let mut bytes = [0; 20];
    item.read_exact(&mut bytes)?;
    let detected = match &bytes {
        [0xcf, 0xfa, 0xed, 0xfe, 12, 0, 0, 1, ..] => PLATFORMS[0],
        [0xcf, 0xfa, 0xed, 0xfe, 7, 0, 0, 1, ..] => PLATFORMS[1],
        [0x7f, b'E', b'L', b'F', 2, 1, .., 183, 0] => PLATFORMS[2],
        [0x7f, b'E', b'L', b'F', 2, 1, .., 62, 0] => PLATFORMS[3],
        _ => bail!("unexpected binary format"),
    };
    ensure!(detected == target, "expected {target}, got {detected}");
    let remaining = item.size() - bytes.len() as u64;
    let mut hash = Sha256::new();
    hash.update(bytes);
    ensure!(
        io::copy(&mut item, &mut hash)? == remaining,
        "truncated binary"
    );
    ensure!(
        entries.next().is_none(),
        "unexpected additional archive member"
    );
    io::copy(&mut archive.into_inner(), &mut io::sink())?;
    Ok(format!("{:x}", hash.finalize()))
}

pub fn package(binary: &Path, dist: &Path) -> Result<()> {
    let target = platform()?;
    fs::create_dir_all(dist)?;
    let file = dist.join(filename(target));
    let temp = tempfile::tempdir()?;
    let stage = temp.path().join("native.tar.gz");
    let binary = binary.canonicalize()?;
    archive(&binary, &stage)?;
    verify(&stage, target)?;
    Archive::new(GzDecoder::new(File::open(&stage)?)).unpack(temp.path())?;
    let program = temp.path().join(MEMBER);
    ensure!(
        digest(&program)? == digest(&binary)?,
        "archive round trip failed"
    );
    let run = |args: &[&str]| {
        Command::new(&program)
            .args(args)
            .env_clear()
            .current_dir(temp.path())
            .env("HOME", temp.path())
            .env("PATH", "/bin:/usr/bin")
            .env("CI", "1")
            .output()
    };
    let version = run(&["--version"])?;
    ensure!(
        version.status.success()
            && String::from_utf8(version.stdout)?.trim() == env!("CARGO_PKG_VERSION"),
        "incorrect CLI version"
    );
    let license = run(&["license"])?;
    ensure!(
        license.status.success() && license.stdout == LICENSE.as_bytes(),
        "archived CLI does not include the current license"
    );
    let pty = run(&[
        "run",
        "--",
        "/bin/sh",
        "-c",
        "test -t 0 && test -t 1 && printf 'native-pty'",
    ])?;
    ensure!(
        pty.status.success() && pty.stdout.starts_with(b"native-pty"),
        "PTY smoke failed: {}",
        String::from_utf8_lossy(&pty.stderr)
    );
    fs::copy(&stage, &file)?;
    println!("{}  {}", digest(&file)?, file.display());
    if target.starts_with("linux-") {
        linux::package(&program, dist, target)?;
    }
    Ok(())
}

/// Repackages a verified archive in the layout Homebrew pours into its Cellar.
/// Without a bottle Homebrew treats the formula as a source build and demands
/// current Xcode Command Line Tools.
fn bottle(source: &Path, path: &Path, version: &str) -> Result<()> {
    let mut archive = Archive::new(GzDecoder::new(File::open(source)?));
    let binary = archive.entries()?.next().context("empty archive")??;
    let member = format!("wrapper/{version}/{MEMBER}");
    write_archive(path, &member, binary.size(), binary)
}

/// `checksums.txt` lists exactly the four archives the installer uses; the
/// Homebrew bottles and the Linux packages get their own files.
pub fn checksums(dist: &Path) -> Result<()> {
    let mut output = String::new();
    let mut linux = BTreeMap::new();
    for target in PLATFORMS {
        let name = filename(target);
        let file = dist.join(&name);
        let binary = verify(&file, target).with_context(|| format!("checking {name}"))?;
        if target.starts_with("linux-") {
            linux.insert(target, binary);
        }
        output.push_str(&format!("{}  {name}\n", digest(&file)?));
    }
    fs::write(dist.join("checksums.txt"), &output)?;
    print!("{output}");
    let version = env!("CARGO_PKG_VERSION");
    let mut bottles = String::new();
    for (target, tag) in BOTTLE_TAGS {
        let name = bottle_filename(version, tag);
        let file = dist.join(&name);
        bottle(&dist.join(filename(target)), &file, version)?;
        bottles.push_str(&format!("{}  {name}\n", digest(&file)?));
    }
    fs::write(dist.join(BOTTLE_CHECKSUMS), &bottles)?;
    print!("{bottles}");
    linux::checksums(dist, &linux)
}

/// Returns the digest of each file in `names`, which must be the exact set.
fn release_digests<'a>(
    checksums: &'a str,
    metadata: &Value,
    names: &[String],
) -> Result<BTreeMap<String, &'a str>> {
    let assets = metadata["assets"]
        .as_array()
        .context("missing release assets")?;
    let mut hashes = BTreeMap::new();
    for line in checksums.lines() {
        let parts: Vec<_> = line.split_whitespace().collect();
        let [hash, file] = parts[..] else {
            bail!("malformed checksum")
        };
        let file = file.trim_start_matches('*');
        ensure!(
            hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid digest"
        );
        ensure!(names.iter().any(|n| n == file), "unexpected asset {file}");
        let asset = assets
            .iter()
            .find(|a| a["name"] == file)
            .context("missing asset")?;
        ensure!(
            asset["digest"] == format!("sha256:{hash}"),
            "GitHub digest mismatch for {file}"
        );
        ensure!(
            hashes.insert(file.to_string(), hash).is_none(),
            "duplicate asset"
        );
    }
    ensure!(hashes.len() == names.len(), "incomplete checksum set");
    Ok(hashes)
}

pub fn formula(metadata: &Path) -> Result<()> {
    let checksums = fs::read_to_string(metadata.join("checksums.txt"))?;
    let bottles = fs::read_to_string(metadata.join(BOTTLE_CHECKSUMS))?;
    let json = serde_json::from_reader(File::open(metadata.join("assets.json"))?)?;
    let version = env!("CARGO_PKG_VERSION");
    ensure!(
        env::var("VERSION")? == version,
        "release must match the workspace version"
    );
    let mut formula = include_str!("../wrapper.rb.in").replace("@VERSION@", version);
    let archives = release_digests(&checksums, &json, &PLATFORMS.map(filename))?;
    for target in PLATFORMS {
        formula = formula.replace(&format!("@{target}@"), archives[&filename(target)]);
    }
    let names = BOTTLE_TAGS.map(|(_, tag)| bottle_filename(version, tag));
    let bottles = release_digests(&bottles, &json, &names)?;
    for (_, tag) in BOTTLE_TAGS {
        formula = formula.replace(&format!("@{tag}@"), bottles[&bottle_filename(version, tag)]);
    }
    print!("{formula}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn compares_exact_release_set_with_published_digests() {
        let hash = "a".repeat(64);
        let names = PLATFORMS.map(filename);
        let assets = json!({"assets": names.each_ref().map(|name| json!({"name":name,"digest":format!("sha256:{hash}")}))});
        let sums = names.each_ref().map(|n| format!("{hash}  {n}\n")).concat();
        assert_eq!(release_digests(&sums, &assets, &names).unwrap().len(), 4);
        assert!(release_digests(&sums.replacen('a', "b", 1), &assets, &names).is_err());
        assert!(release_digests(&sums.repeat(2), &assets, &names).is_err());
        assert!(release_digests(sums.lines().next().unwrap(), &assets, &names).is_err());
    }

    #[test]
    fn bottle_holds_the_binary_in_its_cellar_path() {
        let temp = tempfile::tempdir().unwrap();
        let [bin, tar, out] = ["wrapper", "a.tar.gz", "b.tar.gz"].map(|n| temp.path().join(n));
        fs::write(&bin, "binary").unwrap();
        archive(&bin, &tar).unwrap();
        bottle(&tar, &out, "1.2.3").unwrap();
        let poured = temp.path().join("cellar");
        fs::create_dir(&poured).unwrap();
        Archive::new(GzDecoder::new(File::open(&out).unwrap()))
            .unpack(&poured)
            .unwrap();
        let poured = poured.join("wrapper/1.2.3/bin/wrapper");
        assert_eq!(digest(&poured).unwrap(), digest(&bin).unwrap());
    }

    #[test]
    fn rejects_wrong_machine_and_truncated_binary() {
        let temp = tempfile::tempdir().unwrap();
        let bin = temp.path().join("wrapper");
        let tar = temp.path().join("test.tar.gz");
        let mut header = [0u8; 20];
        header[..6].copy_from_slice(b"\x7fELF\x02\x01");
        header[18] = 183;
        fs::write(&bin, header).unwrap();
        archive(&bin, &tar).unwrap();
        assert_eq!(verify(&tar, "linux-arm64").unwrap(), digest(&bin).unwrap());
        assert!(verify(&tar, "linux-x86_64").is_err());
        fs::write(&bin, &header[..7]).unwrap();
        archive(&bin, &tar).unwrap();
        assert!(verify(&tar, "linux-arm64").is_err());
    }
}
