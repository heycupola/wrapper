# Tests apps/cli/scripts/install.ps1 against a fake wsl.exe. Needs no WSL,
# network or administrator rights, and writes only to a temporary directory.
#
#   pwsh -NoProfile -File packaging/windows/test-install.ps1
#   powershell -NoProfile -File packaging/windows/test-install.ps1
#
# On Windows the fake is FakeWsl.cs, compiled with the .NET Framework csc.exe,
# to check real argument passing. On macOS and Linux the fake runs the
# generated shell scripts and the real install.sh against a local release.
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$installer = Join-Path $root 'apps/cli/scripts/install.ps1'
$onWindows = [System.Environment]::OSVersion.Platform -eq [System.PlatformID]::Win32NT
$script:failures = 0
$script:passes = 0

function Assert-True {
    param([bool]$Condition, [string]$Name, [string]$Detail = '')
    if ($Condition) {
        $script:passes++
    } else {
        $script:failures++
        Write-Host "FAIL: $Name" -ForegroundColor Red
        if ($Detail) { Write-Host $Detail }
    }
}

function Assert-Equal {
    param($Actual, $Expected, [string]$Name)
    $a = @($Actual) -join "`n"
    $e = @($Expected) -join "`n"
    Assert-True ($a -ceq $e) $Name "expected:`n$e`nactual:`n$a"
}

function Import-InstallerFunctions {
    param([string]$Text)
    $tokens = $null
    $errors = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseInput($Text, [ref]$tokens, [ref]$errors)
    if (@($errors).Count -gt 0) { throw "install.ps1 does not parse: $($errors | Out-String)" }
    $ast
}

# --- Structure: under irm | iex the script must only define functions and call one.
$text = [System.IO.File]::ReadAllText($installer)
$ast = Import-InstallerFunctions $text
$statements = @($ast.EndBlock.Statements)
$functions = @($statements | Where-Object { $_ -is [System.Management.Automation.Language.FunctionDefinitionAst] })
Assert-Equal $statements[-1].Extent.Text 'Install-WrapperWsl @args' 'last statement runs the installer'
Assert-Equal ($statements.Count - $functions.Count) 1 'no top-level state leaks into an iex session'
Assert-True ($null -eq $ast.ParamBlock) 'no script param block leaks typed variables'
Assert-True (-not [regex]::IsMatch($text, '[^\x09\x0A\x0D\x20-\x7E]')) 'install.ps1 is ASCII for Windows PowerShell 5.1'
foreach ($function in $functions) { . ([scriptblock]::Create($function.Extent.Text)) }

$crlf = Import-InstallerFunctions ($text.Replace("`r`n", "`n").Replace("`n", "`r`n"))
$fromCrlf = & {
    foreach ($function in @($crlf.EndBlock.Statements | Where-Object { $_ -is [System.Management.Automation.Language.FunctionDefinitionAst] })) {
        . ([scriptblock]::Create($function.Extent.Text))
    }
    (Get-WrapperProbeScript) + (Get-WrapperInstallScript)
}
Assert-True (-not $fromCrlf.Contains("`r")) 'a CRLF checkout still sends LF-only shell scripts'

# --- Pure helpers
Assert-Equal (Test-WrapperWindowsHost) $onWindows 'detects the host OS'
$quoting = @(
    @('plain', 'plain'),
    @('', '""'),
    @('two words', '"two words"'),
    @('say "hi"', '"say \"hi\""'),
    @('C:\dir\', 'C:\dir\'),
    @('C:\my dir\', '"C:\my dir\\"'),
    @('a\"b c', '"a\\\"b c"'),
    @("tab`there", "`"tab`there`"")
)
foreach ($case in $quoting) {
    Assert-Equal (ConvertTo-WrapperCommandLine @($case[0])) $case[1] "quotes [$($case[0])]"
}

$utf16 = [System.Text.Encoding]::Unicode.GetPreamble() + [System.Text.Encoding]::Unicode.GetBytes("* Ubuntu  Running  2`r`n")
Assert-Equal (ConvertFrom-WrapperOutput $utf16) "* Ubuntu  Running  2`r`n" 'decodes UTF-16LE output from older wsl.exe'
Assert-Equal (ConvertFrom-WrapperOutput ([System.Text.Encoding]::UTF8.GetBytes("ok`n"))) "ok`n" 'decodes UTF-8 output'

$listed = @(ConvertFrom-WrapperWslList @"
  NAME                   STATUS          VERSION
* Ubuntu-24.04           Wird ausgefuehrt  2
  Debian                 Beendet         1
  docker-desktop         Stopped         2
"@)
Assert-Equal ($listed | ForEach-Object { "$($_.Name)/$($_.Version)/$($_.Default)" }) @('Ubuntu-24.04/2/True', 'Debian/1/False', 'docker-desktop/2/False') 'parses a localized wsl --list --verbose'

$wslArgs = Get-WrapperWslArgumentList 'Ubuntu' "echo 'x'`n" @('v1.2.3')
Assert-Equal $wslArgs[0..5] @('--distribution', 'Ubuntu', '--exec', 'sh', '-c', '{ printf %s $1 | base64 -d || echo exit 125; } | sh -s -- v1.2.3') 'builds the WSL command'
Assert-Equal ([System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String($wslArgs[7]))) "echo 'x'`n" 'encodes the script losslessly'
Assert-True (-not (@($wslArgs) -join '').Contains('"')) 'no double quotes cross the Windows command line'

Assert-Equal (Get-WrapperPackageHint @{ os_id = 'ubuntu'; os_like = 'debian' } @('curl', 'sha256sum')) 'sudo apt-get update && sudo apt-get install -y curl coreutils ca-certificates' 'apt hint'
Assert-Equal (Get-WrapperPackageHint @{ os_id = 'fedora'; os_like = '' } @('tar')) 'sudo dnf install -y tar' 'dnf hint'
Assert-Equal (Get-WrapperPackageHint @{ os_id = 'opensuse-tumbleweed'; os_like = 'opensuse suse' } @('gzip')) 'sudo zypper install -y gzip' 'zypper hint'

# --- Flow with a scripted Invoke-WrapperProcess
$script:realInvoke = ${function:Invoke-WrapperProcess}
$script:realWslPath = ${function:Get-WrapperWslPath}
$script:lines = New-Object System.Collections.Generic.List[string]
$script:calls = New-Object System.Collections.Generic.List[object]
$script:mock = $null
$script:wsl = 'C:\Windows\System32\wsl.exe'
$script:windowsHost = $true

function Write-WrapperLine { param([string]$Text = '', [string]$Color = '') $script:lines.Add($Text) }
function Test-WrapperWindowsHost { $script:windowsHost }
function Get-WrapperWslPath { $script:wsl }
function Invoke-WrapperProcess {
    param([string]$FilePath, [string[]]$Arguments, [switch]$Capture)
    $script:calls.Add([pscustomobject]@{ Arguments = $Arguments; Capture = [bool]$Capture })
    if ($script:mock) { return & $script:mock $Arguments }
    & $script:realInvoke -FilePath $FilePath -Arguments $Arguments -Capture:$Capture
}

function Get-CallKind {
    param([string[]]$Arguments)
    if ($Arguments[0] -eq '--list') { return 'list' }
    $body = [System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String($Arguments[-1]))
    if ($body.Contains('wsl_probe=1')) { 'probe' } else { 'install' }
}

function Invoke-Case {
    param([hashtable]$Parameters = @{})
    $script:lines.Clear()
    $script:calls.Clear()
    $failure = ''
    try { Install-WrapperWsl @Parameters } catch { $failure = $_.Exception.Message }
    [pscustomobject]@{ Error = $failure; Text = ($script:lines -join "`n"); Kinds = @($script:calls | ForEach-Object { Get-CallKind $_.Arguments }) }
}

$goodList = "  NAME            STATE           VERSION`r`n* Ubuntu          Running         2`r`n  docker-desktop  Stopped         2`r`n"
$goodProbe = "wsl_probe=1`narch=x86_64`nuser=alice`nuid=1000`nos_id=ubuntu`nos_like=debian`nos_name=Ubuntu 24.04 LTS`nmissing=`nglibc=2.39`nnetwork=nat`nbin=/home/alice/.wrapper/bin/wrapper`n"
function Set-Responses {
    param([string]$List = $goodList, [int]$ListCode = 0, [string]$Probe = $goodProbe, [int]$ProbeCode = 0, [int]$InstallCode = 0)
    $script:responses = @{
        list    = [pscustomobject]@{ ExitCode = $ListCode; Output = $List }
        probe   = [pscustomobject]@{ ExitCode = $ProbeCode; Output = $Probe }
        install = [pscustomobject]@{ ExitCode = $InstallCode; Output = '' }
    }
}
$script:mock = { param($Arguments) $script:responses[(Get-CallKind $Arguments)] }
$env:WRAPPER_WSL_DISTRO = $null
$env:WRAPPER_VERSION = $null

Set-Responses
$r = Invoke-Case
Assert-Equal $r.Error '' 'installs into the default WSL 2 distribution'
Assert-Equal $r.Kinds @('list', 'probe', 'install') 'lists, probes, then installs'
Assert-Equal $script:calls[2].Arguments[0..5] @('--distribution', 'Ubuntu', '--exec', 'sh', '-c', '{ printf %s $1 | base64 -d || echo exit 125; } | sh -s -- latest') 'runs the installer with the latest tag'
Assert-True (-not $script:calls[2].Capture) 'install output streams to the console'
Assert-True ($r.Text.Contains("wsl -d Ubuntu --cd '~' --exec '/home/alice/.wrapper/bin/wrapper' share")) 'prints how to start from PowerShell' $r.Text
Assert-True ($r.Text.Contains('NAT networking')) 'explains the NAT boundary' $r.Text
$installBody = [System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String($script:calls[2].Arguments[7]))
Assert-True ($installBody.Contains('url=https://wrapper.sh/install') -and $installBody.Contains('WRAPPER_VERSION=$version bash "$script"')) 'downloads only the canonical install script'

$r = Invoke-Case @{ Check = $true }
Assert-Equal $r.Kinds @('list', 'probe') '-Check never installs'
Assert-True ($r.Text.Contains('Ready.')) '-Check reports readiness'

$env:WRAPPER_WSL_DISTRO = 'ubuntu'
$env:WRAPPER_VERSION = '0.3.0'
$r = Invoke-Case
Assert-Equal $script:calls[2].Arguments[1] 'Ubuntu' 'uses the canonical distribution name'
Assert-True ($script:calls[2].Arguments[5].EndsWith('-- 0.3.0')) 'passes WRAPPER_VERSION through'
$env:WRAPPER_WSL_DISTRO = $null
$env:WRAPPER_VERSION = $null

$r = Invoke-Case @{ Version = 'v1; rm -rf ~' }
Assert-True ($r.Error.Contains('invalid Wrapper version') -and $r.Kinds.Count -eq 0) 'rejects a malformed version before running anything'
$r = Invoke-Case @{ Version = 'V1.2.3' }
Assert-True ($r.Error.Contains('invalid Wrapper version')) 'version tags are case-sensitive like install.sh'
foreach ($oldVersion in @('v0.2.4', '0.1.0')) {
    $r = Invoke-Case @{ Version = $oldVersion }
    Assert-True ($r.Error.Contains('Wrapper Classic') -and $r.Kinds.Count -eq 0) 'directs Classic users to the old release before running WSL'
}
$r = Invoke-Case @{ Distro = 'Ubuntu; calc' }
Assert-True ($r.Error.Contains('invalid WSL distribution name') -and $r.Kinds.Count -eq 0) 'rejects a malformed distribution name'

$script:windowsHost = $false
$r = Invoke-Case
Assert-True ($r.Error.Contains('for Windows') -and $r.Kinds.Count -eq 0) 'refuses to run outside Windows'
$script:windowsHost = $true

$script:wsl = $null
$r = Invoke-Case
Assert-True ($r.Error.Contains('WSL is not installed') -and $r.Text.Contains('wsl --install -d Ubuntu')) 'explains how to install WSL'
$script:wsl = 'C:\Windows\System32\wsl.exe'

Set-Responses -List "Windows Subsystem for Linux has no installed distributions.`r`n" -ListCode -1
$r = Invoke-Case
Assert-True ($r.Error.Contains('no WSL 2 Linux distribution is available') -and $r.Text.Contains('has no installed distributions')) 'shows why WSL has no distribution'

Set-Responses -List "* docker-desktop Running 2`n"
$r = Invoke-Case
Assert-True ($r.Error.Contains('no WSL 2 Linux distribution is installed')) 'ignores Docker Desktop'

Set-Responses -List "* Ubuntu Stopped 1`n"
$r = Invoke-Case
Assert-True ($r.Error.Contains('WSL 1') -and $r.Text.Contains('wsl --set-version Ubuntu 2')) 'asks to convert a WSL 1 distribution'

Set-Responses -List "* Debian Stopped 1`n  Ubuntu Stopped 2`n"
$r = Invoke-Case @{ Check = $true }
Assert-True ($r.Error -eq '' -and $r.Text.Contains('Ubuntu (WSL 2')) 'prefers the only WSL 2 distribution over a WSL 1 default'

Set-Responses -List "* docker-desktop Running 2`n  Ubuntu Stopped 2`n  Fedora Stopped 2`n"
$r = Invoke-Case
Assert-True ($r.Error.Contains('several') -and $r.Text.Contains('-Distro <name>')) 'asks which of several distributions to use'
$r = Invoke-Case @{ Distro = 'Arch' }
Assert-True ($r.Error.Contains("no distribution named 'Arch'") -and $r.Text.Contains('Fedora (WSL 2)')) 'lists distributions when the requested one is missing'

Set-Responses -Probe "sh: 1: base64: not found`n" -ProbeCode 125
$r = Invoke-Case
Assert-True ($r.Error.Contains('could not run a command in Ubuntu') -and $r.Text.Contains('base64: not found')) 'reports a distribution that cannot run the probe'

Set-Responses -Probe ($goodProbe.Replace('missing=', 'missing=curl sha256sum'))
$r = Invoke-Case
Assert-True ($r.Error.Contains('missing: curl, sha256sum') -and $r.Text.Contains('sudo apt-get install -y curl coreutils ca-certificates') -and $r.Kinds.Count -eq 2) 'prints the package command for missing tools'

Set-Responses -Probe ($goodProbe.Replace('arch=x86_64', 'arch=i686'))
$r = Invoke-Case
Assert-True ($r.Error.Contains("machine 'i686'")) 'rejects unsupported machines'

Set-Responses -Probe ($goodProbe.Replace('glibc=2.39', 'glibc=2.31').Replace('uid=1000', 'uid=0').Replace('network=nat', 'network=mirrored'))
$r = Invoke-Case
Assert-True ($r.Text.Contains('glibc 2.31') -and $r.Text.Contains('installs for root') -and $r.Text.Contains('Hyper-V firewall')) 'warns about old glibc, root and mirrored networking' $r.Text

Set-Responses -InstallCode 7
$r = Invoke-Case
Assert-True ($r.Error.Contains('exited with code 7') -and $r.Error.StartsWith('Wrapper was not installed')) 'fails when the Linux installer fails'

# --- Real processes against a fake wsl
$temp = Join-Path ([System.IO.Path]::GetTempPath()) ('wrapper-ps1-' + [guid]::NewGuid().ToString('N'))
$fakeDir = Join-Path $temp 'wsl'
[void](New-Item -ItemType Directory -Path $fakeDir)
$env:FAKE_WSL_DIR = $fakeDir
$script:mock = $null

function Read-Calls {
    $raw = [System.Text.Encoding]::UTF8.GetString([System.IO.File]::ReadAllBytes((Join-Path $fakeDir 'calls.log')))
    Remove-Item -LiteralPath (Join-Path $fakeDir 'calls.log')
    $calls = @()
    foreach ($call in ($raw -split ([string][char]30 + [char]0))) {
        if ($call) { $calls += , @($call.TrimEnd([char]0) -split [char]0) }
    }
    , $calls
}

function Write-List {
    param([System.Text.Encoding]$Encoding)
    $bytes = $Encoding.GetPreamble() + $Encoding.GetBytes($goodList)
    [System.IO.File]::WriteAllBytes((Join-Path $fakeDir 'list.bin'), $bytes)
}

try {
    if ($onWindows) {
        $csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
        if (-not (Test-Path -LiteralPath $csc)) { $csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework\v4.0.30319\csc.exe' }
        $script:wsl = Join-Path $fakeDir 'wsl.exe'
        & $csc /nologo "/out:$script:wsl" (Join-Path $PSScriptRoot 'FakeWsl.cs')
        if ($LASTEXITCODE -ne 0) { throw 'could not compile FakeWsl.cs' }

        $real = & $script:realWslPath
        $view = 'System32'
        if ([System.Environment]::Is64BitOperatingSystem -and -not [System.Environment]::Is64BitProcess) { $view = 'Sysnative' }
        if (Test-Path -LiteralPath (Join-Path $env:SystemRoot "$view\wsl.exe")) {
            Assert-True ($real -like "*\$view\wsl.exe") "finds wsl.exe through $view" "got: $real"
        } else {
            Write-Host "skip: this runner has no $view\wsl.exe"
        }
    } else {
        $script:wsl = Join-Path $fakeDir 'wsl'
        [System.IO.File]::WriteAllText($script:wsl, @'
#!/bin/sh
# Stand-in for wsl.exe: records argv, lists from list.bin, runs --exec locally.
{ for arg; do printf '%s\000' "$arg"; done; printf '\036\000'; } >>"$FAKE_WSL_DIR/calls.log"
case $1 in
--list) cat "$FAKE_WSL_DIR/list.bin"; exit 0 ;;
--echo) exit 0 ;;
--distribution) [ "$3" = --exec ] || exit 64; shift 3; exec "$@" ;;
esac
exit 64
'@.Replace("`r`n", "`n"))
        & chmod 755 $script:wsl
    }

    $tricky = @('--echo', 'plain', '', 'two words', 'say "hi"', 'C:\my dir\', 'a\\"b', ' lead', 'trail\')
    $result = & $script:realInvoke $script:wsl $tricky -Capture
    Assert-Equal $result.ExitCode 0 'fake wsl runs'
    Assert-Equal (Read-Calls)[0] $tricky 'arguments reach the process unchanged'

    Write-List ([System.Text.UnicodeEncoding]::new($false, $true))
    $listed = @(ConvertFrom-WrapperWslList (& $script:realInvoke $script:wsl @('--list', '--verbose') -Capture).Output)
    Assert-Equal ($listed | ForEach-Object { $_.Name }) @('Ubuntu', 'docker-desktop') 'reads UTF-16LE from a real pipe'
    Write-List ([System.Text.UTF8Encoding]::new($false))
    $listed = @(ConvertFrom-WrapperWslList (& $script:realInvoke $script:wsl @('--list', '--verbose') -Capture).Output)
    Assert-Equal ($listed | ForEach-Object { $_.Name }) @('Ubuntu', 'docker-desktop') 'reads UTF-8 from a real pipe'
    [void](Read-Calls)

    if ($onWindows) {
        [System.IO.File]::WriteAllText((Join-Path $fakeDir 'probe.txt'), $goodProbe)
        $r = Invoke-Case
        Assert-Equal $r.Error '' 'installs through a real wsl.exe process'
        # Read-Calls returns one list of calls; @() would wrap it in a second array.
        # Not named $calls: at script scope that is the list Invoke-Case records into.
        $recorded = Read-Calls
        Assert-Equal $recorded[2][0..6] (Get-WrapperWslArgumentList 'Ubuntu' (Get-WrapperInstallScript) @('latest'))[0..6] 'wsl.exe receives the exact install arguments'
        Assert-Equal ([System.IO.File]::ReadAllText((Join-Path $fakeDir 'last-script.sh'))) (Get-WrapperInstallScript) 'the install script arrives intact'
        [System.IO.File]::WriteAllText((Join-Path $fakeDir 'exit.txt'), '42')
        $r = Invoke-Case
        Assert-True ($r.Error.Contains('exited with code 42')) 'propagates the Linux exit code through wsl.exe'
    } else {
        # A local release, the real install.sh, and fake curl and uname.
        $home2 = Join-Path $temp 'linux home'
        $bin = Join-Path $temp 'bin'
        $release = Join-Path $temp 'release'
        $tmp = Join-Path $temp 'tmp'
        foreach ($dir in @($home2, $bin, $release, $tmp, (Join-Path $temp 'stage/bin'))) { [void](New-Item -ItemType Directory -Force -Path $dir) }
        $env:FAKE_ROOT = $temp
        [System.IO.File]::Copy((Join-Path $root 'apps/cli/scripts/install.sh'), (Join-Path $temp 'install'))
        $fakes = @{
            uname = 'case $1 in -s) echo Linux ;; -m) echo x86_64 ;; *) echo Linux ;; esac'
            curl  = @'
url= out=
while [ "$#" -gt 0 ]; do
  case $1 in -o) out=$2; shift ;; https://*) url=$1 ;; esac
  shift
done
printf '%s\n' "$url" >>"$FAKE_ROOT/curl.log"
case $url in
https://wrapper.sh/install) [ -f "$FAKE_ROOT/install" ] || exit 22; cp "$FAKE_ROOT/install" "$out" ;;
https://api.github.com/repos/heycupola/wrapper/releases/latest) echo '{"tag_name":"v1.2.3"}' ;;
https://github.com/heycupola/wrapper/releases/download/v1.2.3/*) cp "$FAKE_ROOT/release/${url##*/}" "$out" ;;
*) exit 22 ;;
esac
'@
        }
        foreach ($name in $fakes.Keys) {
            $path = Join-Path $bin $name
            [System.IO.File]::WriteAllText($path, "#!/bin/sh`nset -eu`n" + $fakes[$name].Replace("`r`n", "`n") + "`n")
            & chmod 755 $path
        }
        function Publish-Release {
            param([string]$Binary)
            $wrapper = Join-Path $temp 'stage/bin/wrapper'
            [System.IO.File]::WriteAllText($wrapper, $Binary)
            & chmod 755 $wrapper
            $archive = Join-Path $release 'wrapper-linux-x86_64.tar.gz'
            $env:COPYFILE_DISABLE = '1'
            & tar -czf $archive -C (Join-Path $temp 'stage') bin/wrapper
            $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash.ToLowerInvariant()
            [System.IO.File]::WriteAllText((Join-Path $release 'checksums.txt'), "$hash  wrapper-linux-x86_64.tar.gz`n")
        }
        function Get-CurlLog {
            $log = Join-Path $temp 'curl.log'
            if (-not (Test-Path -LiteralPath $log)) { return @() }
            $urls = @(Get-Content -LiteralPath $log)
            Remove-Item -LiteralPath $log
            $urls
        }
        $shellcheck = Get-Command shellcheck -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        $saved = @{ PATH = $env:PATH; HOME = $env:HOME; SHELL = $env:SHELL; TMPDIR = $env:TMPDIR }
        $env:PATH = "$bin" + [System.IO.Path]::PathSeparator + '/usr/bin:/bin'
        $env:HOME = $home2
        $env:SHELL = '/bin/bash'
        $env:TMPDIR = $tmp
        try {
            Write-List ([System.Text.UnicodeEncoding]::new($false, $true))
            Publish-Release "#!/bin/sh`necho 9.9.9`n"
            $r = Invoke-Case @{ Check = $true }
            Assert-True ($r.Error -eq '' -and $r.Text.Contains('Linux user:') -and $r.Text.Contains('x86_64')) 'the real probe passes in a POSIX shell' ($r.Error + "`n" + $r.Text)

            $r = Invoke-Case
            $installed = Join-Path $home2 '.wrapper/bin/wrapper'
            Assert-True ($r.Error -eq '' -and (Test-Path -LiteralPath $installed)) 'installs through install.sh with checksum verification' ($r.Error + "`n" + $r.Text)
            Assert-Equal (Get-CurlLog) @('https://wrapper.sh/install', 'https://api.github.com/repos/heycupola/wrapper/releases/latest', 'https://github.com/heycupola/wrapper/releases/download/v1.2.3/wrapper-linux-x86_64.tar.gz', 'https://github.com/heycupola/wrapper/releases/download/v1.2.3/checksums.txt') 'downloads only the installer and the release'
            Assert-True ($r.Text.Contains("--exec '$($installed.Replace("'", "''"))' share")) 'prints the installed binary path' $r.Text

            $r = Invoke-Case @{ Version = '1.2.3'; Check = $true }
            Assert-True ($r.Text.Contains('Current Wrapper:  9.9.9')) 'the probe reports the existing install' $r.Text
            [void](Get-CurlLog)
            $r = Invoke-Case @{ Version = '1.2.3' }
            Assert-True ($r.Error -eq '' -and -not (@(Get-CurlLog) -match 'api.github.com')) 'a pinned version skips the latest-release lookup'

            [System.IO.File]::WriteAllText((Join-Path $release 'wrapper-linux-x86_64.tar.gz'), 'tampered')
            $r = Invoke-Case
            Assert-True ($r.Error.Contains('exited with code 1')) 'a checksum mismatch fails the Windows installer'
            Assert-Equal ([System.IO.File]::ReadAllText($installed)) "#!/bin/sh`necho 9.9.9`n" 'a failed update keeps the previous binary'

            Publish-Release "#!/bin/sh`nexit 1`n"
            $r = Invoke-Case
            Assert-True ($r.Error.Contains('exited with code 3')) 'fails when the installed binary does not run'

            [void](Get-CurlLog)
            [System.IO.File]::WriteAllText((Join-Path $temp 'install'), "<!doctype html>`n")
            $r = Invoke-Case
            Assert-True ($r.Error.Contains('exited with code 1') -and @(Get-CurlLog).Count -eq 1) 'refuses a response that is not the install script'

            Remove-Item -LiteralPath (Join-Path $temp 'install')
            $r = Invoke-Case
            Assert-True ($r.Error.Contains('exited with code 1')) 'fails when the install script cannot be downloaded'
            Assert-Equal @(Get-ChildItem -LiteralPath $tmp -Force).Count 0 'leaves no temporary files behind'

            if ($shellcheck) {
                foreach ($name in @('Get-WrapperProbeScript', 'Get-WrapperInstallScript')) {
                    $path = Join-Path $temp "$name.sh"
                    [System.IO.File]::WriteAllText($path, (& $name))
                    $report = & $shellcheck.Source -s sh -e SC1091 $path 2>&1 | Out-String
                    Assert-True ($LASTEXITCODE -eq 0) "shellcheck $name" $report
                }
            } else {
                Write-Host 'skip: shellcheck is not installed'
            }
        } finally {
            foreach ($key in $saved.Keys) { [System.Environment]::SetEnvironmentVariable($key, $saved[$key]) }
        }
    }
} finally {
    Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host "$script:passes passed, $script:failures failed"
if ($script:failures -gt 0) { exit 1 }
