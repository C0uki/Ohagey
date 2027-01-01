# What the strength of personalisation buys, and what it costs (decision 0034):
# build-and-run-personalization.ps1 once for each. OHAGEY_ENGINE_PATH says which
# engine.
#
# 0 is there as the control. If something rises at 0, it was not this.
param(
    [int[]]$AlphaPercent = @(0, 25, 50, 75, 100, 125, 150),
    [string]$Reading = "ふくをきる",
    [string]$SeedCorpus = "")
. (Join-Path $PSScriptRoot "harness.ps1")
Assert-BaseModel -Required
$results = foreach ($alpha in $AlphaPercent) {
    Write-Host "alpha $alpha%"
    $output = Use-OhageySettings @{ PersonalizationAlphaPercent = $alpha } {
        & (Join-Path $PSScriptRoot "build-and-run-personalization.ps1") -Reading $Reading -SeedCorpus $SeedCorpus | Out-String
    }
    $rank = [regex]::Match($output, "target: rank (\d+) -> (\d+)")
    # No rank is not a result of 0: the run failed.
    if (-not $rank.Success) { throw "no measurement at $alpha%:`n$output" }
    [pscustomobject]@{
        "alpha %"    = $alpha
        "from"       = $rank.Groups[1].Value
        "to"         = $rank.Groups[2].Value
        "collateral" = [regex]::Match($output, "collateral: (\d+ of \d+)").Groups[1].Value
        "broke"      = [regex]::Match($output, "broke (\d+),").Groups[1].Value
    }
}
$results | Format-Table -AutoSize
