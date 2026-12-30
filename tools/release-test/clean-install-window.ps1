# Papote's window as clean-install.ps1 reads, presses and types in it: through UI Automation, as a
# screen reader does, so the released app is tested untouched. Dot-sourced by that script, whose
# Wait-For, Save-Screen and $OutDir it uses.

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

# The first element whose name matches $Pattern and that has one of $Types: one on screen, else one
# to scroll to (a long dialog's button).
function Find-Element($App, [string] $Pattern, [string[]] $Types, [int] $Seconds = 15) {
    Wait-For $Seconds {
        $below = $null
        foreach ($element in Get-Elements $App) {
            try {
                $now = $element.Current
                if ($now.Name -match $Pattern -and $now.IsEnabled -and
                    ($now.ControlType.ProgrammaticName -replace '^ControlType\.') -in $Types) {
                    if (-not $now.IsOffscreen) { return $element }
                    if (-not $below) { $below = $element }
                }
            } catch [Windows.Automation.ElementNotAvailableException] { continue }
        }
        return $below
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

# Whether the window at a point of the screen is the app's own.
function Test-Owns($App, [int] $X, [int] $Y) {
    $id = [uint32] 0
    [Papote.Win32]::GetWindowThreadProcessId([Papote.Win32]::At($X, $Y), [ref] $id) | Out-Null
    return $id -eq $App.Id
}

# Whether the middle of the screen shows more than one flat colour, and is Papote's: its corners and
# its centre are, else what is drawn there is the desktop or another window.
function Test-Drawn($App) {
    foreach ($point in (212, 150), (811, 150), (212, 549), (811, 549), (512, 350)) {
        if (-not (Test-Owns $App $point[0] $point[1])) { return $false }
    }
    $image = [Drawing.Bitmap]::new(600, 400)
    $canvas = [Drawing.Graphics]::FromImage($image)
    $canvas.CopyFromScreen(212, 150, 0, 0, $image.Size)
    $colours = [Collections.Generic.HashSet[int]]::new()
    for ($x = 0; $x -lt 600; $x += 5) { for ($y = 0; $y -lt 400; $y += 5) { [void] $colours.Add($image.GetPixel($x, $y).ToArgb()) } }
    $canvas.Dispose(); $image.Dispose()
    return $colours.Count -gt 3
}
