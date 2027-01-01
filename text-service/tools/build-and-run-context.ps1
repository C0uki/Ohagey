# Whether the text already on screen changes the conversion (decisions 0007,
# 0034). OHAGEY_ENGINE_PATH says which engine.
. (Join-Path $PSScriptRoot "harness.ps1")
Invoke-Harness context
exit $LASTEXITCODE
