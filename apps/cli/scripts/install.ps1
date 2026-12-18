# Install Wrapper on Windows inside a WSL 2 Linux distribution.
#
#   irm https://wrapper.sh/install.ps1 | iex
#   & ([scriptblock]::Create((irm https://wrapper.sh/install.ps1))) -Check -Distro Ubuntu
#
# Wrapper hosts sessions on Unix PTYs, so there is no native Windows build. This
# script needs no administrator rights and changes nothing on Windows. It runs
# the canonical Linux installer, https://wrapper.sh/install, inside the chosen
# distribution. That installer verifies the release checksum before it writes
# ~/.wrapper/bin/wrapper and the PATH line in the Linux shell profile.
#
# Options: -Distro <name> (or $env:WRAPPER_WSL_DISTRO), -Version <tag> (or
# $env:WRAPPER_VERSION), -Check to verify the setup without installing.
# Keep this file ASCII: Windows PowerShell 5.1 reads BOM-less files as ANSI.

function Write-WrapperLine {
    param([string]$Text = '', [string]$Color = '')
    if ($Color) { Write-Host $Text -ForegroundColor $Color } else { Write-Host $Text }
}

function Stop-WrapperInstall {
    param([string]$Reason, [string[]]$Help = @())
    Write-WrapperLine
    Write-WrapperLine "wrapper installer: $Reason" 'Red'
    foreach ($line in $Help) { Write-WrapperLine $line }
    throw $Reason
}

function Test-WrapperWindowsHost {
    [System.Environment]::OSVersion.Platform -eq [System.PlatformID]::Win32NT
}

function Get-WrapperWslPath {
    $root = $env:SystemRoot
    if (-not $root) { return $null }
    $candidates = @()
    # 32-bit PowerShell sees SysWOW64 as System32, which has no wsl.exe.
    if ([System.Environment]::Is64BitOperatingSystem -and -not [System.Environment]::Is64BitProcess) {
        $candidates += Join-Path $root 'Sysnative\wsl.exe'
    }
    $candidates += Join-Path $root 'System32\wsl.exe'
    if ($env:ProgramW6432) { $candidates += Join-Path $env:ProgramW6432 'WSL\wsl.exe' }
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) { return $candidate }
    }
    $null
}

# Quote for CommandLineToArgvW so Windows PowerShell 5.1 and PowerShell 7 pass
# identical arguments regardless of $PSNativeCommandArgumentPassing.
function ConvertTo-WrapperCommandLine {
    param([string[]]$Arguments)
    $quoted = foreach ($argument in $Arguments) {
        if ($argument.Length -gt 0 -and $argument -notmatch '[\s"]') {
            $argument
            continue
        }
        $builder = New-Object System.Text.StringBuilder
        [void]$builder.Append('"')
        $slashes = 0
        foreach ($char in $argument.ToCharArray()) {
            if ($char -eq [char]'\') {
                $slashes++
                continue
            }
            if ($char -eq [char]'"') {
                [void]$builder.Append([char]'\', 2 * $slashes + 1)
            } elseif ($slashes -gt 0) {
                [void]$builder.Append([char]'\', $slashes)
            }
            [void]$builder.Append($char)
            $slashes = 0
        }
        if ($slashes -gt 0) { [void]$builder.Append([char]'\', 2 * $slashes) }
        [void]$builder.Append('"')
        $builder.ToString()
    }
    @($quoted) -join ' '
}

# wsl.exe prints UTF-16LE unless it honors WSL_UTF8=1, so detect the encoding.
function ConvertFrom-WrapperOutput {
    param([byte[]]$Bytes)
    if ($null -eq $Bytes -or $Bytes.Length -eq 0) { return '' }
    $zeros = 0
    for ($i = 1; $i -lt $Bytes.Length; $i += 2) {
        if ($Bytes[$i] -eq 0) { $zeros++ }
    }
    if ($zeros * 4 -ge $Bytes.Length) {
        $text = [System.Text.Encoding]::Unicode.GetString($Bytes)
    } else {
        $text = [System.Text.Encoding]::UTF8.GetString($Bytes)
    }
    $text.Replace([string][char]0, '').Replace([string][char]0xFEFF, '')
}

function Invoke-WrapperProcess {
    param([string]$FilePath, [string[]]$Arguments, [switch]$Capture)
    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = $FilePath
    $info.Arguments = ConvertTo-WrapperCommandLine $Arguments
    $info.UseShellExecute = $false
    $info.EnvironmentVariables['WSL_UTF8'] = '1'
    if ($Capture) {
        $info.RedirectStandardOutput = $true
        $info.RedirectStandardError = $true
    }
    $process = [System.Diagnostics.Process]::Start($info)
    try {
        $output = ''
        if ($Capture) {
            $stderr = New-Object System.IO.MemoryStream
            $stdout = New-Object System.IO.MemoryStream
            $pending = $process.StandardError.BaseStream.CopyToAsync($stderr)
            $process.StandardOutput.BaseStream.CopyTo($stdout)
            $pending.Wait()
            $output = (ConvertFrom-WrapperOutput $stdout.ToArray()) + (ConvertFrom-WrapperOutput $stderr.ToArray())
        }
        $process.WaitForExit()
        [pscustomobject]@{ ExitCode = $process.ExitCode; Output = $output }
    } finally {
        $process.Dispose()
    }
}

function ConvertFrom-WrapperWslList {
    param([string]$Text)
    $distros = @()
    foreach ($line in ($Text -split "`r?`n")) {
        if ($line -match '^\s*(\*)?\s*([A-Za-z0-9._-]+)\s+(\S.*?)\s+([12])\s*$') {
            $distros += [pscustomobject]@{
                Name    = $Matches[2]
                State   = $Matches[3]
                Version = [int]$Matches[4]
                Default = [bool]$Matches[1]
            }
        }
    }
    $distros
}

function Test-WrapperToolDistro {
    param([string]$Name)
    $Name -match '^(docker-desktop|rancher-desktop)(-data)?$'
}

function Select-WrapperDistro {
    param([object[]]$Distros, [string]$Requested)
    $names = @($Distros | ForEach-Object { '  ' + $_.Name + ' (WSL ' + $_.Version + ')' })
    $pick = @(
        'Choose one with:'
        '  & ([scriptblock]::Create((irm https://wrapper.sh/install.ps1))) -Distro <name>'
    )
    if ($Requested) {
        $match = @($Distros | Where-Object { $_.Name -eq $Requested })
        if ($match.Count -eq 0) {
            Stop-WrapperInstall "WSL has no distribution named '$Requested'." (@('Installed distributions:') + $names + @('Install Ubuntu with: wsl --install -d Ubuntu'))
        }
        $chosen = $match[0]
    } else {
        $linux = @($Distros | Where-Object { -not (Test-WrapperToolDistro $_.Name) })
        $usable = @($linux | Where-Object { $_.Version -eq 2 })
        $default = @($usable | Where-Object { $_.Default })
        if ($default.Count -eq 1) {
            $chosen = $default[0]
        } elseif ($usable.Count -eq 1) {
            $chosen = $usable[0]
        } elseif ($usable.Count -gt 1) {
            Stop-WrapperInstall 'the default WSL distribution cannot host Wrapper, and several others can.' (@('Installed distributions:') + $names + $pick)
        } elseif ($linux.Count -gt 0) {
            $chosen = @($linux | Where-Object { $_.Default }) + $linux | Select-Object -First 1
        } else {
            Stop-WrapperInstall 'no WSL 2 Linux distribution is installed.' @(
                'Install Ubuntu, open it once to create your Linux user, then run this again:'
                '  wsl --install -d Ubuntu'
            )
        }
    }
    if ($chosen.Version -ne 2) {
        Stop-WrapperInstall "$($chosen.Name) runs on WSL 1. Wrapper needs WSL 2." @(
            'Convert it (Windows may ask to enable the Virtual Machine Platform):'
            "  wsl --set-version $($chosen.Name) 2"
        )
    }
    $chosen
}

function ConvertTo-WrapperShellScript {
    param([string]$Script)
    $Script.Replace("`r`n", "`n")
}

function Get-WrapperProbeScript {
    ConvertTo-WrapperShellScript @'
printf 'wsl_probe=1\n'
printf 'arch=%s\n' "$(uname -m 2>/dev/null)"
printf 'user=%s\n' "$(id -un 2>/dev/null)"
printf 'uid=%s\n' "$(id -u 2>/dev/null)"
if [ -r /etc/os-release ]; then
  (. /etc/os-release && printf 'os_id=%s\nos_like=%s\nos_name=%s\n' "${ID:-}" "${ID_LIKE:-}" "${PRETTY_NAME:-}")
fi
missing=
for c in bash curl tar gzip grep sed uname mktemp mkdir chmod mv rm head; do
  command -v "$c" >/dev/null 2>&1 || missing="$missing $c"
done
command -v sha256sum >/dev/null 2>&1 || command -v shasum >/dev/null 2>&1 || missing="$missing sha256sum"
printf 'missing=%s\n' "${missing# }"
if command -v getconf >/dev/null 2>&1 && libc=$(getconf GNU_LIBC_VERSION 2>/dev/null); then
  printf 'glibc=%s\n' "${libc#glibc }"
fi
if command -v wslinfo >/dev/null 2>&1; then
  printf 'network=%s\n' "$(wslinfo --networking-mode 2>/dev/null)"
fi
bin="${WRAPPER_INSTALL_DIR:-$HOME/.wrapper}/bin/wrapper"
printf 'bin=%s\n' "$bin"
if [ -x "$bin" ]; then
  printf 'installed=%s\n' "$("$bin" --version </dev/null 2>/dev/null | head -n 1)"
fi
'@
}

function Get-WrapperInstallScript {
    ConvertTo-WrapperShellScript @'
set -eu
version=$1
url=https://wrapper.sh/install
cd "$HOME"
script=$(mktemp "${TMPDIR:-/tmp}/wrapper-install.XXXXXX")
trap 'rm -f "$script"' EXIT
trap 'exit 130' HUP INT TERM
if ! curl --proto '=https' --tlsv1.2 --fail --silent --show-error --location --retry 2 "$url" -o "$script" </dev/null; then
  echo "wrapper installer: could not download $url inside WSL." >&2
  echo "Check DNS, the https_proxy variable and ca-certificates in this distribution." >&2
  exit 1
fi
first=
IFS= read -r first <"$script" || :
if [ "$first" != '#!/usr/bin/env bash' ]; then
  echo "wrapper installer: $url did not return the Wrapper install script." >&2
  exit 1
fi
WRAPPER_VERSION=$version bash "$script" </dev/null
bin="${WRAPPER_INSTALL_DIR:-$HOME/.wrapper}/bin/wrapper"
if ! installed=$("$bin" --version </dev/null); then
  echo "wrapper installer: $bin was installed but does not run in this distribution." >&2
  echo "The Linux build needs glibc 2.34 or newer, for example Ubuntu 22.04 or Debian 12." >&2
  exit 3
fi
echo "Verified: $bin --version prints $installed"
'@
}

# The script travels as base64 so no quotes or newlines cross the Windows
# command line. Both values are safe unquoted: [A-Za-z0-9+/=] and a checked tag.
function Get-WrapperWslArgumentList {
    param([string]$Distro, [string]$Script, [string[]]$ScriptArguments = @())
    $encoded = [System.Convert]::ToBase64String([System.Text.Encoding]::UTF8.GetBytes($Script))
    # Without pipefail, a failed decode must still make the inner sh fail.
    $command = '{ printf %s $1 | base64 -d || echo exit 125; } | sh -s -- ' + (@($ScriptArguments) -join ' ')
    @('--distribution', $Distro, '--exec', 'sh', '-c', $command.TrimEnd(), 'wrapper-install', $encoded)
}

function ConvertFrom-WrapperProbe {
    param([string]$Text)
    $values = @{}
    foreach ($line in ($Text -split "`r?`n")) {
        $index = $line.IndexOf('=')
        if ($index -gt 0) { $values[$line.Substring(0, $index)] = $line.Substring($index + 1).Trim() }
    }
    $values
}

function Get-WrapperPackageHint {
    param([hashtable]$Probe, [string[]]$Missing)
    $packages = @()
    foreach ($command in $Missing) {
        if ($command -in @('bash', 'curl', 'tar', 'gzip', 'grep', 'sed')) { $package = $command } else { $package = 'coreutils' }
        if ($packages -notcontains $package) { $packages += $package }
    }
    $family = ' ' + $Probe['os_id'] + ' ' + $Probe['os_like'] + ' '
    $list = $packages -join ' '
    if ($family -match ' (debian|ubuntu) ') { return "sudo apt-get update && sudo apt-get install -y $list ca-certificates" }
    if ($family -match ' (fedora|rhel|centos) ') { return "sudo dnf install -y $list" }
    if ($family -match ' (suse|opensuse)') { return "sudo zypper install -y $list" }
    if ($family -match ' arch ') { return "sudo pacman -S --needed $list" }
    if ($family -match ' alpine ') { return "sudo apk add $list" }
    "Install with your distribution's package manager: $list"
}

function Install-WrapperWsl {
    [CmdletBinding()]
    param(
        [string]$Distro = $env:WRAPPER_WSL_DISTRO,
        [string]$Version = $env:WRAPPER_VERSION,
        [switch]$Check
    )
    Set-StrictMode -Version 2.0
    $ErrorActionPreference = 'Stop'
    try {
        if (-not (Test-WrapperWindowsHost)) {
            Stop-WrapperInstall 'this installer is for Windows.' @('On macOS or Linux run: curl -fsSL https://wrapper.sh/install | bash')
        }
        if ($Host.Name -eq 'Windows PowerShell ISE Host') {
            Stop-WrapperInstall 'PowerShell ISE cannot show the Linux installer.' @('Run this from Windows Terminal or a PowerShell window.')
        }
        if (-not $Version) { $Version = 'latest' }
        if ($Version -cnotmatch '^(latest|v?[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.-]+)?)$') {
            Stop-WrapperInstall "invalid Wrapper version '$Version'." @('Use latest or a release tag such as v0.3.0.')
        }
        if ($Version -cmatch '^v?0\.[012]\.') {
            Stop-WrapperInstall "$Version is Wrapper Classic (deprecated)." @('See https://docs.wrapper.sh/guides/classic.html for Classic downloads or direct pairing.')
        }
        if ($Distro -and $Distro -notmatch '^[A-Za-z0-9._-]+$') {
            Stop-WrapperInstall "invalid WSL distribution name '$Distro'." @('Run wsl --list --verbose to see the names.')
        }

        $wsl = Get-WrapperWslPath
        if (-not $wsl) {
            Stop-WrapperInstall 'WSL is not installed.' @(
                'Wrapper runs inside WSL 2 on Windows. Install WSL and Ubuntu (Windows asks'
                'for administrator approval and may restart), open Ubuntu once, then run this again:'
                '  wsl --install -d Ubuntu'
                'This needs Windows 10 version 2004 (build 19041) or newer, or Windows 11.'
            )
        }

        $list = Invoke-WrapperProcess $wsl @('--list', '--verbose') -Capture
        $distros = @(ConvertFrom-WrapperWslList $list.Output)
        if ($distros.Count -eq 0) {
            $help = @(
                'Install or repair WSL and Ubuntu, open Ubuntu once, then run this again:'
                '  wsl --install -d Ubuntu'
                'If WSL is installed but outdated, update it with: wsl --update'
            )
            $detail = $list.Output.Trim()
            if ($detail) { $help += @('', 'wsl --list --verbose said:', $detail) }
            Stop-WrapperInstall 'no WSL 2 Linux distribution is available.' $help
        }
        $chosen = Select-WrapperDistro $distros $Distro
        $name = $chosen.Name

        $probeRun = Invoke-WrapperProcess $wsl (Get-WrapperWslArgumentList $name (Get-WrapperProbeScript)) -Capture
        $probe = ConvertFrom-WrapperProbe $probeRun.Output
        if ($probeRun.ExitCode -ne 0 -or $probe['wsl_probe'] -ne '1') {
            $help = @("Open it with 'wsl -d $name' and check that it starts.", 'It needs sh and base64 (coreutils).')
            $detail = $probeRun.Output.Trim()
            if ($detail) { $help += @('', 'Output:', $detail) }
            Stop-WrapperInstall "could not run a command in $name." $help
        }
        if ($probe['arch'] -notin @('x86_64', 'amd64', 'aarch64', 'arm64')) {
            Stop-WrapperInstall "$name reports machine '$($probe['arch'])'. Wrapper supports x86_64 and arm64."
        }
        $missing = @(([string]$probe['missing']).Split(' ') | Where-Object { $_ })
        if ($missing.Count -gt 0) {
            Stop-WrapperInstall "$name is missing: $($missing -join ', ')." @(
                "Install them inside $name, then run this again:"
                '  ' + (Get-WrapperPackageHint $probe $missing)
            )
        }

        $os = $probe['os_name']
        if (-not $os) { $os = 'Linux' }
        Write-WrapperLine "WSL distribution: $name (WSL 2, $os, $($probe['arch']))"
        Write-WrapperLine "Linux user:       $($probe['user'])"
        if ($probe['installed']) { Write-WrapperLine "Current Wrapper:  $($probe['installed'])" }
        if ($probe['uid'] -eq '0') {
            Write-WrapperLine "Note: $name logs in as root, so Wrapper installs for root. Open the distribution once to create your user, or set its default user." 'Yellow'
        }
        $glibc = $probe['glibc']
        if (-not $glibc) {
            Write-WrapperLine "Note: $name does not report glibc. The Linux build needs glibc 2.34 or newer." 'Yellow'
        } elseif ($glibc -match '^([0-9]+)\.([0-9]+)' -and ([int]$Matches[1] -lt 2 -or ([int]$Matches[1] -eq 2 -and [int]$Matches[2] -lt 34))) {
            Write-WrapperLine "Note: $name has glibc $glibc. The Linux build needs glibc 2.34 or newer, for example Ubuntu 22.04." 'Yellow'
        }

        if ($Check) {
            Write-WrapperLine
            Write-WrapperLine "Ready. Running without -Check installs Wrapper $Version in $name from https://wrapper.sh/install." 'Green'
            return
        }

        Write-WrapperLine "Running https://wrapper.sh/install inside $name"
        Write-WrapperLine
        $run = Invoke-WrapperProcess $wsl (Get-WrapperWslArgumentList $name (Get-WrapperInstallScript) @($Version))
        if ($run.ExitCode -ne 0) {
            Stop-WrapperInstall "the Linux installer exited with code $($run.ExitCode) in $name." @('Nothing on Windows was changed. See the messages above.')
        }

        # --exec takes a literal Linux path; neither shell should expand ~.
        $bin = "'" + $probe['bin'].Replace("'", "''") + "'"
        Write-WrapperLine
        Write-WrapperLine "Wrapper is installed in $name. Windows itself was not changed." 'Green'
        Write-WrapperLine 'Start a shared session from a new WSL terminal:'
        Write-WrapperLine "  wsl -d $name --cd '~'"
        Write-WrapperLine '  wrapper share'
        Write-WrapperLine 'Or directly from PowerShell:'
        Write-WrapperLine "  wsl -d $name --cd '~' --exec $bin share"
        Write-WrapperLine
        if ($probe['network'] -eq 'mirrored') {
            Write-WrapperLine 'Mirrored networking is on. For pairing over your local network, allow inbound TCP 9727 in the Hyper-V firewall.'
        } else {
            Write-WrapperLine 'WSL 2 uses NAT networking here, so phones on your Wi-Fi cannot reach Wrapper directly.'
            Write-WrapperLine "Use Tailscale inside $name, the optional tunnel (wrapper remote on), or mirrored networking."
        }
        Write-WrapperLine 'See https://docs.wrapper.sh/guides/windows.html'
    } catch {
        $prefix = 'Wrapper was not installed: '
        if ($Check) { $prefix = 'Wrapper check failed: ' }
        $record = New-Object System.Management.Automation.ErrorRecord (
            (New-Object System.Exception ($prefix + $_.Exception.Message)),
            'WrapperInstallFailed',
            [System.Management.Automation.ErrorCategory]::NotInstalled,
            $null
        )
        # throw ends a -File run with exit code 1; ThrowTerminatingError would not.
        throw $record
    }
}

Install-WrapperWsl @args
