# Checks that an *installed* Ohagey converts on its own (decision 0033).
#
# Every other check runs the engine from the tree that built it, and there it
# finds things the installer never shipped: the dictionary through the absolute
# build path SwiftPM compiles into the executable, the Swift runtime through
# %PATH%, the VC++ runtime through System32. All three were missing from the
# installer at once and nothing noticed, because each has a fallback that only
# exists on a developer's machine.
#
# So this takes the fallbacks away, converts, and then asks the running process
# where each DLL really came from.
#
# Needs cl.exe (it builds the harnesses) and no engine already running. The
# harnesses redirect the engine to a scratch profile, so nothing is learned
# into yours.

[CmdletBinding()]
param([string]$InstallDir = (Join-Path $env:ProgramFiles "Ohagey"))

$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [Text.Encoding]::UTF8

$tools = Join-Path (Split-Path $PSScriptRoot -Parent) "tsf\Ohagey\tools"
$engine = Join-Path $InstallDir "OhageyEngine.exe"
if (-not (Test-Path $engine)) { throw "not installed: $engine" }
if (Get-Process OhageyEngine -ErrorAction SilentlyContinue) {
    throw "an engine is already running; close it first"
}

$failures = 0
function Check([bool]$ok, [string]$what) {
    Write-Host "  [$($ok ? 'PASS' : 'FAIL')] $what"
    if (-not $ok) { $script:failures++ }
}

function Stop-Engine {
    Get-Process OhageyEngine -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $engine } |
        ForEach-Object { Stop-Process -Id $_.Id -Force; $_.WaitForExit(10000) | Out-Null }
}

# ── Resource bundles ────────────────────────────────────────────────────────
#
# Read out of the executable rather than listed here: a bundle that arrives
# with a new dependency is exactly the one nobody would think to add.
Write-Host "resource bundles"
$bytes = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($engine))
$buildPaths = @([regex]::Matches($bytes, '[A-Za-z]:\\[\x20-\x7e]{1,300}?\.resources') |
    ForEach-Object Value | Sort-Object -Unique)
if ($buildPaths.Count -eq 0) { throw "found no bundle paths in $engine; this check has gone blind" }
foreach ($path in $buildPaths) {
    # With the build tree still there, a missing bundle would be found in it
    # and everything below would pass.
    if (Test-Path $path) { throw "the build tree is still present, so this check could not fail: $path" }
    $name = Split-Path $path -Leaf
    Check (Test-Path (Join-Path $InstallDir $name)) $name
}

# ── Conversion ──────────────────────────────────────────────────────────────
& (Join-Path $tools "build-and-run.ps1") -BuildOnly
if ($LASTEXITCODE -ne 0) { throw "could not build the round-trip harness" }
& (Join-Path $tools "build-and-run-personalization.ps1") -BuildOnly
if ($LASTEXITCODE -ne 0) { throw "could not build the personalisation harness" }

$savedPath = $env:PATH
$savedEngine = $env:OHAGEY_ENGINE_PATH
try {
    # Inherited by the engine the harness starts.
    $env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
    $env:OHAGEY_ENGINE_PATH = $engine

    Write-Host "`nround trip"
    & (Join-Path $tools "build\engine-roundtrip.exe") | Tee-Object -Variable output | Out-Host
    Check ($LASTEXITCODE -eq 0) "the installed engine converts"

    Write-Host "`nloaded modules"
    $process = Get-Process OhageyEngine -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $engine }
    Check ($null -ne $process) "the engine is still running"
    if ($process) {
        # A digit after msvcp: msvcp_win.dll is part of Windows, not of VC++.
        $ours = '^(swift|_?Foundation|BlocksRuntime|dispatch|msvcp\d|vcruntime\d|vcomp|concrt|ggml|llama)'
        $loaded = @($process.Modules | Where-Object ModuleName -match $ours)
        $foreign = @($loaded | Where-Object { -not $_.FileName.StartsWith("$InstallDir\", "OrdinalIgnoreCase") })
        Write-Host "  $($loaded.Count) runtime and backend DLLs loaded"
        $foreign | ForEach-Object { Write-Host "    not from the installation: $($_.FileName)" }
        Check ($loaded.Count -gt 0 -and $foreign.Count -eq 0) "every one of them came from the installation"
    }
    Stop-Engine

    # ── Zenzai and personalisation ──────────────────────────────────────────
    #
    # Personalisation is the only thing that loads the tokenizer bundle.
    # A failed model download is allowed to leave a working install (decision
    # 0008), so without the models there is nothing to assert here — but it is
    # said out loud, because a silent skip would look like a pass.
    $models = Join-Path $InstallDir "models"
    # Unlike a network failure, a file that arrived and was thrown away is a
    # fault: the pinned hash is out of date, or hashing itself is broken.
    $discarded = @(Get-Content "$models\download.log" -ErrorAction SilentlyContinue | Select-String "hash mismatch")
    Check ($discarded.Count -eq 0) "no downloaded model was discarded"
    $haveModels = (Test-Path "$models\*.gguf") -and (@(Get-ChildItem $models -Filter "lm_*.marisa").Count -eq 5)
    if ($haveModels) {
        Check ([bool]($output -match "zenzaiUsed: true")) "Zenzai was used"
        Write-Host "`npersonalisation"
        # Not the harness's default reading. Nothing about personalisation can
        # move that one, because no candidate shares its first character with the
        # top one; this is the reading its effect was shown with (decision 0034).
        & (Join-Path $tools "build\engine-personalization.exe") 20 "ふくをきる" | Out-Host
        Check ($LASTEXITCODE -eq 0) "the installed engine trains and applies a personal model"
    }
    else {
        $message = "the models were not downloaded: Zenzai and personalisation were NOT checked"
        Write-Host ($env:GITHUB_ACTIONS ? "::warning::$message" : "  WARNING: $message")
    }
}
finally {
    Stop-Engine
    $env:PATH = $savedPath
    $env:OHAGEY_ENGINE_PATH = $savedEngine
}

# ── Settings app ────────────────────────────────────────────────────────────
#
# Only that its window opens, on the .NET it brought with it. A machine that
# has .NET installed would run a build that ships none, so where the runtime
# was loaded from is again the question.
Write-Host "`nsettings app"
$app = Start-Process (Join-Path $InstallDir "OhageySettings.exe") -PassThru
try {
    $deadline = (Get-Date).AddSeconds(30)
    while (-not $app.HasExited -and $app.MainWindowHandle -eq 0 -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 500
        $app.Refresh()
    }
    if ($app.HasExited) { Check $false ("it stays open (exited with 0x{0:X8})" -f $app.ExitCode) }
    else {
        Check ($app.MainWindowTitle -ne "") "its window opened ($($app.MainWindowTitle))"
        $coreclr = ($app.Modules | Where-Object ModuleName -eq "coreclr.dll").FileName
        Check ([bool]$coreclr -and $coreclr.StartsWith("$InstallDir\", "OrdinalIgnoreCase")) ".NET came from the installation ($coreclr)"
    }
}
finally {
    if (-not $app.HasExited) { Stop-Process -Id $app.Id -Force }
}

Write-Host "`n$($failures -eq 0 ? 'ALL PASSED' : "FAILED ($failures)")"
exit ($failures -eq 0 ? 0 : 1)
