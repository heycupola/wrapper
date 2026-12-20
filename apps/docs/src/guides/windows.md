# Windows with WSL 2

Wrapper runs sessions on Unix pseudo-terminals, so there is no native Windows
build. On Windows it runs inside a WSL 2 Linux distribution, such as Ubuntu. It
shares that distribution's Linux shell. It cannot share PowerShell, Command
Prompt, or other Windows console programs.

## Requirements

- Windows 11, or Windows 10 version 2004 (build 19041) or newer, on x64 or ARM64
- WSL 2 with a Linux distribution. The Linux build needs glibc 2.34 or newer,
  for example Ubuntu 22.04 or newer, or Debian 12 or newer.
- `curl` and `ca-certificates` in the distribution

If WSL is not installed yet, run this once. Windows asks for administrator
approval and may restart:

```powershell
wsl --install -d Ubuntu
```

Open Ubuntu from the Start menu once to create your Linux user.

## Install options

Windows support means WSL 2 only. There is no native Windows build or store
package. Inside the distribution, in this order:

**Now:**

1. [Build from source](installation.md#build-from-source). Install
   `build-essential` and Rust in the distribution first, and keep the checkout
   in your Linux home, not under `/mnt/c`.
2. A verified `.deb`, `.rpm` or archive. See [Package managers](#package-managers).

**After the first verified local-first release:**

3. [The PowerShell installer](#install-from-powershell).
4. [The Linux installer from the WSL shell](#install-from-the-wsl-shell).
5. [Homebrew](installation.md#homebrew) in WSL, once the tap is updated.
   Today it installs [Wrapper Classic](classic.md) v0.2.4.

## Install from PowerShell

> [!NOTE]
> Available after the first verified local-first release. Until then, use an
> option that [works now](#install-options).

In Windows Terminal or a PowerShell window, as your normal user:

```powershell
irm https://wrapper.sh/install.ps1 | iex
```

The script works in Windows PowerShell 5.1 and PowerShell 7. It:

1. Finds `wsl.exe` and lists your distributions with `wsl --list --verbose`.
2. Picks the default distribution if it uses WSL 2. Docker Desktop's internal
   distributions are skipped.
3. Checks the distribution for the tools the Linux installer needs and prints
   the package command if one is missing. It does not run `sudo`.
4. Runs `https://wrapper.sh/install` inside the distribution. That is the same
   script as on Linux: it checks the release's SHA-256 and installs
   `~/.wrapper/bin/wrapper`.
5. Runs `wrapper --version` inside the distribution to make sure it works.

It does not need administrator rights, change the execution policy, or edit
your PowerShell profile. It downloads nothing on the Windows side. Inside the
distribution, the Linux installer adds `~/.wrapper/bin` to `PATH` in your
shell profile, as described in [Installation](installation.md#install-script).

To pick a distribution or a version, or to check without installing:

```powershell
& ([scriptblock]::Create((irm https://wrapper.sh/install.ps1))) -Check
& ([scriptblock]::Create((irm https://wrapper.sh/install.ps1))) -Distro Ubuntu-24.04
& ([scriptblock]::Create((irm https://wrapper.sh/install.ps1))) -Version v0.3.0
```

`$env:WRAPPER_WSL_DISTRO` and `$env:WRAPPER_VERSION` work too. To read the
script before you run it:

```powershell
irm https://wrapper.sh/install.ps1 -OutFile wrapper-install.ps1
notepad wrapper-install.ps1
& ([scriptblock]::Create((Get-Content -Raw .\wrapper-install.ps1))) -Check
```

## Install from the WSL shell

Available after the first verified local-first release. Then you can also
skip PowerShell. Open your distribution and run the Linux installer:

```bash
curl -fsSL https://wrapper.sh/install | bash
```

## Package managers

Use the package manager **inside your distribution**. The `.deb` and `.rpm`
are standalone files from a verified build, not a repository. For Ubuntu,
download the `.deb` and `linux-packages-checksums.txt` together. From WSL,
change to their folder (e.g. `/mnt/c/Users/YourName/Downloads`) and follow the
[APT instructions](installation.md#debian-and-ubuntu). Fedora users can use
the [RPM with DNF](installation.md#fedora-and-rhel) instead. A verified
archive works too: see [Manual installation](installation.md#manual-installation).

[Homebrew](installation.md#homebrew) in WSL installs Classic v0.2.4 until the
local-first release is in the tap. There is no native WinGet, Scoop or
Chocolatey package.

## Start a session

Open a new WSL terminal so that the `PATH` change applies, then share:

```bash
wrapper share
```

Or use the command the installer printed, including the absolute Linux
path. For example, for the Linux user `alice`:

```powershell
wsl -d Ubuntu --cd '~' --exec '/home/alice/.wrapper/bin/wrapper' share
```

For APT or DNF use `wsl -d Ubuntu --cd '~' --exec /usr/bin/wrapper share`
with the distribution name from `wsl --list --verbose`.

Use Windows Terminal, the default on Windows 11. It draws the pairing QR code
correctly. `wrapper attach` works from another WSL tab, but not from a Windows
program.

The session runs in the distribution. It ends when the distribution stops, for
example after `wsl --shutdown`, a restart, or a WSL update. While Windows
sleeps, devices cannot reach it.

## Network

The gateway runs inside WSL. With WSL's default NAT networking, the
distribution has its own private address behind Windows. Your phone or another
computer on the same Wi-Fi cannot reach that address, so pairing over the local
network fails. `wrapper gateway status` lists the addresses that Wrapper
offers.

Choose one path:

- **Tailscale inside the distribution (recommended).** Install Tailscale's
  Linux client in the distribution and sign in. Wrapper finds the Tailscale
  address by itself. Tailscale for Windows alone does not forward connections
  into WSL.
- **Cloudflare quick tunnel.** Run `wrapper remote on` in the distribution.
  The tunnel connects out, so NAT is no problem. See
  [Connection paths](../reference/transports.md#cloudflare-quick-tunnel).
- **Mirrored networking**, on Windows 11 22H2 or newer. WSL then uses the
  Windows network interfaces, and devices on your network can connect directly.

To use mirrored networking, add this to `%UserProfile%\.wslconfig`:

```ini
[wsl2]
networkingMode=mirrored
```

Save work in all distributions before running `wsl --shutdown`, then reopen
the distribution. Hyper-V's firewall may still block inbound connections.
Follow [Microsoft's WSL networking guide](https://learn.microsoft.com/windows/wsl/networking#mirrored-mode-networking)
to allow only the gateway port (TCP 9727 by default) from trusted devices.
Do not open all inbound traffic. The installer never changes firewall rules.

During installation, the distribution connects to `wrapper.sh`,
`api.github.com` (only to look up the latest release), and GitHub release
downloads. If Windows uses a proxy, set `https_proxy` in the distribution, or
set `autoProxy=true` under `[wsl2]` on Windows 11 22H2 or newer.

## Update

Use the same method you installed with. From source, pull and run
`cargo install --locked --path apps/cli` again. For APT or DNF, install the
newer package file. After the first verified release, run the PowerShell
command or the Linux installer again, or `brew upgrade heycupola/tap/wrapper`.
Running sessions keep the old version until they exit.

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
| Phone cannot pair | See [Network](#network) |
