[CmdletBinding()]
param(
    [string]$Version = "1.0.0",
    [string]$OutDir = "",
    [string]$SignKeyPath = "",
    [string]$SignPassword = "",
    [string]$DownloadBaseUrl = "http://127.0.0.1:48999",
    [string]$WebView2InstallerPath = "",
    [string]$ProdUpdateBaseUrl = "",
    [string]$ProdUpdatePubkey = "",
    [string]$RepoUrl = "",
    [switch]$EnableTestOverrides,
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

# Optional compile-time production update config (never embeds private keys)
if (-not [string]::IsNullOrWhiteSpace($ProdUpdateBaseUrl)) {
    $env:REELFINCH_PROD_UPDATE_BASE_URL = $ProdUpdateBaseUrl
}
if (-not [string]::IsNullOrWhiteSpace($ProdUpdatePubkey)) {
    $env:REELFINCH_PROD_UPDATE_PUBKEY = $ProdUpdatePubkey
}
if (-not [string]::IsNullOrWhiteSpace($RepoUrl)) {
    $env:REELFINCH_REPO_URL = $RepoUrl
}

# Stage verified offline WebView2 Evergreen installer strictly for NSIS build ONLY (never committed, never in Portable ZIP)
$wv2StageDir = Join-Path $RepoRoot "src-tauri\prereqs"
$wv2StageExe = Join-Path $wv2StageDir "MicrosoftEdgeWebView2RuntimeInstallerX64.exe"
$copiedWv2 = $false
if (-not [string]::IsNullOrWhiteSpace($WebView2InstallerPath)) {
    if (-not (Test-Path -LiteralPath $WebView2InstallerPath)) {
        throw "WebView2 offline installer not found: $WebView2InstallerPath"
    }
    New-Item -ItemType Directory -Path $wv2StageDir -Force | Out-Null
    Copy-Item -LiteralPath $WebView2InstallerPath -Destination $wv2StageExe -Force
    $copiedWv2 = $true
    $wv2Sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $wv2StageExe).Hash.ToLower()
    Write-Output "Staged offline WebView2 Evergreen prerequisite: $wv2Sha ($((Get-Item $wv2StageExe).Length) bytes)"
}

Write-Output "=== ReelFinch Release Packager (v$Version, testOverrides=$EnableTestOverrides) ==="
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
        if ($EnableTestOverrides) {
            & pnpm tauri build --bundles nsis -- --features test-updater-overrides
        } else {
            & pnpm tauri build --bundles nsis
        }
        if ($LASTEXITCODE -ne 0) { throw "pnpm tauri build failed ($LASTEXITCODE)" }

        Write-Output "[3/6] Building helper binaries (rf_portable_updater, rf_verify_update)..."
        if ($EnableTestOverrides) {
            & cargo build --release --manifest-path src-tauri/Cargo.toml --features test-updater-overrides --bin rf_portable_updater --bin rf_verify_update
        } else {
            & cargo build --release --manifest-path src-tauri/Cargo.toml --bin rf_portable_updater --bin rf_verify_update
        }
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
    $instSize = (Get-Item -LiteralPath $instTarget).Length
    Write-Output "Staged Installer: $instTarget ($instSize bytes)"

    # Stage Portable Lite layout (STRICTLY omits offline WebView2 installer!)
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
    Copy-Item -LiteralPath (Join-Path $RepoRoot "NOTICE") -Destination $stageRoot -Force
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
    $portSize = (Get-Item -LiteralPath $portZipTarget).Length
    Write-Output "Staged Portable ZIP: $portZipTarget ($portSize bytes)"

    # Create GPL-3.0-only Corresponding Source archive using clean git archive
    $srcZipTarget = Join-Path $OutFull "ReelFinch_${Version}_source.zip"
    if (-not $SkipSourceArchive) {
        Write-Output "[5/6] Exporting Corresponding Source archive (git archive)..."
        if (Test-Path $srcZipTarget) { Remove-Item -LiteralPath $srcZipTarget -Force }
        & git archive --format=zip --output=$srcZipTarget HEAD
        if ($LASTEXITCODE -ne 0) { throw "git archive failed ($LASTEXITCODE)" }
        Write-Output "Staged Source ZIP: $srcZipTarget ($((Get-Item $srcZipTarget).Length) bytes)"
    }

    Write-Output "[6/6] Computing SHA256SUMS, signing artifacts and update manifests..."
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

    $instSig = $null
    $portSig = $null
    $oldPw = $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD
    $canSign = (-not [string]::IsNullOrWhiteSpace($SignKeyPath) -and (Test-Path $SignKeyPath))
    if ($canSign) {
        Write-Output "Signing artifacts with Minisign key (outside repository)..."
        $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $SignPassword
        try {
            & pnpm tauri signer sign -f $SignKeyPath $instTarget | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "tauri signer sign failed for installer ($LASTEXITCODE)" }
            if (Test-Path "$instTarget.sig") { $instSig = (Get-Content -LiteralPath "$instTarget.sig" -Raw).Trim() }

            & pnpm tauri signer sign -f $SignKeyPath $portZipTarget | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "tauri signer sign failed for portable zip ($LASTEXITCODE)" }
            if (Test-Path "$portZipTarget.sig") { $portSig = (Get-Content -LiteralPath "$portZipTarget.sig" -Raw).Trim() }
        }
        finally {
            if ($null -eq $oldPw) { Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue }
            else { $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $oldPw }
        }
    }

    $instManifest = [ordered]@{
        version                     = $Version
        package_kind                = "installer"
        arch                        = "x86_64"
        size_bytes                  = $instSize
        min_compatible_data_version = 1
        url                         = "$DownloadBaseUrl/ReelFinch_${Version}_x64-setup.exe"
        sha256                      = $instHash
        signature                   = $instSig
        notes                       = "ReelFinch $Version Windows x64 NSIS Installer"
        notes_en                    = "ReelFinch v${Version}: URL-bound preview, crash-safe persistence, offline WebView2 setup check, and verified HTTPS updates."
        notes_ar                    = "إصدار ReelFinch v${Version}: ربط المعاينة بالرابط الحالي، حفظ آمن للطابور، فحص WebView2 دون إنترنت، وتحديثات HTTPS موقعة."
    }
    $portManifest = [ordered]@{
        version                     = $Version
        package_kind                = "portable"
        arch                        = "x86_64"
        size_bytes                  = $portSize
        min_compatible_data_version = 1
        url                         = "$DownloadBaseUrl/ReelFinch_${Version}_x64-portable.zip"
        sha256                      = $portHash
        signature                   = $portSig
        notes                       = "ReelFinch $Version Windows x64 Portable Lite ZIP"
        notes_en                    = "ReelFinch v$Version Portable Lite: isolated USB storage, journaled crash-safe updates, and verified HTTPS channel."
        notes_ar                    = "إصدار ReelFinch v$Version Portable Lite: عزل كامل على USB، تحديثات محمية بسجل استعادة، وقناة HTTPS موقعة."
    }
    $instManifestPath = Join-Path $OutFull "installer-latest.json"
    $portManifestPath = Join-Path $OutFull "portable-latest.json"
    [System.IO.File]::WriteAllText($instManifestPath, ($instManifest | ConvertTo-Json -Depth 4) + "`n", [System.Text.UTF8Encoding]::new($false))
    [System.IO.File]::WriteAllText($portManifestPath, ($portManifest | ConvertTo-Json -Depth 4) + "`n", [System.Text.UTF8Encoding]::new($false))

    # Sign the manifest JSON files themselves so clients verify manifest authenticity BEFORE trusting fields.
    if ($canSign) {
        $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $SignPassword
        try {
            & pnpm tauri signer sign -f $SignKeyPath $instManifestPath | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "tauri signer sign failed for installer-latest.json ($LASTEXITCODE)" }
            & pnpm tauri signer sign -f $SignKeyPath $portManifestPath | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "tauri signer sign failed for portable-latest.json ($LASTEXITCODE)" }
        }
        finally {
            if ($null -eq $oldPw) { Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue }
            else { $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $oldPw }
        }
    }

    $notes = @(
        "# ReelFinch v$Version Release Notes",
        "",
        "## Highlights",
        "- URL-bound previews with monotonic request generation, cancel, bounded timeout, and bilingual retry.",
        "- Durable queue save error surfacing with emergency recovery snapshot and partial channel-monitor error retention.",
        "- Journaled crash-safe portable updater transactions with automatic interrupted-swap recovery.",
        "- Branded Windows x64 NSIS Installer with verified offline WebView2 Evergreen prerequisite path; Portable Lite remains guidance-only.",
        "- Dual-channel HTTPS app updater with detached manifest signatures, SemVer replay protection, and compile-time production isolation.",
        "",
        "## Signing Notice",
        "- Update packages and manifests support Minisign cryptographic verification.",
        "- Windows Authenticode signing is NotSigned pending owner certificate provisioning.",
        "",
        "## License",
        "- GNU General Public License v3.0 only (GPL-3.0-only). Corresponding source is provided in ReelFinch_${Version}_source.zip."
    )
    Set-Content -Path (Join-Path $OutFull "RELEASE_NOTES.md") -Value ($notes -join "`r`n") -Encoding UTF8

    Write-Output "=== Packaging complete ==="
}
finally {
    if ($copiedWv2 -and (Test-Path -LiteralPath $wv2StageExe)) {
        Remove-Item -LiteralPath $wv2StageExe -Force -ErrorAction SilentlyContinue
    }
    Pop-Location
}
