# Opens every page of an installed settings app (decision 0038).
#
# A mistyped resource key in XAML is not a build error: the page throws when it
# is opened. So being able to build the app says nothing about its pages, and
# neither does seeing the first one.
#
# Pages are switched through UI Automation, not with keystrokes, so this does
# not type into whatever else is on the screen. It opens a real window.
#
# With -ScreenshotDir it also leaves a picture of each page. Nothing here judges
# them; they are for someone to look at.

[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:ProgramFiles "Ohagey"),
    [string]$ScreenshotDir = "",
    # Goes into the file names, for taking the same pages in another theme.
    [string]$Label = "light"
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing.Common
Add-Type -Namespace Ohagey -Name Native -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int cx, int cy, uint flags);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out RECT rect);
public struct RECT { public int Left, Top, Right, Bottom; }
'@

# The page's title is also the name of its menu item, so what shows that a page
# arrived is a control only it has.
$pages = [ordered]@{
    "変換エンジン"             = "BackendChoice"
    "学習"                     = "LearningSwitch"
    "ユーザー辞書"             = "EntryList"
    "このソフトウェアについて" = "DiagnosticLogSwitch"
}

$failures = 0
function Check([bool]$ok, [string]$what) {
    Write-Host "  [$($ok ? 'PASS' : 'FAIL')] $what"
    if (-not $ok) { $script:failures++ }
}

function Wait-Element($root, $condition, [int]$seconds = 10) {
    $deadline = (Get-Date).AddSeconds($seconds)
    do {
        $found = $root.FindFirst([Windows.Automation.TreeScope]::Descendants, $condition)
        if ($found) { return $found }
        Start-Sleep -Milliseconds 200
    } while ((Get-Date) -lt $deadline)
}

function New-Condition($property, $value) {
    [Windows.Automation.PropertyCondition]::new($property, $value)
}

# From the screen, not with PrintWindow: a covered window is not drawn, and that
# gave a picture of the title bar with nothing under it.
function Save-Window([IntPtr]$window, [string]$path) {
    $rect = [Ohagey.Native+RECT]::new()
    [void][Ohagey.Native]::GetWindowRect($window, [ref]$rect)
    $size = [Drawing.Size]::new($rect.Right - $rect.Left, $rect.Bottom - $rect.Top)
    $bitmap = [Drawing.Bitmap]::new($size.Width, $size.Height)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    try {
        $graphics.CopyFromScreen($rect.Left, $rect.Top, 0, 0, $size)
        $bitmap.Save($path, [Drawing.Imaging.ImageFormat]::Png)
    }
    # No screen to copy, for one. The pictures are a by-product of the check.
    catch { Write-Host "    no picture: $($_.Exception.Message)" }
    finally { $graphics.Dispose(); $bitmap.Dispose() }
}

Write-Host "settings app ($Label)"
if ($ScreenshotDir) { New-Item -ItemType Directory -Force $ScreenshotDir | Out-Null }

$app = Start-Process (Join-Path $InstallDir "OhageySettings.exe") -PassThru
try {
    $deadline = (Get-Date).AddSeconds(30)
    while (-not $app.HasExited -and $app.MainWindowHandle -eq 0 -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 500
        $app.Refresh()
    }
    if ($app.HasExited) {
        Check $false ("it stays open (exited with 0x{0:X8})" -f $app.ExitCode)
    }
    elseif ($app.MainWindowHandle -eq 0) {
        Check $false "its window opened"
    }
    else {
        Check $true "its window opened ($($app.MainWindowTitle))"

        # A machine that has .NET installed would run a build that ships none,
        # so where the runtime was loaded from is the question, not whether.
        $coreclr = ($app.Modules | Where-Object ModuleName -eq "coreclr.dll").FileName
        Check ([bool]$coreclr -and $coreclr.StartsWith("$InstallDir\", "OrdinalIgnoreCase")) ".NET came from the installation ($coreclr)"

        if ($ScreenshotDir) {
            # On top (-1), without moving, resizing or activating it (0x13).
            [void][Ohagey.Native]::SetWindowPos($app.MainWindowHandle, [IntPtr]::new(-1), 0, 0, 0, 0, 0x13)
        }

        $element = [Windows.Automation.AutomationElement]
        $window = $element::FromHandle($app.MainWindowHandle)
        $number = 0
        foreach ($page in $pages.GetEnumerator()) {
            $number++
            $item = Wait-Element $window ([Windows.Automation.AndCondition]::new(
                (New-Condition $element::NameProperty $page.Key),
                (New-Condition $element::ControlTypeProperty ([Windows.Automation.ControlType]::ListItem))))
            if (-not $item) { Check $false "$($page.Key): found in the menu"; continue }

            try {
                $item.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
                $marker = Wait-Element $window (New-Condition $element::AutomationIdProperty $page.Value)
            }
            catch {
                # The usual way for a page to fail is to take the app with it.
                Write-Host "    $($_.Exception.Message)"
                $marker = $null
            }
            $app.Refresh()
            Check ([bool]$marker -and -not $app.HasExited) "$($page.Key): opened"
            if ($app.HasExited) { Write-Host ("    exited with 0x{0:X8}" -f $app.ExitCode); break }

            if ($ScreenshotDir) {
                Start-Sleep -Milliseconds 700    # the page slides in
                Save-Window $app.MainWindowHandle (Join-Path $ScreenshotDir "settings-$Label-$number.png")
            }
        }
    }
}
finally {
    if (-not $app.HasExited) { Stop-Process -Id $app.Id -Force }
}

exit ($failures -eq 0 ? 0 : 1)
