# Builds and runs the conversion-latency measurement (decisions 0015 / 0028).
#
# Reports how long the first conversion after an engine starts takes, and how
# long the ones after it take. See engine-latency.cpp for what it does to avoid
# measuring the cache, which is what measuring this by hand usually measures.
#
# It reports; it does not judge. A slow machine is not a failure, so the exit
# code says only whether there is a measurement. Takes about a minute.
#
# Must NOT have an engine already running: this starts its own, seven in a row,
# against a scratch profile. Point OHAGEY_ENGINE_PATH at the engine to measure,
# and use a release build: a debug one is several times slower.
#
# -BuildOnly stops after compiling.

param([switch]$KeepIntermediates, [switch]$BuildOnly)

$ErrorActionPreference = "Stop"
$here = $PSScriptRoot
$out = Join-Path $here "build"

if (-not $env:VCINSTALLDIR) {
    $vcvars = "C:\Program Files\Microsoft Visual Studio\2022\Professional\VC\Auxiliary\Build\vcvars64.bat"
    if (-not (Test-Path $vcvars)) {
        $vcvars = "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat"
    }
    if (-not (Test-Path $vcvars)) { throw "vcvars64.bat not found; run from an x64 Native Tools prompt" }
    foreach ($line in (cmd.exe /c "`"$vcvars`" && set")) {
        if ($line -match '^([^=]+)=(.*)$') {
            [System.Environment]::SetEnvironmentVariable($matches[1], $matches[2], 'Process')
        }
    }
}

New-Item -ItemType Directory -Force $out | Out-Null

& cl.exe /nologo /std:c++17 /EHsc /utf-8 /W4 /WX /Zi /DOHAGEY_ALLOW_ENGINE_PATH_OVERRIDE `
    /Fo"$out\" /Fd"$out\latency.pdb" /Fe"$out\engine-latency.exe" `
    (Join-Path $here "engine-latency.cpp") `
    (Join-Path $here "..\OhageyEngineClient.cpp") `
    (Join-Path $here "..\OhageyLog.cpp") `
    (Join-Path $here "..\OhageyWire.cpp") `
    /link kernel32.lib user32.lib advapi32.lib shell32.lib ole32.lib
if ($LASTEXITCODE -ne 0) { throw "build failed" }
if ($BuildOnly) { exit 0 }

Write-Host ""
& "$out\engine-latency.exe"
$exit = $LASTEXITCODE

if (-not $KeepIntermediates) {
    Get-ChildItem $out -Filter *.obj -ErrorAction SilentlyContinue | Remove-Item -Force
}
exit $exit
