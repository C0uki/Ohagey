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
# Needs no engine already running. The tools start the engine on a profile of
# their own, so nothing is learned into yours.

[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:ProgramFiles "Ohagey"),
    # ohagey-tools.exe. Built from text-service/ if it is not given.
    [string]$Tools = "",
    [string]$ScreenshotDir = ""
)

$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [Text.Encoding]::UTF8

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
if (-not $Tools) {
    $workspace = Join-Path (Split-Path $PSScriptRoot -Parent) "text-service"
    # In that directory, because that is where cargo looks for its settings.
    Push-Location $workspace
    try { cargo build --locked --release -p ohagey-tools } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { throw "could not build the tools" }
    $Tools = Join-Path $workspace "target\release\ohagey-tools.exe"
}
$Tools = (Resolve-Path $Tools).Path

$savedPath = $env:PATH
$savedEngine = $env:OHAGEY_ENGINE_PATH
try {
    # Inherited by the engine the tools start.
    $env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
    $env:OHAGEY_ENGINE_PATH = $engine

    Write-Host "`nround trip"
    & $Tools roundtrip --leave-running | Tee-Object -Variable output | Out-Host
    Check ($LASTEXITCODE -eq 0) "the installed engine converts"

    # Each part carries its own number, and the settings app once shipped with the
    # one the SDK makes up. Three digits: the files have a fourth, always 0.
    Write-Host "`nversions"
    $uninstall = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{FA549B8C-7981-4ABE-A7CC-1F7DC99E15E7}_is1"
    $version = (Get-ItemProperty $uninstall).DisplayVersion -replace ' .*'
    Check ($version -match '^\d+\.\d+\.\d+$') "the installer says $version"
    Check ([bool]($output -match "\b$([regex]::Escape($version))\b")) "the engine says the same"
    foreach ($file in "OhageyTSF.dll", "OhageySettings.dll") {
        $info = (Get-Item (Join-Path $InstallDir $file)).VersionInfo
        $own = "$($info.FileMajorPart).$($info.FileMinorPart).$($info.FileBuildPart)"
        Check ($own -eq $version) "$file says $own"
    }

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
        & $Tools personalization | Out-Host
        Check ($LASTEXITCODE -eq 0) "the installed engine trains and applies a personal model"

        # What a word, a text or a choice may not do to the other conversions.
        # learning only reports, and is here so that it does not break unseen.
        foreach ($tool in @("userdict"), @("imported", "--reading=ふくをきる", "--target=服を切る"),
                 @("context"), @("stability", "--rounds=10"), @("learning", "--settle-seconds=1")) {
            Write-Host "`n$tool"
            & $Tools @tool | Out-Host
            Check ($LASTEXITCODE -eq 0) $tool[0]
        }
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
Write-Host ""
& (Join-Path $PSScriptRoot "check-settings-app.ps1") -InstallDir $InstallDir -ScreenshotDir $ScreenshotDir
Check ($LASTEXITCODE -eq 0) "every page of the settings app opens"

Write-Host "`n$($failures -eq 0 ? 'ALL PASSED' : "FAILED ($failures)")"
exit ($failures -eq 0 ? 0 : 1)
