#!/usr/bin/env bash
set -euo pipefail

error() {
  printf 'wrapper installer: %s\n' "$*" >&2
}

die() {
  error "$*"
  exit 1
}

REPO="${WRAPPER_RELEASE_REPO:-heycupola/wrapper}"
VERSION="${WRAPPER_VERSION:-latest}"

if [ -z "${HOME:-}" ]; then
  die "HOME is not set; set HOME before running the installer"
fi
if [[ ! "$REPO" =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]]; then
  die "WRAPPER_RELEASE_REPO must use the owner/repository format (got: ${REPO})"
fi

INSTALL_DIR="${WRAPPER_INSTALL_DIR:-${HOME}/.wrapper}"
BIN_DIR="${INSTALL_DIR}/bin"

missing_commands=()
for required in curl tar grep sed uname mktemp mkdir chmod mv rm; do
  if ! command -v "$required" >/dev/null 2>&1; then
    missing_commands+=("$required")
  fi
done
if [ "${#missing_commands[@]}" -gt 0 ]; then
  die "missing required command(s): ${missing_commands[*]}"
fi

if command -v sha256sum >/dev/null 2>&1; then
  checksum_tool="sha256sum"
elif command -v shasum >/dev/null 2>&1; then
  checksum_tool="shasum"
else
  die "missing checksum tool: install sha256sum or shasum"
fi

os="$(uname -s)"
arch="$(uname -m)"
case "${os}/${arch}" in
Darwin/arm64 | Darwin/aarch64)
  platform="darwin-arm64"
  ;;
Darwin/x86_64 | Darwin/amd64)
  platform="darwin-x86_64"
  ;;
Linux/arm64 | Linux/aarch64)
  platform="linux-arm64"
  ;;
Linux/x86_64 | Linux/amd64)
  platform="linux-x86_64"
  ;;
*)
  die "unsupported platform: ${os} ${arch}; supported targets are macOS/Linux on arm64 or x86_64"
  ;;
esac

if [ "$VERSION" = "latest" ]; then
  latest_url="https://api.github.com/repos/${REPO}/releases/latest"
  if ! latest_release="$(curl --proto '=https' --fail --silent --show-error --location --retry 2 "$latest_url")"; then
    die "could not query ${latest_url}; the repository may not have a published release yet"
  fi
  VERSION="$(
    printf '%s\n' "$latest_release" |
      sed -n '/"tag_name"/ { s/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p; q; }'
  )"
  if [ -z "$VERSION" ]; then
    die "GitHub's latest-release response did not contain a tag_name"
  fi
elif [[ "$VERSION" != v* ]]; then
  VERSION="v${VERSION}"
fi

if [[ ! "$VERSION" =~ ^v[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.-]+)?$ ]]; then
  die "invalid Wrapper version '${VERSION}'; expected a tag such as v0.3.0"
fi
# The Classic archive requires a separate PTY helper. Never silently install
# a different product when GitHub's latest release still points to Classic.
if [[ "$REPO" == heycupola/wrapper && "$VERSION" =~ ^v0\.[012]\. ]]; then
  die "$VERSION is Wrapper Classic (deprecated). For Classic downloads or direct pairing, see https://docs.wrapper.sh/guides/classic.html"
fi

archive="wrapper-${platform}.tar.gz"
base="https://github.com/${REPO}/releases/download/${VERSION}"
if ! tmp_dir="$(mktemp -d 2>/dev/null)"; then
  die "could not create a temporary directory"
fi
wrapper_tmp=""
cleanup() {
  rm -rf "$tmp_dir"
  [ -z "$wrapper_tmp" ] || rm -f "$wrapper_tmp"
}
trap cleanup EXIT

sha256_of() {
  local output
  if [ "$checksum_tool" = "sha256sum" ]; then
    output="$(sha256sum "$1")" || die "sha256sum failed for $1"
  else
    output="$(shasum -a 256 "$1")" || die "shasum failed for $1"
  fi
  printf '%s\n' "${output%% *}"
}

download() {
  local url="$1"
  local destination="$2"
  if ! curl --proto '=https' --fail --silent --show-error --location --retry 2 "$url" -o "$destination"; then
    die "failed to download ${url}"
  fi
}

echo "Downloading ${base}/${archive}"
download "${base}/${archive}" "${tmp_dir}/${archive}"

echo "Verifying checksum"
download "${base}/checksums.txt" "${tmp_dir}/checksums.txt"
expected=""
while read -r checksum filename _; do
  filename="${filename#\*}"
  if [ "$filename" = "$archive" ]; then
    if [ -n "$expected" ]; then
      die "checksums.txt contains more than one checksum for ${archive}"
    fi
    expected="$checksum"
  fi
done <"${tmp_dir}/checksums.txt"
if [ -z "$expected" ]; then
  die "checksums.txt does not contain ${archive}"
fi
if [[ ! "$expected" =~ ^[0-9a-fA-F]{64}$ ]]; then
  die "checksums.txt contains an invalid SHA-256 for ${archive}"
fi
actual="$(sha256_of "${tmp_dir}/${archive}")"
if [ "$expected" != "$actual" ]; then
  error "checksum mismatch for ${archive}"
  error "expected: ${expected}"
  error "actual:   ${actual}"
  exit 1
fi

# Stream only the named member, never extract paths or links onto disk.
if ! names="$(tar -tzf "${tmp_dir}/${archive}")" || [ "$names" != bin/wrapper ] ||
  ! listing="$(tar -tvzf "${tmp_dir}/${archive}")" || [ "${listing:0:1}" != "-" ]; then
  die "${archive} must contain only the regular file bin/wrapper. Use a single-binary release."
fi

mkdir -p "$BIN_DIR"
wrapper_tmp="$(mktemp "${BIN_DIR}/.wrapper.XXXXXXXX")"
if ! tar -xOzf "${tmp_dir}/${archive}" bin/wrapper >"$wrapper_tmp" || [ ! -s "$wrapper_tmp" ]; then
  die "could not extract bin/wrapper"
fi
chmod 755 "$wrapper_tmp"
[ ! -d "${BIN_DIR}/wrapper" ] || die "${BIN_DIR}/wrapper is a directory"
mv -f "$wrapper_tmp" "${BIN_DIR}/wrapper"
wrapper_tmp=""

if [ -t 1 ] && [ -z "${NO_COLOR+x}" ] && [ "${TERM:-}" != dumb ]; then
  c_reset=$'\033[0m'
  c_dim=$'\033[2m'
  c_amber=$'\033[33m'
  case "${COLORTERM:-}" in truecolor | 24bit) c_amber=$'\033[38;2;255;178;36m' ;; esac
else
  c_reset="" c_dim="" c_amber=""
fi

echo
printf '%s\n' '  ████████'
printf '%s\n' "  ██ ${c_amber}▄▄▄▄▄${c_reset}  wrapper ${c_dim}${VERSION}${c_reset}"
printf '%s\n' "  ██ ${c_amber}█████${c_reset}  Your terminal, on your phone."
printf '%s\n' "  ██ ${c_amber}█████${c_reset}"
echo
echo "Installed Wrapper ${VERSION} into ${INSTALL_DIR}"
echo "License: Wrapper Source License 1.0 (wrapper license)"
other_wrappers=""
for brew_wrapper in \
  /opt/homebrew/bin/wrapper \
  /usr/local/bin/wrapper \
  /home/linuxbrew/.linuxbrew/bin/wrapper; do
  if [ -x "$brew_wrapper" ] && [ "$brew_wrapper" != "${BIN_DIR}/wrapper" ]; then
    other_wrappers="${other_wrappers}${other_wrappers:+ }${brew_wrapper}"
  fi
done
if [ -n "$other_wrappers" ]; then
  echo "Note: Homebrew Wrapper is also installed (${other_wrappers})."
  echo "Use \`command -v wrapper\` to check which copy is on PATH first."
  echo "Re-run this installer to update it. \`brew upgrade\` updates Homebrew's copy only."
fi
if [ -n "${WRAPPER_INSTALL_DIR:-}" ]; then
  echo "Custom prefix: add ${BIN_DIR} to PATH if needed."
elif [[ ":$PATH:" != *":${BIN_DIR}:"* ]]; then
  shell_name="${SHELL:-sh}"
  shell_name="${shell_name##*/}"
  quoted_bin=${BIN_DIR//\'/\'\\\'\'}
  path_line="export PATH='${quoted_bin}':\"\$PATH\""
  case "$shell_name" in
  zsh) profile="$HOME/.zshrc" ;;
  bash)
    if [ -f "$HOME/.bash_profile" ]; then
      profile="$HOME/.bash_profile"
    else
      profile="$HOME/.bashrc"
    fi
    ;;
  fish)
    profile="$HOME/.config/fish/config.fish"
    mkdir -p "${profile%/*}"
    path_line="fish_add_path '${quoted_bin}'"
    ;;
  *) profile="$HOME/.profile" ;;
  esac
  if ! grep -Fqx "$path_line" "$profile" 2>/dev/null; then
    printf "\n%s\n" "$path_line" >>"$profile"
  fi
  echo "Added ${BIN_DIR} to PATH in ${profile}"
  echo "Restart your shell or run: source ${profile}"
fi

echo
echo "  Get started"
echo "    ${c_dim}\$${c_reset} wrapper share        Wrap this shell and share it"
echo "    ${c_dim}\$${c_reset} wrapper --help       See all commands"
echo
echo "  ${c_dim}Sharing does not patch your shell config. Optional: wrapper install --dry-run${c_reset}"
