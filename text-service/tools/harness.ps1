# What the scripts beside this one share. Dot-sourced, not run.
#
# The tools themselves are one Rust program (src/main.rs). These scripts are how
# to run it: what has to be set, and put back afterwards.

$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [Text.Encoding]::UTF8

# Builds the tools and runs one of them, on the engine OHAGEY_ENGINE_PATH names.
# A release build of it: a debug one is several times slower.
function Invoke-Harness {
    # In this directory, because that is where cargo looks for its settings.
    Push-Location (Split-Path $PSScriptRoot -Parent)
    try { cargo run --quiet --locked --release -p ohagey-tools -- @args }
    finally { Pop-Location }
}

# Runs something with other settings. HKCU\Software\Ohagey is what the user types
# with, so each value is put back, or removed if it was not there.
function Use-OhageySettings([hashtable]$Values, [scriptblock]$Do) {
    $key = "HKCU:\Software\Ohagey"
    # Without -Force, which would empty a key that exists.
    if (-not (Test-Path $key)) { New-Item $key | Out-Null }
    $before = Get-ItemProperty $key
    try {
        foreach ($name in $Values.Keys) { Set-ItemProperty $key $name $Values[$name] -Type DWord }
        & $Do
    }
    finally {
        foreach ($name in $Values.Keys) {
            if ($null -eq $before.$name) { Remove-ItemProperty $key $name -ErrorAction SilentlyContinue }
            else { Set-ItemProperty $key $name $before.$name -Type DWord }
        }
    }
}

# Is there a base language model to personalise against? Without all five files
# of it the engine does nothing at all (decision 0034), and whatever a tool then
# said about personalisation would be about that.
function Assert-BaseModel([switch]$Required) {
    # The variable is for debug builds of the engine only.
    $override = $env:OHAGEY_BASE_LM_PATH
    $prefix = if ($override) { $override } else { "$env:ProgramFiles\Ohagey\models\lm" }
    $missing = @("_c_abc", "_c_bc", "_u_abx", "_u_xbc", "_r_xbx" | Where-Object { -not (Test-Path "$prefix$_.marisa") })
    if (-not $missing) {
        Write-Host "base language model: $prefix$($override ? ' (OHAGEY_BASE_LM_PATH: only a debug engine reads it)' : '')"
        return
    }
    $message = "no base language model at $prefix (missing $($missing -join ', ')): personalisation does nothing"
    if ($Required) { throw $message }
    Write-Warning $message
}
