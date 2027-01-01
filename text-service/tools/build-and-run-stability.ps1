# Whether the same reading always converts the same way (decisions 0032, 0034).
# OHAGEY_ENGINE_PATH says which engine.
param([int]$NBest = 20, [int]$Rounds = 60)
. (Join-Path $PSScriptRoot "harness.ps1")
Invoke-Harness stability "--n-best=$NBest" "--rounds=$Rounds"
exit $LASTEXITCODE
