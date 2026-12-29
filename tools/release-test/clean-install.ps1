# Installs a released Papote as a stranger would, starts it with no developer tool in reach, and
# writes down what happened. Run by .github/workflows/clean-install.yml on a throwaway runner:
# it moves Git away, can remove WebView2, and uninstalls Papote. NEVER RUN IT ON YOUR OWN PC; it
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
Add-Type -AssemblyName System.Windows.Forms, System.Drawing

$Repo = 'https://github.com/papotelabs/papote/releases'
$InstallDir = Join-Path $env:LOCALAPPDATA 'Papote'
$AppExe = Join-Path $InstallDir 'papote-app.exe'
$Roaming = Join-Path $env:APPDATA 'app.papote'
$Local = Join-Path $env:LOCALAPPDATA 'app.papote'
$Log = Join-Path $Local 'logs\papote.log'
$DebugPort = 9333
New-Item -ItemType Directory -Force $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path

$script:Checks = [Collections.Generic.List[object]]::new()
$script:Facts = [ordered]@{}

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
    } catch { Add-Check "Screenshot $Name" 'note' "not taken: $($_.Exception.Message)" }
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

# --- The page, through WebView2's DevTools port (the second start only) ---------------------------

$script:Socket = $null
$script:NextId = 0
$script:PageProblems = [Collections.Generic.List[string]]::new()

function Connect-Page {
    $page = Wait-For 30 {
        try {
            Invoke-RestMethod "http://127.0.0.1:$DebugPort/json/list" -TimeoutSec 3 |
                Where-Object { $_.type -eq 'page' -and $_.url -like '*tauri.localhost*' } | Select-Object -First 1
        } catch { $null }
    }
    if (-not $page) { return $false }
    $script:Socket = [Net.WebSockets.ClientWebSocket]::new()
    $script:Socket.ConnectAsync($page.webSocketDebuggerUrl, [Threading.CancellationToken]::None).Wait(10000) | Out-Null
    foreach ($domain in 'Runtime', 'Log', 'Page') { Send-Page "$domain.enable" | Out-Null }
    return $true
}

function Send-Page([string] $Method, [hashtable] $Params = @{}) {
    $script:NextId++
    $id = $script:NextId
    $limit = [Threading.CancellationTokenSource]::new(30000)
    $bytes = [Text.Encoding]::UTF8.GetBytes((@{ id = $id; method = $Method; params = $Params } | ConvertTo-Json -Compress -Depth 10))
    $script:Socket.SendAsync([ArraySegment[byte]]::new($bytes), 'Text', $true, $limit.Token).GetAwaiter().GetResult() | Out-Null
    $buffer = [byte[]]::new(65536)
    while ($true) {
        $message = [IO.MemoryStream]::new()
        do {
            $part = $script:Socket.ReceiveAsync([ArraySegment[byte]]::new($buffer), $limit.Token).GetAwaiter().GetResult()
            $message.Write($buffer, 0, $part.Count)
        } until ($part.EndOfMessage)
        $answer = [Text.Encoding]::UTF8.GetString($message.ToArray()) | ConvertFrom-Json -Depth 50 -AsHashtable
        if ($answer['id'] -eq $id) { return $answer['result'] }
        switch ($answer['method']) {
            'Runtime.exceptionThrown' { $script:PageProblems.Add("exception: $($answer.params.exceptionDetails | ConvertTo-Json -Compress -Depth 4)") }
            'Log.entryAdded' { if ($answer.params.entry.level -in 'error', 'warning') { $script:PageProblems.Add("$($answer.params.entry.level): $($answer.params.entry.text) $($answer.params.entry['url'])") } }
            'Runtime.consoleAPICalled' { if ($answer.params.type -in 'error', 'warning') { $script:PageProblems.Add("console.$($answer.params.type): $($answer.params.args | ConvertTo-Json -Compress -Depth 4)") } }
        }
    }
}

function Invoke-Page([string] $Expression) {
    $answer = Send-Page 'Runtime.evaluate' @{ expression = $Expression; returnByValue = $true; awaitPromise = $true }
    if ($answer['exceptionDetails']) { throw "the page refused: $Expression" }
    return $answer.result['value']
}

function Save-Page([string] $Name) {
    $shot = Send-Page 'Page.captureScreenshot' @{ format = 'png' }
    [IO.File]::WriteAllBytes((Join-Path $OutDir "$Name.png"), [Convert]::FromBase64String($shot.data))
    Invoke-Page 'document.body.innerText' | Set-Content (Join-Path $OutDir "$Name.txt")
}

# Clicks the first visible button, link or tab whose text or label is $Text.
function Push-Button([string] $Text, [int] $Seconds = 10) {
    $wanted = $Text | ConvertTo-Json
    $script = "(() => { const e = [...document.querySelectorAll('button,a,[role=button],[role=tab],[role=menuitem]')]" +
    ".find((b) => b.checkVisibility() && [b.innerText?.trim(), b.getAttribute('aria-label')].includes($wanted)); if (!e) return false; e.click(); return true; })()"
    return [bool] (Wait-For $Seconds { Invoke-Page $script })
}

function Send-Text([string] $Selector, [string] $Text) {
    $wanted = $Selector | ConvertTo-Json
    if (-not (Wait-For 10 { Invoke-Page "(() => { const e = document.querySelector($wanted); e?.focus(); return !!e; })()" })) { return $false }
    Send-Page 'Input.insertText' @{ text = $Text } | Out-Null
    return $true
}

function Send-Enter {
    foreach ($type in 'keyDown', 'keyUp') {
        $key = @{ type = $type; key = 'Enter'; code = 'Enter'; windowsVirtualKeyCode = 13 }
        if ($type -eq 'keyDown') { $key.text = "`r" }
        Send-Page 'Input.dispatchKeyEvent' $key | Out-Null
    }
}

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
    if (-not (Test-Path $tool)) { Add-Check 'Defender scan' 'note' 'MpCmdRun.exe is not on this runner'; return }
    & $tool -SignatureUpdate | Out-Null
    $updated = $LASTEXITCODE
    $said = (& $tool -Scan -ScanType 3 -File $Installer -DisableRemediation | Out-String).Trim()
    $result = if ($LASTEXITCODE -eq 0) { 'pass' } elseif ($said -match 'Threat\s+information|found \d+ threat') { 'fail' } else { 'note' }
    Add-Check 'Defender scan of the installer' $result "exit $LASTEXITCODE, signature update exit ${updated}: $(($said -split "`r?`n")[-1])"
}

function Remove-WebView2 {
    $setup = Get-ChildItem "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application\*\Installer\setup.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($setup) {
        Start-Process $setup.FullName -ArgumentList '--uninstall', '--msedgewebview', '--system-level', '--force-uninstall' -Wait
    }
    $left = Get-WebView2Version
    Add-Check 'WebView2 removed first' $(if ($left) { 'note' } else { 'pass' }) $(if ($left) { "still there: $left" } else { 'no runtime registered' })
}

function Hide-Git {
    $git = Join-Path $env:ProgramFiles 'Git'
    if (Test-Path $git) {
        try { Rename-Item $git 'Git-hidden' } catch { Add-Check 'Git moved away' 'note' $_.Exception.Message }
    }
    $seen = foreach ($tool in 'git', 'node', 'cargo', 'rustup', 'claude', 'gemini', 'codex', 'pwsh', 'python') {
        $where = Start-Plain "$env:SystemRoot\System32\where.exe" @($tool) -Read
        $found = $where.StandardOutput.ReadToEnd().Trim()
        $where.WaitForExit()
        if ($found) { "$tool ($found)" }
    }
    Add-Check 'Tools the app can find on PATH' 'note' $(if ($seen) { $seen -join ', ' } else { 'none of git, node, cargo, rustup, claude, gemini, codex, pwsh, python' })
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
    Set-Fact 'installed apps entry' $(if ($entry) { $entry | Select-Object DisplayName, DisplayVersion, Publisher, InstallLocation, EstimatedSize } else { $null })
    $webview = Get-WebView2Version
    Test-That 'WebView2 there after install' ([bool] $webview) $(if ($webview) { $webview } else { 'none' })
    if (Get-PapoteProcesses) { Add-Check 'After the install' 'note' 'Papote was started by the silent installer' }
}

function Start-Papote([string] $Name, [hashtable] $More = @{}) {
    $before = Get-ReadyCount
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $app = Start-Plain $AppExe @() $More
    $ready = Wait-For 120 { ($app.HasExited) -or ((Get-ReadyCount) -gt $before) }
    $isReady = [bool] $ready -and -not $app.HasExited
    Test-That "$Name reaches ready" $isReady $(if ($isReady) { "in $([math]::Round($clock.Elapsed.TotalSeconds, 1)) s" } elseif ($app.HasExited) { "the app exited: $($app.ExitCode)" } else { 'not ready after 120 s' })
    return $app
}

function Stop-Papote($App, [string] $Name) {
    $App.Refresh()
    if ($App.HasExited) { return }
    $asked = $App.CloseMainWindow()
    $gone = Wait-For 30 { $App.HasExited -and -not (Get-PapoteProcesses) }
    $left = @(Get-PapoteProcesses | ForEach-Object Name)
    Test-That "$Name closes" ([bool] $gone) $(if ($gone) { 'the app and its server ended' } else { "close sent: $asked; still running: $($left -join ', ')" })
    if (-not $gone) { Get-PapoteProcesses | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue } }
}

function Test-FirstStart {
    $app = Start-Papote 'First start'
    Start-Sleep -Seconds 5
    Save-Screen '1-first-start'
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
    Save-Screen '2-first-start-later'
    $second = Start-Plain $AppExe
    Test-That 'A second launch gives way to the first' ($second.WaitForExit(15000)) "$(@(Get-PapoteProcesses | Where-Object Name -EQ 'papote-app.exe').Count) app running"
    Stop-Papote $app 'First start'
}

# The first run as the page shows it. Walked through the DevTools port, so the app itself is the
# released one, untouched.
function Test-FirstRunPages {
    $app = Start-Papote 'Second start' @{ WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$DebugPort" }
    try {
        if (-not (Connect-Page)) { Add-Check 'Pages' 'note' 'the DevTools port did not answer: pages not walked'; return }
        Start-Sleep -Seconds 4
        Save-Page '3-opening'
        Test-That 'Says there is no provider' ((Invoke-Page 'document.body.innerText') -match 'No AI provider found') 'the dialog of a first run'
        Test-That 'Continue with the demo' (Push-Button 'Continue with the demo') 'pressed'
        Start-Sleep -Seconds 1
        Save-Page '4-home'
        Invoke-Page "JSON.stringify([...document.querySelectorAll('button,a,[role=tab],textarea,input')].filter((e) => e.checkVisibility()).map((e) => [e.tagName, e.innerText?.trim().slice(0, 60), e.getAttribute('aria-label')]))" |
            Set-Content (Join-Path $OutDir '4-home-controls.json')
        if (Send-Text '[aria-label="Message"]' 'Hello from a clean computer') {
            Send-Enter
            Start-Sleep -Seconds 6
            Save-Page '5-demo-answer'
        } else { Add-Check 'Demo conversation' 'fail' 'no message box found' }
    } finally {
        $script:PageProblems | Set-Content (Join-Path $OutDir 'page-console.txt')
        if ($script:Socket) { $script:Socket.Dispose() }
        Stop-Papote $app 'Second start'
    }
}

function Uninstall-Papote {
    $uninstaller = Join-Path $InstallDir 'uninstall.exe'
    $run = Start-Plain $uninstaller @('/S')
    $run.WaitForExit(120000) | Out-Null
    # It goes on from a copy of itself in the temporary folder.
    $gone = Wait-For 60 { -not (Test-Path $InstallDir) }
    $entry = Test-Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Papote'
    $left = @(Get-ChildItem $InstallDir -Recurse -Force -ErrorAction SilentlyContinue | ForEach-Object FullName)
    Test-That 'Silent uninstall' ([bool] $gone -and -not $entry) "exit $($run.ExitCode); in the install folder: $(if ($left) { $left -join ', ' } else { 'nothing' }); Installed apps entry: $entry"
    $shortcuts = @(Get-Shortcuts)
    Test-That 'Shortcuts removed' ($shortcuts.Count -eq 0) "$($shortcuts.Count) left"
    $data = @($Roaming, $Local | Where-Object { Test-Path $_ } | ForEach-Object { Get-FolderSize $_ })
    Set-Fact 'left: data folders' $data
    Set-Fact 'left: registry' (Get-RegistryTraces)
    $vault = @(cmdkey /list | Select-String papote | ForEach-Object { $_.Line.Trim() })
    Set-Fact 'left: Credential Manager' $vault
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
    Install-Papote $installer
    Test-FirstStart
    Test-FirstRunPages
    if (Test-Path $Log) { Copy-Item $Log (Join-Path $OutDir 'papote.log') }
    Uninstall-Papote
} catch {
    Add-Check 'The test itself' 'fail' "$($_.Exception.Message) at line $($_.InvocationInfo.ScriptLineNumber)"
    Save-Screen 'stopped-here'
} finally {
    $hidden = Join-Path $env:ProgramFiles 'Git-hidden'
    if (Test-Path $hidden) { Rename-Item $hidden 'Git' }
    Save-Report $number
}
$failed = @($script:Checks | Where-Object result -EQ 'fail')
if ($failed) { Write-Host "::error::$($failed.Count) check(s) failed: $($failed.name -join '; ')"; exit 1 }
