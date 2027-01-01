# Whether a text handed over for personalisation breaks other conversions
# (decision 0037). OHAGEY_ENGINE_PATH says which engine.
#
# -Promotion also measures whether it lifts a candidate, with a text written
# around that one. The candidate has to begin with the same character as the
# first one, because that character is never personalised (decision 0034).
param(
    [string]$Text = "",
    [int]$SettleSeconds = 30,
    [switch]$Promotion,
    [string]$PromotionReading = "ふくをきる",
    [string]$PromotionTarget = "服を切る",
    [int]$AlphaPercent = 100)
. (Join-Path $PSScriptRoot "harness.ps1")
Assert-BaseModel -Required
$options = @("--settle-seconds=$SettleSeconds")
if ($Text) { $options += "--text=$((Resolve-Path $Text).Path)" }
if ($Promotion) { $options += "--reading=$PromotionReading", "--target=$PromotionTarget" }
Use-OhageySettings @{ LearningEnabled = 1; PersonalizationEnabled = 1; PersonalizationAlphaPercent = $AlphaPercent } {
    Invoke-Harness imported @options
}
exit $LASTEXITCODE
