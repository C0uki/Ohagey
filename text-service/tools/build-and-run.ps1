# Our own reading and writing of the messages against a real engine (decision
# 0032). OHAGEY_ENGINE_PATH says which.
. (Join-Path $PSScriptRoot "harness.ps1")
Invoke-Harness roundtrip
exit $LASTEXITCODE
