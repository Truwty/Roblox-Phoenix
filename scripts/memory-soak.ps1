param(
    [string]$Exe = ".\target\x86_64-pc-windows-msvc\release\RobloxPhenoix.exe",
    [int]$Cycles = 50,
    [string]$Output = ".\memory-soak.json"
)

$ErrorActionPreference = "Stop"

if ($Cycles -ne 50) {
    throw "The release acceptance test requires exactly 50 cycles."
}
if (-not (Test-Path -LiteralPath $Exe)) {
    throw "Executable not found: $Exe"
}

# This invokes the test-only CLI implemented by the Windows broker harness.
# The scaffold does not yet implement that command; exit non-zero rather than
# pretending that process-memory limits have been verified.
& $Exe --test-harness memory-soak --cycles $Cycles --output $Output
if ($LASTEXITCODE -ne 0) {
    throw "RobloxPhenoix memory soak failed or the test-harness command is not implemented."
}

if (-not (Test-Path -LiteralPath $Output)) {
    throw "Harness did not produce the metrics file."
}

$report = Get-Content -LiteralPath $Output -Raw | ConvertFrom-Json
if ($report.cycles -ne 50) { throw "Expected 50 measured cycles." }
if ($report.open_working_set_max_mib -ge 60) { throw "Open working set exceeded 60 MiB." }
if ($report.parked_working_set_max_mib -ge 20) { throw "Parked working set exceeded 20 MiB." }
if ($report.private_bytes_drift_mib -gt 1.0) { throw "Private bytes drift exceeded 1 MiB." }
if ($report.private_bytes_slope_mib_per_cycle -gt 0.02) { throw "Monotonic memory slope exceeded threshold." }

Write-Host "PASS: 50-cycle memory soak"
$report | Format-List
