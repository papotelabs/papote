# Installs a released Papote as a stranger would, starts it with no developer tool in reach, and
# writes down what happened. Run by .github/workflows/clean-install.yml on a throwaway runner:
# it moves Git and the Visual C++ runtime away, can remove WebView2, and uninstalls Papote. NEVER RUN IT ON YOUR OWN PC; it
# refuses to start outside GitHub Actions.
#
# It reads only public addresses, with no token, and starts Papote with an environment built from
# scratch, so nothing of the runner's (GITHUB_*, ACTIONS_*) can reach the app or its log.
param(
    # stable (what the download page offers), beta (the beta feed's), or a version: 0.1.16
    [Parameter(Mandatory)] [string] $Version,
    # Where the report, the logs and the screenshots go.
    [Parameter(Mandatory)] [string] $OutDir,
    # Remove the WebView2 runtime first, as on a Windows 10 that never had it.
    [switch] $RemoveWebView2
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This uninstalls Papote and moves programs away: it only runs on a GitHub-hosted runner.'
}
. (Join-Path $PSScriptRoot 'clean-install-window.ps1')

$Repo = 'https://github.com/papotelabs/papote/releases'
$InstallDir = Join-Path $env:LOCALAPPDATA 'Papote'
$AppExe = Join-Path $InstallDir 'papote-app.exe'
$Roaming = Join-Path $env:APPDATA 'app.papote'
$Local = Join-Path $env:LOCALAPPDATA 'app.papote'
$Log = Join-Path $Local 'logs\papote.log'
New-Item -ItemType Directory -Force $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path

$script:Checks = [Collections.Generic.List[object]]::new()
$script:Facts = [ordered]@{}
$script:HiddenRuntime = [Collections.Generic.List[string]]::new()

# result: pass, fail, or note (seen, neither good nor bad by itself).
function Add-Check([string] $Name, [string] $Result, [string] $Detail) {
    $script:Checks.Add([pscustomobject]@{ name = $Name; result = $Result; detail = $Detail })
    Write-Host "[$Result] ${Name}: $Detail"
}
function Test-That([string] $Name, [bool] $Ok, [string] $Detail) {
    Add-Check $Name $(if ($Ok) { 'pass' } else { 'fail' }) $Detail
}
function Set-Fact([string] $Name, $Value) {
    $script:Facts[$Name] = $Value
    Write-Host "${Name}: $($Value | ConvertTo-Json -Compress -Depth 5)"
}

# Polls until $Until answers something true; answers it, or $null once $Seconds have passed.
function Wait-For([int] $Seconds, [scriptblock] $Until) {
    $end = [DateTime]::UtcNow.AddSeconds($Seconds)
    while ($true) {
        $found = & $Until
        if ($found) { return $found }
        if ([DateTime]::UtcNow -ge $end) { return $null }
        Start-Sleep -Milliseconds 250
    }
}

function Save-Screen([string] $Name) {
    try {
        $area = [Windows.Forms.SystemInformation]::VirtualScreen
        $image = [Drawing.Bitmap]::new($area.Width, $area.Height)
        $canvas = [Drawing.Graphics]::FromImage($image)
        $canvas.CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size)
        $image.Save((Join-Path $OutDir "$Name.png"), [Drawing.Imaging.ImageFormat]::Png)
        $canvas.Dispose(); $image.Dispose()
    } catch { Add-Check "Screenshot $Name" 'fail' "not taken: $($_.Exception.Message)" }
}

function Get-PapoteProcesses {
    @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -like "$InstallDir\*" })
}

function Get-WebView2Version {
    $id = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
    foreach ($key in "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\$id", "HKCU:\Software\Microsoft\EdgeUpdate\Clients\$id") {
        $found = Get-ItemProperty $key -ErrorAction SilentlyContinue
        if ($found -and $found.PSObject.Properties['pv'] -and $found.pv -and $found.pv -ne '0.0.0.0') { return $found.pv }
    }
    return $null
}

# What an account that never saw a developer tool has. The Windows folders alone are on PATH.
function Get-PlainEnvironment {
    $keep = 'ALLUSERSPROFILE', 'APPDATA', 'CommonProgramFiles', 'CommonProgramFiles(x86)', 'CommonProgramW6432',
    'COMPUTERNAME', 'ComSpec', 'HOMEDRIVE', 'HOMEPATH', 'LOCALAPPDATA', 'NUMBER_OF_PROCESSORS', 'OS', 'PATHEXT',
    'PROCESSOR_ARCHITECTURE', 'PROCESSOR_IDENTIFIER', 'PROCESSOR_LEVEL', 'PROCESSOR_REVISION', 'ProgramData',
    'ProgramFiles', 'ProgramFiles(x86)', 'ProgramW6432', 'PUBLIC', 'SystemDrive', 'SystemRoot', 'USERDOMAIN',
    'USERNAME', 'USERPROFILE', 'windir'
    $plain = @{}
    foreach ($name in $keep) {
        $value = [Environment]::GetEnvironmentVariable($name)
        if ($value) { $plain[$name] = $value }
    }
    $plain.PATHEXT = '.COM;.EXE;.BAT;.CMD;.VBS;.VBE;.JS;.JSE;.WSF;.WSH;.MSC'
    $plain.TEMP = $plain.TMP = Join-Path $env:LOCALAPPDATA 'Temp'
    $plain.Path = "$env:SystemRoot\system32;$env:SystemRoot;$env:SystemRoot\System32\Wbem;" +
    "$env:SystemRoot\System32\WindowsPowerShell\v1.0\;$env:LOCALAPPDATA\Microsoft\WindowsApps"
    return $plain
}

function Start-Plain([string] $File, [string[]] $Arguments = @(), [hashtable] $More = @{}, [switch] $Read) {
    $start = [Diagnostics.ProcessStartInfo]::new($File)
    foreach ($argument in $Arguments) { $start.ArgumentList.Add($argument) }
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $env:USERPROFILE
    $start.RedirectStandardOutput = [bool] $Read
    $start.Environment.Clear()
    $plain = Get-PlainEnvironment
    foreach ($name in $plain.Keys) { $start.Environment[$name] = $plain[$name] }
    foreach ($name in $More.Keys) { $start.Environment[$name] = $More[$name] }
    return [Diagnostics.Process]::Start($start)
}

function Get-LogLines {
    if (-not (Test-Path $Log)) { return @() }
    # Papote holds the file open: read it shared.
    $stream = [IO.File]::Open($Log, 'Open', 'Read', 'ReadWrite, Delete')
    try { return @([IO.StreamReader]::new($stream).ReadToEnd() -split "`r?`n" | Where-Object { $_ }) }
    finally { $stream.Dispose() }
}

function Get-ReadyCount { @(Get-LogLines | Where-Object { $_ -match 'papote-server is ready' }).Count }
# What Papote says once it stops trying to start.
function Get-GaveUp { Get-LogLines | Where-Object { $_ -match "Papote couldn't start: " } | Select-Object -Last 1 }

# --- What is on the disk and in the registry ------------------------------------------------------

function Get-Shortcuts {
    $shell = New-Object -ComObject WScript.Shell
    $places = [Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Startup')
    @(Get-ChildItem $places -Recurse -Filter '*apote*.lnk' -ErrorAction SilentlyContinue | Sort-Object FullName -Unique | ForEach-Object {
            [ordered]@{ path = $_.FullName; target = $shell.CreateShortcut($_.FullName).TargetPath }
        })
}

function Get-RegistryTraces {
    $keys = 'HKCU:\Software', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall', 'HKCU:\Software\Classes',
    'HKCU:\Software\Classes\AppUserModelId', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
    @(Get-ChildItem $keys -ErrorAction SilentlyContinue | Where-Object { $_.PSChildName -match 'papote' } | ForEach-Object Name)
    @(Get-ChildItem 'HKCU:\Software' -ErrorAction SilentlyContinue | Get-ChildItem -ErrorAction SilentlyContinue |
            Where-Object { $_.PSChildName -match 'papote' } | ForEach-Object Name)
}

function Get-FolderSize([string] $Path) {
    $files = @(Get-ChildItem $Path -Recurse -File -Force -ErrorAction SilentlyContinue)
    $bytes = ($files | Measure-Object Length -Sum).Sum
    [ordered]@{ path = $Path; files = $files.Count; megabytes = [math]::Round($bytes / 1MB, 1) }
}

# --- The steps ------------------------------------------------------------------------------------

function Resolve-Version {
    if ($Version -eq 'stable') {
        # Where github.com sends "latest release", which the download page asks for too.
        $answer = Invoke-WebRequest "$Repo/latest" -MaximumRedirection 0 -SkipHttpErrorCheck -ErrorAction SilentlyContinue
        return ([string] $answer.Headers.Location -split '/tag/v')[-1]
    }
    if ($Version -eq 'beta') {
        return (Invoke-RestMethod 'https://papotelabs.github.io/releases/updater/beta/latest.json').version
    }
    return $Version
}

function Get-Installer([string] $Number) {
    if ($Number -notmatch '^\d+\.\d+\.\d+(-[a-z]+\.\d+)?$') { throw "not a version: $Number" }
    $name = "Papote_${Number}_x64-setup.exe"
    $folder = Join-Path $env:RUNNER_TEMP 'papote-download'
    New-Item -ItemType Directory -Force $folder | Out-Null
    foreach ($file in $name, 'SHA256SUMS') {
        Invoke-WebRequest "$Repo/download/v$Number/$file" -OutFile (Join-Path $folder $file)
    }
    $path = Join-Path $folder $name
    $hash = (Get-FileHash $path -Algorithm SHA256).Hash.ToLowerInvariant()
    $listed = Get-Content (Join-Path $folder 'SHA256SUMS') | Where-Object { ($_ -split '\s+', 2)[1] -eq $name }
    $ok = [bool] $listed -and (($listed -split '\s+')[0] -eq $hash)
    Test-That 'Hash matches SHA256SUMS' $ok "$name $hash"
    if (-not $ok) { throw 'The installer is not the one SHA256SUMS lists: not run.' }
    $signature = Get-AuthenticodeSignature $path
    Add-Check 'Authenticode signature' 'note' "$($signature.Status) (SmartScreen judges an unsigned file by its reputation)"
    return $path
}

function Test-Defender([string] $Installer) {
    $tool = Join-Path $env:ProgramFiles 'Windows Defender\MpCmdRun.exe'
    if (-not (Test-Path $tool)) { Add-Check 'Defender scan of the installer' 'fail' 'not run: MpCmdRun.exe is not on this runner'; return }
    & $tool -SignatureUpdate | Out-Null
    $updated = $LASTEXITCODE
    $said = (& $tool -Scan -ScanType 3 -File $Installer -DisableRemediation | Out-String).Trim()
    # Not 0: a threat, or a scan that did not run.
    Test-That 'Defender scan of the installer' ($LASTEXITCODE -eq 0) "exit $LASTEXITCODE, signature update exit ${updated}: $(($said -split "`r?`n")[-1])"
}

function Remove-WebView2 {
    $setup = Get-ChildItem "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application\*\Installer\setup.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($setup) {
        Start-Process $setup.FullName -ArgumentList '--uninstall', '--msedgewebview', '--system-level', '--force-uninstall' -Wait
    }
    $left = Get-WebView2Version
    Test-That 'WebView2 removed first' (-not $left) $(if ($left) { "still there: $left" } else { 'no runtime registered' })
    if ($left) { throw 'WebView2 could not be removed: the rest would test a computer that has it.' }
}

function Hide-Git {
    $git = Join-Path $env:ProgramFiles 'Git'
    if (Test-Path $git) {
        try { Rename-Item $git 'Git-hidden' } catch { Write-Host "Git could not be moved: $($_.Exception.Message)" }
    }
    $seen = foreach ($tool in 'git', 'node', 'cargo', 'rustup', 'claude', 'gemini', 'codex', 'pwsh', 'python') {
        $where = Start-Plain "$env:SystemRoot\System32\where.exe" @($tool) -Read
        $found = $where.StandardOutput.ReadToEnd().Trim()
        $where.WaitForExit()
        if ($found) { "$tool ($found)" }
    }
    Test-That 'Git is out of reach' (-not (Test-Path $git) -and -not ($seen -match '^git ')) $git
    Add-Check 'Tools the app can find on PATH' 'note' $(if ($seen) { $seen -join ', ' } else { 'none of git, node, cargo, rustup, claude, gemini, codex, pwsh, python' })
}

# The Visual C++ runtime, which GitHub's runners have and a fresh Windows does not: with it there,
# 0.2.0 passed this test and then started on no fresh computer. Windows' own copies for .NET
# (*_clr0400.dll) stay. A DLL in use can be renamed.
function Hide-VcRuntime {
    $names = 'vcruntime140*.dll', 'msvcp140*.dll', 'concrt140*.dll', 'vccorlib140*.dll', 'vcomp140*.dll'
    $there = @(Get-ChildItem "$env:SystemRoot\System32\*" -Include $names | Where-Object Name -NotLike '*_clr0400.dll')
    foreach ($file in $there) {
        try { Rename-Item $file.FullName "$($file.Name).hidden"; $script:HiddenRuntime.Add($file.FullName) }
        catch { Write-Host "$($file.Name) could not be moved: $($_.Exception.Message)" }
    }
    $where = Start-Plain "$env:SystemRoot\System32\where.exe" @('vcruntime140.dll') -Read
    $found = $where.StandardOutput.ReadToEnd().Trim()
    $where.WaitForExit()
    $hidden = @($script:HiddenRuntime | Split-Path -Leaf) -join ', '
    Test-That 'Visual C++ runtime is out of reach' (-not $found) $(if ($found) { "still there: $found" } else { "hidden from System32: $(if ($hidden) { $hidden } else { 'none was there' })" })
    if ($found) { throw 'The Visual C++ runtime could not be hidden: the rest would test a computer that has it.' }
}

function Show-VcRuntime {
    foreach ($file in $script:HiddenRuntime) { Rename-Item "$file.hidden" (Split-Path $file -Leaf) -ErrorAction SilentlyContinue }
}

function Install-Papote([string] $Installer) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $setup = Start-Plain $Installer @('/S')
    if (-not $setup.WaitForExit(300000)) { $setup.Kill(); throw 'The installer did not end in 5 minutes.' }
    Test-That 'Silent install' ($setup.ExitCode -eq 0) "exit $($setup.ExitCode) in $([int] $clock.Elapsed.TotalSeconds) s"
    $expected = 'papote-app.exe', 'papote-server.exe', 'papote-plugin-runner.exe', 'rtk.exe', 'THIRD-PARTY-NOTICES.txt', 'uninstall.exe', 'builtin-plugins'
    $missing = @($expected | Where-Object { -not (Test-Path (Join-Path $InstallDir $_)) })
    Test-That 'Installed files' ($missing.Count -eq 0) $(if ($missing) { "missing in ${InstallDir}: $($missing -join ', ')" } else { "all in $InstallDir" })
    Set-Fact 'installed' (Get-FolderSize $InstallDir)
    $shortcuts = Get-Shortcuts
    Set-Fact 'shortcuts' $shortcuts
    Test-That 'Start menu shortcut' (@($shortcuts | Where-Object { $_.path -like '*Start Menu*' -and $_.target -eq $AppExe }).Count -gt 0) "$(@($shortcuts).Count) shortcut(s)"
    Set-Fact 'registry after install' (Get-RegistryTraces)
    $entry = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Papote' -ErrorAction SilentlyContinue
    Test-That 'Installed apps entry' ($entry -and $entry.DisplayName -eq 'Papote' -and $entry.DisplayVersion -eq $number) $(if ($entry) { "$($entry.DisplayName) $($entry.DisplayVersion)" } else { 'none' })
    Set-Fact 'installed apps entry' $(if ($entry) { $entry | Select-Object DisplayName, DisplayVersion, Publisher, InstallLocation, EstimatedSize } else { $null })
    $webview = Get-WebView2Version
    Test-That 'WebView2 there after install' ([bool] $webview) $(if ($webview) { $webview } else { 'none' })
    if (Get-PapoteProcesses) { Add-Check 'After the install' 'note' 'Papote was started by the silent installer' }
}

function Start-Papote([string] $Name) {
    $before = Get-ReadyCount
    $script:Clock = [Diagnostics.Stopwatch]::StartNew()
    $app = Start-Plain $AppExe
    Wait-For 120 { ($app.HasExited) -or ((Get-ReadyCount) -gt $before) -or (Get-GaveUp) } | Out-Null
    $isReady = (Get-ReadyCount) -gt $before -and -not $app.HasExited
    $gaveUp = Get-GaveUp
    Test-That "$Name reaches ready" $isReady $(if ($isReady) { "in $([math]::Round($script:Clock.Elapsed.TotalSeconds, 1)) s" } elseif ($app.HasExited) { "the app exited: $($app.ExitCode)" } elseif ($gaveUp) { $gaveUp } else { 'not ready after 120 s' })
    if (-not $isReady) {
        Start-Sleep -Seconds 3
        Save-Screen 'did-not-start'
        throw "Papote did not start: the rest needs it. $gaveUp"
    }
    return $app
}

function Stop-Papote($App, [string] $Name) {
    $App.Refresh()
    if ($App.HasExited) { Add-Check "$Name closes" 'fail' "the app had already ended: exit $($App.ExitCode)"; return }
    $asked = $App.CloseMainWindow()
    $gone = Wait-For 30 { $App.HasExited -and -not (Get-PapoteProcesses) }
    $left = @(Get-PapoteProcesses | ForEach-Object Name)
    Test-That "$Name closes" ([bool] $gone) $(if ($gone) { 'the app and its server ended' } else { "close sent: $asked; still running: $($left -join ', ')" })
    if (-not $gone) { Get-PapoteProcesses | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue } }
}

function Test-FirstStart {
    Clear-Desktop
    $app = Start-Papote 'First start'
    [Papote.Win32]::SetForegroundWindow($app.MainWindowHandle) | Out-Null
    Save-Screen '1-first-start-ready'
    $drawn = Wait-For 60 { Test-Drawn $app }
    $seconds = [math]::Round($script:Clock.Elapsed.TotalSeconds, 1)
    Test-That 'The window draws something' ([bool] $drawn) $(if ($drawn) { "$seconds s after the start (blank until then)" } else { "blank, or not in front, after $seconds s" })
    Start-Sleep -Seconds 5
    Save-Page $app '2-first-start'
    # Past the first update check, 20 s after start.
    Start-Sleep -Seconds 40
    $names = @(Get-PapoteProcesses | ForEach-Object Name)
    Test-That 'App and server stay up' (($names -contains 'papote-app.exe') -and ($names -contains 'papote-server.exe') -and (Get-ReadyCount) -eq 1) "after 45 s: $($names -join ', '); ready $(Get-ReadyCount) time(s)"
    $app.Refresh()
    Set-Fact 'window' ([ordered]@{ title = $app.MainWindowTitle; responding = $app.Responding; screen = "$([Windows.Forms.SystemInformation]::VirtualScreen.Size)" })
    Set-Fact 'memory MB' ([ordered]@{
            papote  = [int] ((Get-Process papote-* | Measure-Object WorkingSet64 -Sum).Sum / 1MB)
            webview = [int] ((Get-Process msedgewebview2 -ErrorAction SilentlyContinue | Measure-Object WorkingSet64 -Sum).Sum / 1MB)
        })
    $second = Start-Plain $AppExe
    $ended = $second.WaitForExit(15000)
    $running = @(Get-PapoteProcesses | Where-Object Name -EQ 'papote-app.exe' | ForEach-Object ProcessId)
    Test-That 'A second launch gives way to the first' ($ended -and $second.ExitCode -eq 0 -and $running.Count -eq 1 -and $running[0] -eq $app.Id) "$(if ($ended) { "exit $($second.ExitCode)" } else { 'still running after 15 s' }); $($running.Count) app running, the first: $($running -contains $app.Id)"
    Stop-Papote $app 'First start'
}

# Papote opens without taking the focus: over a maximised window, does a newcomer see it?
function Test-OpensInSight([string] $Name, [string] $Shot) {
    $other = Start-Process notepad -PassThru
    if (-not (Wait-For 15 { $other.Refresh(); $other.MainWindowHandle -ne 0 })) { throw 'Notepad opened no window to put in front of Papote.' }
    [Papote.Win32]::ShowWindow($other.MainWindowHandle, 3) | Out-Null
    [Papote.Win32]::SetForegroundWindow($other.MainWindowHandle) | Out-Null
    if (-not (Wait-For 10 { (Test-Owns $other 512 384) -and (Test-Owns $other 40 700) })) { throw 'Notepad does not cover the screen: nothing for Papote to open over.' }
    $app = Start-Papote $Name
    Start-Sleep -Seconds 8
    Save-Screen $Shot
    $seen = Get-WindowProcess ([Papote.Win32]::At(512, 384))
    Test-That "$Name opens in sight" ($seen -eq 'papote-app') "mid-screen: $seen; focus: $(Get-WindowProcess ([Papote.Win32]::GetForegroundWindow()))"
    Stop-Process -Id $other.Id -Force -ErrorAction SilentlyContinue
    return $app
}

# The first run, pressed and typed through UI Automation: the released app, untouched.
function Test-FirstRunPages($App) {
    [Papote.Win32]::ShowWindow($App.MainWindowHandle, 3) | Out-Null
    [Papote.Win32]::SetForegroundWindow($App.MainWindowHandle) | Out-Null
    $said = Find-Element $App '^No AI provider found' @('Text', 'Window', 'Pane', 'Group', 'Header') 20
    Save-Page $App '4-no-provider'
    Test-That 'Says there is no provider' ([bool] $said) 'the dialog "No AI provider found"'
    $on = Push-Element $App '^Continue with the demo$'
    Start-Sleep -Seconds 2
    Test-That 'Continue with the demo' ($on -and (Get-PageText $App) -notmatch 'No AI provider found') "pressed: $on; the dialog is then gone"
    Save-Page $App '5-home'
    $asked = Push-Element $App '^New workspace$'
    # With a folder: without one, a plugin that uses the workspace's folder (Git, Files) fails.
    $folder = Join-Path $env:USERPROFILE 'Garden'
    New-Item -ItemType Directory -Force $folder | Out-Null
    $named = $asked -and (Send-Text $App '^Name' 'Garden') -and (Send-Text $App '^Folder' "$folder{ENTER}")
    Start-Sleep -Seconds 6
    Save-Page $App '6-first-workspace'
    Test-That 'Creates a workspace' ($named -and (Get-PageText $App) -match '(?m)^(Document|Button) \| Garden') "button pressed: $asked; name typed: $named"
    Push-Element $App '^New conversation$' | Out-Null
    $sent = Send-Text $App '^Message$' 'Hello from a clean computer{ENTER}'
    Start-Sleep -Seconds 8
    Save-Page $App '7-demo-answer'
    $answered = (Get-PageText $App) -match 'You said: Hello from a clean computer'
    Test-That 'The demo answers' ($sent -and $answered) "message sent: $sent; ""You said: ..."" on the page: $answered"
    # Git's plugin on a computer without Git.
    Push-Element $App '^Browse plugins$' | Out-Null
    Start-Sleep -Seconds 4
    Send-Text $App '^Search the marketplace$' 'git' | Out-Null
    Start-Sleep -Seconds 2
    Save-Page $App '8-plugins'
    $found = Push-Element $App '^Add Git to Garden'
    Start-Sleep -Seconds 3
    Save-Page $App '9-git-permissions'
    # Install, then the dialogs that follow it, whatever their number.
    $pressed = foreach ($step in 1..4) {
        $on = (Push-Element $App '^Install and add to Garden\W*$' 3) -or (Push-Element $App '^(Install|Add Git|Add Git to Garden)\W*$' 3)
        if (-not $on) { break }
        Start-Sleep -Seconds 5
        Save-Page $App "10-git-step-$step"
        $step
    }
    # The card is up for some seconds only; the bell keeps it.
    $card = Test-Path (Join-Path $OutDir '10-git-step-*.txt') -PathType Leaf
    $told = $card -and (Select-String -Path (Join-Path $OutDir '10-git-step-*.txt') -Pattern 'could not run git' -Quiet)
    Test-That 'Says Git is missing' ([bool] $told) "Git offered: $found; buttons pressed to add it: $(@($pressed).Count)"
}

function Uninstall-Papote {
    $uninstaller = Join-Path $InstallDir 'uninstall.exe'
    $run = Start-Plain $uninstaller @('/S')
    $run.WaitForExit(120000) | Out-Null
    # It goes on from a copy of itself in the temporary folder.
    $gone = Wait-For 60 { -not (Get-ChildItem $InstallDir -Force -ErrorAction SilentlyContinue) }
    Start-Sleep -Seconds 3
    $entry = Test-Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Papote'
    $left = @(Get-ChildItem $InstallDir -Recurse -Force -ErrorAction SilentlyContinue | ForEach-Object FullName)
    Test-That 'Silent uninstall' ([bool] $gone -and -not $entry -and $run.ExitCode -eq 0) "exit $($run.ExitCode); in the install folder: $(if ($left) { $left -join ', ' } else { 'nothing' }); Installed apps entry: $entry"
    Add-Check 'Install folder after uninstall' 'note' $(if (Test-Path $InstallDir) { "$InstallDir is left, empty" } else { 'removed' })
    $shortcuts = @(Get-Shortcuts)
    Test-That 'Shortcuts removed' ($shortcuts.Count -eq 0) "$($shortcuts.Count) left"
    $data = @($Roaming, $Local | Where-Object { Test-Path $_ } | ForEach-Object { Get-FolderSize $_ })
    Set-Fact 'left: data folders' $data
    Set-Fact 'left: registry' (Get-RegistryTraces)
    $vault = @(cmdkey /list | Select-String papote | ForEach-Object { $_.Line.Trim() })
    Set-Fact 'left: Credential Manager' $vault
}

function Add-LogNotes([string] $Number) {
    $lines = Get-LogLines
    $channel = $lines | Where-Object { $_ -match 'checking for an update on the (\w+) channel' } | Select-Object -First 1
    if ($channel) { Add-Check 'Update channel' 'note' "Papote $Number follows: $($channel -replace '^.*on the ' -replace ' channel.*')" }
    $rtk = $lines | Where-Object { $_ -match 'rtk unavailable' } | Select-Object -First 1
    Test-That 'rtk starts' (-not $rtk) $(if ($rtk) { $rtk } else { 'the log does not say it is unavailable' })
    $provider = $lines | Where-Object { $_ -match '  provider ' } | Select-Object -First 1
    Test-That 'Falls back to the demo' ($provider -match 'provider demo') ($provider -replace '^.*?  provider ', 'provider ')
}

function Save-Report([string] $Number) {
    if (Test-Path $Log) { Copy-Item $Log (Join-Path $OutDir 'papote.log') }
    [ordered]@{ version = $Number; checks = $script:Checks; facts = $script:Facts } | ConvertTo-Json -Depth 8 |
        Set-Content (Join-Path $OutDir 'report.json')
    $lines = @("## Papote $Number$(if ($RemoveWebView2) { ', WebView2 removed first' })", '', '| Check | Result | Detail |', '|---|---|---|')
    foreach ($check in $script:Checks) {
        $lines += "| $($check.name) | $($check.result) | $(($check.detail -replace '\|', '\|') -replace '\s+', ' ') |"
    }
    $lines += '', '```json', ($script:Facts | ConvertTo-Json -Depth 8), '```'
    $lines | Set-Content (Join-Path $OutDir 'report.md')
    if ($env:GITHUB_STEP_SUMMARY) { $lines | Add-Content $env:GITHUB_STEP_SUMMARY }
}

$number = $Version
try {
    $windows = Get-CimInstance Win32_OperatingSystem
    Set-Fact 'windows' "$($windows.Caption) $($windows.Version)"
    Set-Fact 'WebView2 at first' (Get-WebView2Version)
    $number = Resolve-Version
    $installer = Get-Installer $number
    Test-Defender $installer
    if ($RemoveWebView2) { Remove-WebView2 }
    Hide-Git
    Hide-VcRuntime
    Install-Papote $installer
    Test-FirstStart
    $app = Test-OpensInSight 'Second start' '3-over-a-maximised-window'
    try { Test-FirstRunPages $app } finally { Stop-Papote $app 'Second start' }
    # The walk left the window maximised, and Papote opens as it was left.
    $app = Test-OpensInSight 'Third start, left maximised' '12-left-maximised'
    Stop-Papote $app 'Third start'
    Add-LogNotes $number
    Uninstall-Papote
} catch {
    Add-Check 'The test itself' 'fail' "$($_.Exception.Message) at line $($_.InvocationInfo.ScriptLineNumber)"
    Save-Screen 'stopped-here'
} finally {
    $hidden = Join-Path $env:ProgramFiles 'Git-hidden'
    if (Test-Path $hidden) { Rename-Item $hidden 'Git' }
    Show-VcRuntime
    Save-Report $number
}
$failed = @($script:Checks | Where-Object result -EQ 'fail')
if ($failed) { Write-Host "::error::$($failed.Count) check(s) failed: $($failed.name -join '; ')"; exit 1 }
