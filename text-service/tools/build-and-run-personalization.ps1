# Whether choosing a candidate lifts it above what Zenzai prefers, and what that
# costs the others (decision 0034). OHAGEY_ENGINE_PATH says which engine.
#
# -SeedCorpus starts from a text that looks like someone's, such as
# corpus-sample.txt. Not touched here: how hard the personal model pushes, which
# sweep-personalization-alpha.ps1 sets.
param([int]$NBest = 20, [string]$Reading = "ふくをきる", [string]$SeedCorpus = "")
. (Join-Path $PSScriptRoot "harness.ps1")
Assert-BaseModel -Required
$options = @("--n-best=$NBest", "--reading=$Reading")
if ($SeedCorpus) { $options += "--seed-corpus=$((Resolve-Path $SeedCorpus).Path)" }
Use-OhageySettings @{ LearningEnabled = 1; PersonalizationEnabled = 1 } { Invoke-Harness personalization @options }
exit $LASTEXITCODE
