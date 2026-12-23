<!-- title: Install Wrapper on Windows with WSL 2 -->
<!-- description: Install Wrapper on Windows from PowerShell, run it in WSL 2, and set up the network so that a phone or laptop can connect. -->

# Install Wrapper on Windows with WSL 2

Use PowerShell to install Wrapper, then use a **Linux terminal** to run it.
The host is your WSL 2 distribution. Wrapper runs Linux programs there,
not an existing PowerShell or Command Prompt session.

## Requirements

Use Windows 11 or Windows 10 version 2004 (build 19041) or newer on x64 or
ARM64. Choose a distribution with glibc 2.34 or newer, such as Ubuntu 22.04+
or Debian 12+. It needs `curl` and `ca-certificates`.

In PowerShell, check the **VERSION** column:

```powershell
wsl --list --verbose
```

If your distribution says `2`, continue to [installation](#install-options).
If you don't have a distribution, install Ubuntu:

```powershell
wsl --install -d Ubuntu
```

Windows may ask for administrator approval and a restart. Open Ubuntu once
to create your Linux user. For an existing WSL 1 distribution, back up your
work before [converting it to WSL 2](https://learn.microsoft.com/windows/wsl/basic-commands#set-wsl-version-to-1-or-2).

## Install options

Choose [PowerShell](#install-from-powershell) or [the WSL shell](#install-from-the-wsl-shell).
Both use the same Linux installer. If you manage the machine with APT or
DNF, [install a Linux package](#package-managers) instead.

## Install from PowerShell

In Windows PowerShell 5.1 or PowerShell 7, as your normal Windows user:

```powershell
irm https://wrapper.sh/install.ps1 | iex
```

The script chooses your default WSL 2 distribution when possible. It skips
Docker Desktop's internal distributions. It checks the Linux tools, runs
the [checksum-verified installer](installation.md#install-script) inside WSL,
and verifies the resulting binary with `--version`.

Look for `Verified:` and the Linux path to `wrapper`. No Windows executable
is installed. The script doesn't edit your PowerShell profile, change the
execution policy, or run `sudo`.

### Select a distribution

To inspect the installer or choose a different distribution, download the
script first:

```powershell
irm https://wrapper.sh/install.ps1 -OutFile wrapper-install.ps1
notepad wrapper-install.ps1
```

After review, use the exact distribution name from `wsl --list --verbose`.
`-Check` checks prerequisites without installing:

```powershell
$installer = [scriptblock]::Create((Get-Content -Raw .\wrapper-install.ps1))
& $installer -Distro Ubuntu-24.04 -Check
```

To install, run `& $installer -Distro Ubuntu-24.04`. Add `-Version v0.3.0`
to pin a release. The installer also accepts `$env:WRAPPER_WSL_DISTRO` and
`$env:WRAPPER_VERSION`.

## Install from the WSL shell

If you're already in the distribution you want to use, run:

```bash
curl -fsSL https://wrapper.sh/install | bash
```

## Package managers

Run the [APT](installation.md#debian-and-ubuntu), [DNF](installation.md#fedora-and-rhel),
or [Homebrew](installation.md#homebrew) commands **inside WSL**. For downloaded
packages, open the folder containing both the package and
`linux-packages-checksums.txt` in the Linux shell. A Windows Downloads
folder is usually under `/mnt/c/Users/<name>/Downloads`.

You can also [build from source](installation.md#build-from-source) with Rust
and a C compiler installed in the distribution. Use a checkout in your Linux
home directory.

## Start a session

Open a **new tab for the same distribution** in Windows Terminal:

```bash
command -v wrapper
wrapper --version
wrapper run -- sh
```

Open another tab for the same distribution and Linux user. Run
`wrapper attach` to [join the local session](local-attach.md). If this works
but a phone can't connect, the CLI is installed. Check the network below.

To share, press `Ctrl+\` then `s` in the original tab and run `wrapper pair`
in an unshared tab. Or start a fresh shared shell with `wrapper share`.
You can also start it from PowerShell using the exact command printed by
the installer. For example, for Linux user `alice`:

```powershell
wsl -d Ubuntu --cd '~' --exec '/home/alice/.wrapper/bin/wrapper' share
```

For APT or DNF, substitute `/usr/bin/wrapper`. Keep Windows awake and WSL
running. Shutting down the distribution ends all its sessions.

## Network

WSL 2's default NAT usually gives the distribution an address your phone
can't reach, even on the same Wi-Fi. Run `wrapper gateway status` inside WSL
while sharing to see the addresses included in a pairing link.

Choose a path, then generate a fresh pairing link:

- **Private network:** run Tailscale's Linux client inside the distribution
  and connect the viewer to the same network. Tailscale for Windows alone
  doesn't forward the connection into WSL.
- **Temporary tunnel:** run `wrapper remote on` inside WSL. Check
  [`wrapper remote status`](../reference/transports.md#cloudflare-quick-tunnel)
  while the gateway runs. Wait until the new address is available.
- **Direct LAN:** Windows 11 22H2 or later supports mirrored networking.
  Follow the steps below.

### Mirrored networking

Add the setting to `%UserProfile%\.wslconfig` in Windows. Reuse the existing
`[wsl2]` section if you have one.

```ini
[wsl2]
networkingMode=mirrored
```

**Save your work in all distributions first.** Run `wsl --shutdown` in
PowerShell, then reopen the distribution. Hyper-V's firewall may still
block inbound connections.
Follow [Microsoft's WSL networking guide](https://learn.microsoft.com/windows/wsl/networking#mirrored-mode-networking)
to allow only the gateway port (TCP 9727 by default) from trusted devices.
Do not open all inbound traffic. The installer never changes firewall rules.

## Update

Rerun the installer for the **same distribution** or
[update with your original package manager](installation.md#update).
Check `wrapper --version` inside WSL. Each distribution has its own copy,
settings, and pairings.

## Uninstall

For the script installation, inside the distribution, run `wrapper uninstall`
if you previously ran `wrapper install`. Check `which -a wrapper` and remove
only the local-first executable (`~/.wrapper/bin/wrapper` by default).

Keep the directory and its profile entry if you use [Wrapper Classic](classic.md).
Otherwise, remove the `~/.wrapper/bin` line from your shell profile, usually
`~/.bashrc`. For other package managers or to remove local data, see
[Uninstall](installation.md#uninstall).

On Windows, undo only what you added yourself: the `networkingMode` line in
`.wslconfig` and any firewall rule you created specifically for Wrapper.

Do not run `wsl --unregister` just to remove Wrapper. It deletes the whole
distribution and every file in it.

## Troubleshooting

| Message or symptom | What to do |
| ------------------ | ---------- |
| `WSL is not installed` | Run `wsl --install -d Ubuntu`, restart if asked, open Ubuntu once |
| `runs on WSL 1` | `wsl --set-version <name> 2` |
| `several others can` | Pass `-Distro <name>`. `wsl --list --verbose` shows the names |
| `is missing: curl` | Run the package command that the script prints, inside the distribution |
| `does not run in this distribution` | Use a distribution with glibc 2.34 or newer, such as Ubuntu 22.04 or newer |
| `could not download` | Check DNS, VPN, and `https_proxy` inside the distribution |
| `irm` fails on an old Windows 10 | Update Windows, or install from the WSL shell instead |
| `wrapper` not found in PowerShell | Open the Linux distribution or use the installer's `wsl --exec` command. |
| Phone cannot pair | Check the [WSL network](#network) and [gateway addresses](../troubleshooting.md#a-device-cannot-connect). |

If your company uses a proxy, check `https_proxy` inside WSL. The installer
needs `wrapper.sh`, GitHub release downloads, and `api.github.com` to resolve
the latest tag.
