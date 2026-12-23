import { docs, preview, site } from "./site";

/** Install methods, shared by the installer on the landing page and `/index.md`. */
export const tag = site.cliRelease;
export const published = Boolean(tag) && !preview;
export const release = preview ? "/downloads" : tag ? `${site.repo}/releases/download/${tag}` : "";
export const guide = `${docs}/guides/installation.html`;
export const windows = `${docs}/guides/windows.html`;

// The page a coding agent follows to install the CLI. It gives release
// commands, so the agent option is offered only once a release is published.
export const agentGuide = `${site.url}/agent.md`;

export const commands = published ? [
  { systems: "win", label: "PowerShell", detail: "WSL 2 only", guide: windows, text: "irm https://wrapper.sh/install.ps1 | iex" },
  { systems: "mac linux", label: "Script", text: "curl -fsSL https://wrapper.sh/install | bash" },
] : [
  { systems: "win", label: "PowerShell", detail: "Set up WSL 2", guide: `${windows}#requirements`, text: "wsl --install -d Ubuntu" },
  // A rehearsal offers its local Linux files on the Windows tab, so the source build is for macOS and Linux there.
  { systems: preview ? "mac linux" : "mac win linux", label: "Source", detail: "From checkout", guide: `${guide}#build-from-source`, text: "cargo install --locked --path apps/cli" },
];

// The tap serves Classic v0.2.4 until the first local-first release replaces
// the formula. Until then the command is shown but not offered for copying.
export const brew = "brew install heycupola/tap/wrapper";
export const brewPending = published ? undefined : "Soon";
export const brewToday = "Until v0.3.0 is released, this formula installs Wrapper Classic v0.2.4.";
export const brewNote = published ? "Brew guide ↗" : "Arrives in v0.3.0";

// The site offers files for Linux only. The macOS archives are not notarized,
// so a copy downloaded by a browser is blocked; the script and Homebrew are not.
export const arches = [{ value: "x86_64", label: "x64" }, { value: "arm64", label: "ARM64" }];
export const packages = [
  { value: "deb", label: "Debian", title: "Debian and Ubuntu", guide: "debian-and-ubuntu", manager: "APT" },
  { value: "rpm", label: "Fedora", title: "Fedora and RHEL", guide: "fedora-and-rhel", manager: "DNF" },
];
export const file = (url: string, arch: string, extension: string) => `${url}/wrapper-linux-${arch}.${extension}`;
