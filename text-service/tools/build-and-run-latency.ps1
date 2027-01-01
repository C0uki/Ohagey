# How long a conversion takes (decisions 0015, 0028). About a minute.
# OHAGEY_ENGINE_PATH says which engine.
. (Join-Path $PSScriptRoot "harness.ps1")
Invoke-Harness latency
exit $LASTEXITCODE
