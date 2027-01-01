# Whether a registered word converts, and at no cost to the others (decisions
# 0026, 0036). OHAGEY_ENGINE_PATH says which engine.
. (Join-Path $PSScriptRoot "harness.ps1")
Invoke-Harness userdict
exit $LASTEXITCODE
