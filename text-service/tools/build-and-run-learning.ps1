# What choosing a candidate changes, with personalisation off and then on, which
# is the only way to tell the two kinds of learning apart (decision 0034).
# OHAGEY_ENGINE_PATH says which engine.
#
# -SettleSeconds has to grow with the base model: learning again takes about a
# second for each of its megabytes, and measuring sooner looks exactly like
# personalisation not working.
param([string]$Reading = "きしゃのきしゃ", [int]$SettleSeconds = 20)
. (Join-Path $PSScriptRoot "harness.ps1")
Assert-BaseModel
$failed = $false
foreach ($personalization in 0, 1) {
    Write-Host "`n=== $($personalization ? 'the learning store and the personal model' : 'the learning store alone')"
    Use-OhageySettings @{ LearningEnabled = 1; PersonalizationEnabled = $personalization; PersonalizationAlphaPercent = 100 } {
        Invoke-Harness learning "--reading=$Reading" "--settle-seconds=$SettleSeconds"
    }
    $failed = $failed -or $LASTEXITCODE -ne 0
}
exit [int]$failed
