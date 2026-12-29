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
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type -Namespace Papote -Name Win32 -MemberDefinition @'
[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr window);
[DllImport("user32.dll")] public static extern bool ShowWindow(System.IntPtr window, int how);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr window, out uint process);
[DllImport("user32.dll")] public static extern System.IntPtr GetAncestor(System.IntPtr window, uint which);
[DllImport("user32.dll")] static extern System.IntPtr WindowFromPoint(long point);
public static System.IntPtr At(int x, int y) { return GetAncestor(WindowFromPoint(((long)y << 32) | (uint)x), 2); }
'@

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

# --- The window, through UI Automation, as a screen reader reads and presses it --------------------

function Get-Window($App) {
    $App.Refresh()
    if ($App.HasExited -or $App.MainWindowHandle -eq 0) { return $null }
    return [Windows.Automation.AutomationElement]::FromHandle($App.MainWindowHandle)
}

function Get-Elements($App) {
    $window = Get-Window $App
    if (-not $window) { return @() }
    @($window.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition))
}

# The window's elements, one a line: "Button | Continue with the demo".
function Get-PageText($App) {
    $lines = foreach ($element in Get-Elements $App) {
        try {
            $now = $element.Current
            if ($now.Name -and -not $now.IsOffscreen) { "$($now.ControlType.ProgrammaticName -replace '^ControlType\.') | $($now.Name)" }
        } catch [Windows.Automation.ElementNotAvailableException] { continue }
    }
    return ($lines -join "`n")
}

function Save-Page($App, [string] $Name) {
    Save-Screen $Name
    Get-PageText $App | Set-Content (Join-Path $OutDir "$Name.txt")
}

# The first element on screen whose name matches $Pattern and that has one of $Types.
function Find-Element($App, [string] $Pattern, [string[]] $Types, [int] $Seconds = 15) {
    Wait-For $Seconds {
        foreach ($element in Get-Elements $App) {
            try {
                $now = $element.Current
                if ($now.Name -match $Pattern -and $now.IsEnabled -and -not $now.IsOffscreen -and
                    ($now.ControlType.ProgrammaticName -replace '^ControlType\.') -in $Types) { return $element }
            } catch [Windows.Automation.ElementNotAvailableException] { continue }
        }
    }
}

function Push-Element($App, [string] $Pattern, [int] $Seconds = 15) {
    $element = Find-Element $App $Pattern @('Button', 'Hyperlink', 'TabItem', 'MenuItem', 'ListItem') $Seconds
    if (-not $element) { return $false }
    foreach ($kind in [Windows.Automation.InvokePattern]::Pattern, [Windows.Automation.SelectionItemPattern]::Pattern) {
        $how = $null
        if ($element.TryGetCurrentPattern($kind, [ref] $how)) {
            if ($how -is [Windows.Automation.InvokePattern]) { $how.Invoke() } else { $how.Select() }
            return $true
        }
    }
    # A button that opens a dialog has neither: pressed with the keyboard.
    [Papote.Win32]::SetForegroundWindow($App.MainWindowHandle) | Out-Null
    $element.SetFocus()
    [Windows.Forms.SendKeys]::SendWait('{ENTER}')
    return $true
}

function Send-Text($App, [string] $Field, [string] $Text) {
    $element = Find-Element $App $Field @('Edit', 'Document', 'ComboBox')
    if (-not $element) { return $false }
    [Papote.Win32]::SetForegroundWindow($App.MainWindowHandle) | Out-Null
    $element.SetFocus()
    Start-Sleep -Milliseconds 300
    [Windows.Forms.SendKeys]::SendWait($Text)
    return $true
}

function Get-WindowProcess([IntPtr] $Window) {
    $id = [uint32] 0
    [Papote.Win32]::GetWindowThreadProcessId($Window, [ref] $id) | Out-Null
    return (Get-Process -Id $id -ErrorAction SilentlyContinue)?.ProcessName
}

# The runner's own console would cover Papote on the screenshots.
function Clear-Desktop { (New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep -Seconds 1 }

# Whether the middle of the screen, where Papote's window is, shows more than one flat colour.
function Test-Drawn {
    $image = [Drawing.Bitmap]::new(600, 400)
    $canvas = [Drawing.Graphics]::FromImage($image)
    $canvas.CopyFromScreen(212, 150, 0, 0, $image.Size)
    $colours = [Collections.Generic.HashSet[int]]::new()
    for ($x = 0; $x -lt 600; $x += 5) { for ($y = 0; $y -lt 400; $y += 5) { [void] $colours.Add($image.GetPixel($x, $y).ToArgb()) } }
    $canvas.Dispose(); $image.Dispose()
    return $colours.Count -gt 3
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

function Start-Papote([string] $Name) {
    $before = Get-ReadyCount
    $script:Clock = [Diagnostics.Stopwatch]::StartNew()
    $app = Start-Plain $AppExe
    $ready = Wait-For 120 { ($app.HasExited) -or ((Get-ReadyCount) -gt $before) }
    $isReady = [bool] $ready -and -not $app.HasExited
    Test-That "$Name reaches ready" $isReady $(if ($isReady) { "in $([math]::Round($script:Clock.Elapsed.TotalSeconds, 1)) s" } elseif ($app.HasExited) { "the app exited: $($app.ExitCode)" } else { 'not ready after 120 s' })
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
    Clear-Desktop
    $app = Start-Papote 'First start'
    [Papote.Win32]::SetForegroundWindow($app.MainWindowHandle) | Out-Null
    Save-Screen '1-first-start-ready'
    $drawn = Wait-For 60 { Test-Drawn }
    Test-That 'The window draws something' ([bool] $drawn) "$([math]::Round($script:Clock.Elapsed.TotalSeconds, 1)) s after the start (blank until then)"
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
    Test-That 'A second launch gives way to the first' ($second.WaitForExit(15000)) "$(@(Get-PapoteProcesses | Where-Object Name -EQ 'papote-app.exe').Count) app running"
    Stop-Papote $app 'First start'
}

# Papote opens without taking the focus: over a maximised window, does a newcomer see it?
function Test-OpensInSight {
    $other = Start-Process notepad -PassThru
    Wait-For 15 { $other.Refresh(); $other.MainWindowHandle -ne 0 } | Out-Null
    [Papote.Win32]::ShowWindow($other.MainWindowHandle, 3) | Out-Null
    [Papote.Win32]::SetForegroundWindow($other.MainWindowHandle) | Out-Null
    Start-Sleep -Seconds 1
    $app = Start-Papote 'Second start, over a maximised window'
    Start-Sleep -Seconds 8
    Save-Screen '3-over-a-maximised-window'
    $seen = Get-WindowProcess ([Papote.Win32]::At(512, 384))
    Test-That 'Opens where the person sees it' ($seen -eq 'papote-app') "mid-screen: $seen; focus: $(Get-WindowProcess ([Papote.Win32]::GetForegroundWindow()))"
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
    Test-That 'Continue with the demo' (Push-Element $App '^Continue with the demo$') 'pressed'
    Start-Sleep -Seconds 2
    Save-Page $App '5-home'
    $asked = Push-Element $App '^New workspace$'
    $named = $asked -and (Send-Text $App '^Name' 'Garden{ENTER}')
    Start-Sleep -Seconds 6
    Save-Page $App '6-first-workspace'
    Test-That 'Creates a workspace' ($named -and (Get-PageText $App) -match 'Garden') "button pressed: $asked; name typed: $named"
    Push-Element $App '^New conversation$' | Out-Null
    $sent = Send-Text $App '^Message$' 'Hello from a clean computer{ENTER}'
    Start-Sleep -Seconds 8
    Save-Page $App '7-demo-answer'
    $times = [regex]::Matches((Get-PageText $App), 'Hello from a clean computer').Count
    Test-That 'The demo answers' ($sent -and $times -ge 2) "message sent: $sent; its text is on the page $times time(s)"
    # Git's plugin on a computer without Git.
    Push-Element $App '^Browse plugins$' | Out-Null
    Start-Sleep -Seconds 4
    Send-Text $App '^Search the marketplace$' 'git' | Out-Null
    Start-Sleep -Seconds 2
    Save-Page $App '8-plugins'
    $found = Push-Element $App '^Add Git to Garden'
    Start-Sleep -Seconds 3
    Save-Page $App '9-git-permissions'
    $added = Push-Element $App '^Add( Git)?( to Garden)?$'
    Start-Sleep -Seconds 10
    Save-Page $App '10-git-added'
    Push-Element $App '^Git$' | Out-Null
    Start-Sleep -Seconds 5
    Save-Page $App '11-git-tab'
    Add-Check 'Git plugin without Git' 'note' "offered: $found; added: $added; see 11-git-tab"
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
    Test-That 'Silent uninstall' ([bool] $gone -and -not $entry) "exit $($run.ExitCode); in the install folder: $(if ($left) { $left -join ', ' } else { 'nothing' }); Installed apps entry: $entry"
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
    Install-Papote $installer
    Test-FirstStart
    $app = Test-OpensInSight
    try { Test-FirstRunPages $app } finally { Stop-Papote $app 'Second start' }
    Add-LogNotes $number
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
