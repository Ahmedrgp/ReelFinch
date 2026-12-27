param(
    [Parameter(Mandatory = $false)]
    [string[]]$Targets = @(),
    [switch]$DryRun,
    [string]$TimestampUrl = "http://timestamp.digicert.com",
    [string]$DigestAlgorithm = "SHA256"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

# Optional Authenticode pipeline stub for ReelFinch release binaries.
# Supply signing credentials ONLY via environment variables:
#   REELFINCH_CERT_THUMBPRINT  (preferred, Windows certificate store SHA-1 thumbprint)
# OR:
#   REELFINCH_CERT_PFX_PATH + REELFINCH_CERT_PFX_PASSWORD
# Never hardcode secrets, tokens, or personal publisher names in this script.

function Find-SignTool {
    $cmd = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $kitsRoot = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin"
    if (Test-Path $kitsRoot) {
        $found = Get-ChildItem -Path $kitsRoot -Recurse -Filter "signtool.exe" -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match "\\x64\\signtool\.exe$" } |
            Sort-Object FullName -Descending |
            Select-Object -First 1
        if ($found) { return $found.FullName }
    }
    return $null
}

$signtool = Find-SignTool
$thumbprint = $env:REELFINCH_CERT_THUMBPRINT
$pfxPath = $env:REELFINCH_CERT_PFX_PATH
$pfxPassword = $env:REELFINCH_CERT_PFX_PASSWORD

Write-Output "ReelFinch Authenticode Signing Pipeline"
Write-Output ("Mode: {0}" -f ($(if ($DryRun) { "DRY-RUN" } else { "SIGN" })))
Write-Output ("signtool.exe: {0}" -f ($(if ($signtool) { $signtool } else { "NOT FOUND" })))
Write-Output ("Cert thumbprint env configured: {0}" -f (-not [string]::IsNullOrWhiteSpace($thumbprint)))
Write-Output ("Cert PFX env configured: {0}" -f (-not [string]::IsNullOrWhiteSpace($pfxPath)))

if ($Targets.Count -eq 0) {
    $Targets = @(
        "src-tauri/target/release/reelfinch.exe",
        "src-tauri/target/release/bundle/nsis/ReelFinch_1.0.0_x64-setup.exe",
        "src-tauri/target/release/rf_portable_updater.exe",
        "src-tauri/target/release/rf_verify_update.exe"
    )
}

if ($DryRun) {
    foreach ($t in $Targets) {
        $exists = Test-Path $t -PathType Leaf
        $authMode = if (-not [string]::IsNullOrWhiteSpace($thumbprint)) {
            "/sha1 <ENV:REELFINCH_CERT_THUMBPRINT>"
        } elseif (-not [string]::IsNullOrWhiteSpace($pfxPath)) {
            "/f <ENV:REELFINCH_CERT_PFX_PATH> /p <REDACTED>"
        } else {
            "<NO_CERT_CONFIGURED>"
        }
        $planned = "signtool sign /fd $DigestAlgorithm /tr $TimestampUrl /td $DigestAlgorithm $authMode `"$t`""
        Write-Output ("[DRY-RUN] target={0} exists={1} cmd={2}" -f $t, $exists, $planned)
    }
    Write-Output "[DRY-RUN] Completed without invoking signtool or modifying files."
    exit 0
}

if (-not $signtool) {
    Write-Error "signtool.exe not found. Install Windows 10/11 SDK signing tools."
    exit 2
}

if ([string]::IsNullOrWhiteSpace($thumbprint) -and [string]::IsNullOrWhiteSpace($pfxPath)) {
    Write-Error "No signing certificate configured. Set REELFINCH_CERT_THUMBPRINT or REELFINCH_CERT_PFX_PATH."
    exit 3
}

foreach ($t in $Targets) {
    if (-not (Test-Path $t -PathType Leaf)) {
        Write-Error ("Signing target missing: " + $t)
        exit 4
    }
    $argsList = @("sign", "/fd", $DigestAlgorithm, "/tr", $TimestampUrl, "/td", $DigestAlgorithm)
    if (-not [string]::IsNullOrWhiteSpace($thumbprint)) {
        $argsList += @("/sha1", $thumbprint)
    } else {
        $argsList += @("/f", $pfxPath)
        if (-not [string]::IsNullOrWhiteSpace($pfxPassword)) {
            $argsList += @("/p", $pfxPassword)
        }
    }
    $argsList += $t
    & $signtool @argsList
    if ($LASTEXITCODE -ne 0) {
        Write-Error ("signtool failed with exit code $LASTEXITCODE for $t")
        exit $LASTEXITCODE
    }
    & $signtool verify /pa /v $t
    if ($LASTEXITCODE -ne 0) {
        Write-Error ("signtool verify failed with exit code $LASTEXITCODE for $t")
        exit $LASTEXITCODE
    }
}

Write-Output "Authenticode signing and verification succeeded."
exit 0
