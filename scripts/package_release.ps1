[CmdletBinding()]
param(
    [string]$Version = "1.0.0",
    [string]$OutDir = "",
    [string]$SignKeyPath = "",
    [string]$SignPassword = "",
    [string]$DownloadBaseUrl = "http://127.0.0.1:48999",
    [switch]$SkipSourceArchive,
    [switch]$SkipFrontendBuild,
    [switch]$SkipTauriBuild
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
if ([string]::IsNullOrWhiteSpace($OutDir)) {
    throw "Please specify -OutDir pointing outside the tracked repository."
}

$OutFull = [System.IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Path $OutFull -Force | Out-Null

# Ensure Cargo is available on PATH for child processes
$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if ((Test-Path $cargoBin) -and ($env:PATH -notlike "*$cargoBin*")) {
    $env:PATH = "$cargoBin;$env:PATH"
}

# Reproducible path remapping so release binaries never embed host user paths
$remapFlags = "--remap-path-prefix=$RepoRoot=/rf_src --remap-path-prefix=$env:USERPROFILE=/rf_user"
$env:RUSTFLAGS = $remapFlags

Write-Output "=== ReelFinch Release Packager (v$Version) ==="
Write-Output "RepoRoot: $RepoRoot"
Write-Output "OutDir:   $OutFull"

Push-Location $RepoRoot
try {
    if (-not $SkipFrontendBuild) {
        Write-Output "[1/6] Building frontend (pnpm build)..."
        & pnpm build
        if ($LASTEXITCODE -ne 0) { throw "pnpm build failed ($LASTEXITCODE)" }
    }

    if (-not $SkipTauriBuild) {
        Write-Output "[2/6] Building Tauri 2 Release + NSIS Installer..."
        & pnpm tauri build --bundles nsis
        if ($LASTEXITCODE -ne 0) { throw "pnpm tauri build failed ($LASTEXITCODE)" }

        Write-Output "[3/6] Building helper binaries (rf_portable_updater, rf_verify_update)..."
        & cargo build --release --manifest-path src-tauri/Cargo.toml --bin rf_portable_updater --bin rf_verify_update
        if ($LASTEXITCODE -ne 0) { throw "cargo build helpers failed ($LASTEXITCODE)" }
    }

    # Locate NSIS installer produced by Tauri
    $nsisDir = Join-Path $RepoRoot "src-tauri\target\release\bundle\nsis"
    $nsisExe = Get-ChildItem -Path $nsisDir -Filter "*_x64-setup.exe" |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
    if (-not $nsisExe) {
        throw "NSIS installer not found in $nsisDir"
    }

    $instTarget = Join-Path $OutFull "ReelFinch_${Version}_x64-setup.exe"
    Copy-Item -LiteralPath $nsisExe.FullName -Destination $instTarget -Force
    Write-Output "Staged Installer: $instTarget ($((Get-Item $instTarget).Length) bytes)"

    # Stage Portable Lite layout
    Write-Output "[4/6] Assembling Portable Lite ZIP..."
    $stageRoot = Join-Path $OutFull "_portable_stage_${Version}"
    if (Test-Path $stageRoot) { Remove-Item -LiteralPath $stageRoot -Recurse -Force }
    New-Item -ItemType Directory -Path $stageRoot -Force | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $stageRoot "binaries") -Force | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $stageRoot "browser_extension") -Force | Out-Null

    $relBinDir = Join-Path $RepoRoot "src-tauri\target\release"
    Copy-Item -LiteralPath (Join-Path $relBinDir "reelfinch.exe") -Destination $stageRoot -Force
    Copy-Item -LiteralPath (Join-Path $relBinDir "rf_portable_updater.exe") -Destination $stageRoot -Force
    Set-Content -Path (Join-Path $stageRoot "portable.marker") -Value "ReelFinch Portable Lite $Version" -Encoding ASCII -NoNewline
    Copy-Item -LiteralPath (Join-Path $RepoRoot "LICENSE") -Destination $stageRoot -Force
    Copy-Item -LiteralPath (Join-Path $RepoRoot "THIRD_PARTY_NOTICES.md") -Destination $stageRoot -Force

    $readmeLines = @(
        "ReelFinch Portable Lite v$Version (Windows x64)",
        "==============================================",
        "",
        "Strict Portable Isolation:",
        "- Keep portable.marker beside reelfinch.exe.",
        "- All settings, queue, history, logs, and WebView2 profile stay inside data\.",
        "- Default downloads folder is .\downloads (re-anchors automatically on USB drive-letter changes).",
        "- Zero writes are made to %LOCALAPPDATA%\ReelFinch.",
        "- If this folder is read-only, ReelFinch displays a clear error and exits cleanly without falling back to AppData.",
        "- Requires Microsoft Edge WebView2 Evergreen Runtime (never auto-installed by Portable Lite).",
        "",
        "Browser Companion Extension:",
        "- Load the browser_extension\ folder as an unpacked extension in Chrome or Edge.",
        "",
        "License: GPL-3.0-only (see LICENSE and THIRD_PARTY_NOTICES.md)."
    )
    Set-Content -Path (Join-Path $stageRoot "README_PORTABLE.txt") -Value ($readmeLines -join "`r`n") -Encoding UTF8

    foreach ($tool in @("yt-dlp.exe", "ffmpeg.exe", "ffprobe.exe", "qjs.exe")) {
        $srcTool = Join-Path $RepoRoot "src-tauri\binaries\$tool"
        if (-not (Test-Path $srcTool)) { throw "Missing bundled tool: $srcTool" }
        Copy-Item -LiteralPath $srcTool -Destination (Join-Path $stageRoot "binaries\$tool") -Force
    }

    # Copy browser_extension files excluding automated test file
    $extSrc = Join-Path $RepoRoot "browser_extension"
    $extFiles = Get-ChildItem -Path $extSrc -Recurse -File | Where-Object { $_.Name -notlike "*.test.*" }
    foreach ($ef in $extFiles) {
        $relPath = $ef.FullName.Substring($extSrc.Length).TrimStart('\', '/')
        $destFile = Join-Path $stageRoot "browser_extension\$relPath"
        $destParent = Split-Path -Parent $destFile
        if (-not (Test-Path $destParent)) { New-Item -ItemType Directory -Path $destParent -Force | Out-Null }
        Copy-Item -LiteralPath $ef.FullName -Destination $destFile -Force
    }

    $portZipTarget = Join-Path $OutFull "ReelFinch_${Version}_x64-portable.zip"
    if (Test-Path $portZipTarget) { Remove-Item -LiteralPath $portZipTarget -Force }
    Compress-Archive -Path (Join-Path $stageRoot "*") -DestinationPath $portZipTarget -CompressionLevel Optimal
    Remove-Item -LiteralPath $stageRoot -Recurse -Force
    Write-Output "Staged Portable ZIP: $portZipTarget ($((Get-Item $portZipTarget).Length) bytes)"

    # Create GPL-3.0-only Corresponding Source archive using clean git archive (no binaries, no .git, no secrets)
    $srcZipTarget = Join-Path $OutFull "ReelFinch_${Version}_source.zip"
    if (-not $SkipSourceArchive) {
        Write-Output "[5/6] Exporting Corresponding Source archive (git archive)..."
        if (Test-Path $srcZipTarget) { Remove-Item -LiteralPath $srcZipTarget -Force }
        & git archive --format=zip --output=$srcZipTarget HEAD
        if ($LASTEXITCODE -ne 0) { throw "git archive failed ($LASTEXITCODE)" }
        Write-Output "Staged Source ZIP: $srcZipTarget ($((Get-Item $srcZipTarget).Length) bytes)"
    }

    # Compute SHA-256 checksums
    Write-Output "[6/6] Computing SHA256SUMS and update manifests..."
    $instHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $instTarget).Hash.ToLower()
    $portHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $portZipTarget).Hash.ToLower()
    $sumLines = @(
        "$instHash  ReelFinch_${Version}_x64-setup.exe",
        "$portHash  ReelFinch_${Version}_x64-portable.zip"
    )
    if (Test-Path $srcZipTarget) {
        $srcHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $srcZipTarget).Hash.ToLower()
        $sumLines += "$srcHash  ReelFinch_${Version}_source.zip"
    }
    Set-Content -Path (Join-Path $OutFull "SHA256SUMS.txt") -Value ($sumLines -join "`r`n") -Encoding ASCII

    # Optionally sign both update artifacts with Minisign via Tauri CLI
    $instSig = $null
    $portSig = $null
    if (-not [string]::IsNullOrWhiteSpace($SignKeyPath) -and (Test-Path $SignKeyPath)) {
        Write-Output "Signing artifacts with Minisign key (outside repository)..."
        $oldPw = $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD
        $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $SignPassword
        try {
            & pnpm tauri signer sign -f $SignKeyPath $instTarget | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "tauri signer sign failed for installer ($LASTEXITCODE)" }
            $instSigFile = "$instTarget.sig"
            if (Test-Path $instSigFile) { $instSig = (Get-Content -LiteralPath $instSigFile -Raw).Trim() }

            & pnpm tauri signer sign -f $SignKeyPath $portZipTarget | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "tauri signer sign failed for portable zip ($LASTEXITCODE)" }
            $portSigFile = "$portZipTarget.sig"
            if (Test-Path $portSigFile) { $portSig = (Get-Content -LiteralPath $portSigFile -Raw).Trim() }
        }
        finally {
            if ($null -eq $oldPw) { Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue }
            else { $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $oldPw }
        }
    }

    $instManifest = [ordered]@{
        version      = $Version
        package_kind = "installer"
        url          = "$DownloadBaseUrl/ReelFinch_${Version}_x64-setup.exe"
        sha256       = $instHash
        signature    = $instSig
        notes        = "ReelFinch $Version Windows x64 NSIS Installer"
    }
    $portManifest = [ordered]@{
        version      = $Version
        package_kind = "portable"
        url          = "$DownloadBaseUrl/ReelFinch_${Version}_x64-portable.zip"
        sha256       = $portHash
        signature    = $portSig
        notes        = "ReelFinch $Version Windows x64 Portable Lite ZIP"
    }
    ($instManifest | ConvertTo-Json -Depth 4) | Set-Content -Path (Join-Path $OutFull "installer-latest.json") -Encoding UTF8
    ($portManifest | ConvertTo-Json -Depth 4) | Set-Content -Path (Join-Path $OutFull "portable-latest.json") -Encoding UTF8

    $notes = @(
        "# ReelFinch v$Version Release Notes (Local Release Candidate)",
        "",
        "## Highlights",
        "- Dual Windows x64 packages: per-user NSIS Installer and strictly isolated Portable Lite ZIP.",
        "- Pre-React native Win32 missing-WebView2 Evergreen dialog in Arabic and English (zero auto-install).",
        "- Portable Lite keeps all data and WebView2 profile inside data\ beside reelfinch.exe, survives USB drive-letter changes, and refuses read-only folders cleanly.",
        "- Independent Minisign-signed update verification with strict cross-package isolation and Portable rollback.",
        "- Bundled media tools: yt-dlp, FFmpeg, FFprobe, QuickJS (qjs.exe), plus Manifest V3 Chromium companion extension.",
        "",
        "## Signing Notice",
        "- Update packages support Minisign cryptographic verification.",
        "- Windows Authenticode signing is pending certificate provisioning prior to public release.",
        "",
        "## License",
        "- GNU General Public License v3.0 only (GPL-3.0-only). Corresponding source is provided in ReelFinch_${Version}_source.zip."
    )
    Set-Content -Path (Join-Path $OutFull "RELEASE_NOTES.md") -Value ($notes -join "`r`n") -Encoding UTF8

    Write-Output "=== Packaging complete ==="
}
finally {
    Pop-Location
}
