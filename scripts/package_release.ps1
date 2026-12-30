[CmdletBinding()]
param(
    [string]$Version = "1.1.0",
    [string]$OutDir = "",
    [string]$SignKeyPath = "",
    [string]$SignPassword = "",
    [string]$DownloadBaseUrl = "http://127.0.0.1:48999",
    [ValidateSet("online", "offline")]
    [string]$WebView2Mode = "online",
    [string]$WebView2InstallerPath = "",
    [string]$OfflineWebView2InstallerPath = "",
    [string]$MinUpdaterVersion = "1.0.1",
    [string]$YtDlpMinVersion = "2026.12.12",
    [string]$ProdUpdateBaseUrl = "",
    [string]$ProdUpdatePubkey = "",
    [string]$RepoUrl = "",
    [switch]$BridgePortableToCore,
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

$TenMB = 10L * 1024L * 1024L
$HundredFiftyMB = 150L * 1024L * 1024L
$CoreWarnBytes = 7200000L
$CoreHardMaxBytes = 8000000L

function Read-Utf8Text([string]$Path) {
    return [System.IO.File]::ReadAllText($Path, [System.Text.Encoding]::UTF8)
}

function Assert-WebView2InstallerMatchesMode([string]$Path, [string]$Mode) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw "WebView2 $Mode installer not found: $Path"
    }
    $size = (Get-Item -LiteralPath $Path).Length
    if ($Mode -eq "online") {
        if ($size -le 0 -or $size -ge $TenMB) {
            throw "WebView2 mode mismatch: mode 'online' expects the small Microsoft online bootstrapper (< 10 MB / $TenMB bytes), got $size bytes ($Path)."
        }
    } elseif ($Mode -eq "offline") {
        if ($size -le $HundredFiftyMB) {
            throw "WebView2 mode mismatch: mode 'offline' expects the full Microsoft offline standalone installer (> 150 MB / $HundredFiftyMB bytes), got $size bytes ($Path)."
        }
    } else {
        throw "Invalid WebView2 mode '$Mode' (expected 'online' or 'offline')."
    }
    return $size
}

function Assert-NsisExcludesDevTools([string]$NsiPath) {
    if (-not (Test-Path -LiteralPath $NsiPath -PathType Leaf)) {
        Write-Warning "Generated installer.nsi not found at $NsiPath; skipped dev-tools check."
        return
    }
    $nsiText = Read-Utf8Text $NsiPath
    foreach ($devBin in @("rf_bench.exe", "rf_verify_update.exe")) {
        if ($nsiText.IndexOf($devBin, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) {
            throw "Developer binary '$devBin' must NOT appear in generated installer.nsi ($NsiPath)."
        }
    }
    Write-Output "Verified installer.nsi excludes rf_bench.exe and rf_verify_update.exe."
}

function Write-SanitizedKeyFile([string]$SourceKeyPath, [string]$DestKeyPath) {
    $rawKey = Read-Utf8Text $SourceKeyPath
    if ([string]::IsNullOrWhiteSpace($rawKey)) {
        throw "Signing private key file is empty: $SourceKeyPath"
    }
    if ($rawKey.TrimStart().StartsWith("untrusted comment:", [System.StringComparison]::Ordinal)) {
        $lines = ($rawKey -split "`r?`n") | ForEach-Object { $_.Trim() } | Where-Object { $_ -ne "" }
        $cleanKey = ($lines -join "`n")
    } else {
        $cleanKey = ($rawKey -replace '\s', '')
    }
    if ([string]::IsNullOrWhiteSpace($cleanKey)) {
        throw "Signing private key is empty after whitespace cleanup."
    }
    [System.IO.File]::WriteAllText($DestKeyPath, $cleanKey, [System.Text.UTF8Encoding]::new($false))
}

function Copy-NewestNsisSetup([string]$NsisDir, [string]$DestPath) {
    $nsisExe = Get-ChildItem -Path $NsisDir -Filter "*_x64-setup.exe" |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
    if (-not $nsisExe) {
        throw "NSIS installer not found in $NsisDir"
    }
    Copy-Item -LiteralPath $nsisExe.FullName -Destination $DestPath -Force
    return (Get-Item -LiteralPath $DestPath).Length
}

function Write-CoreManifestJson([string]$StageDir, [string]$Ver) {
    $filesList = New-Object System.Collections.Generic.List[object]
    $allFiles = @(Get-ChildItem -LiteralPath $StageDir -Recurse -File | Sort-Object FullName)
    foreach ($f in $allFiles) {
        $rel = $f.FullName.Substring($StageDir.Length).TrimStart('\', '/').Replace('\', '/')
        if ($rel.Equals("rf_manifest.json", [System.StringComparison]::OrdinalIgnoreCase)) { continue }
        $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $f.FullName).Hash.ToLowerInvariant()
        $filesList.Add([ordered]@{
            path       = $rel
            sha256     = $hash
            size_bytes = [long]$f.Length
        })
    }
    $manifestObj = [ordered]@{
        schema  = 1
        version = $Ver
        files   = $filesList
    }
    $manifestPath = Join-Path $StageDir "rf_manifest.json"
    [System.IO.File]::WriteAllText($manifestPath, ($manifestObj | ConvertTo-Json -Depth 5) + "`n", [System.Text.UTF8Encoding]::new($false))
    return $manifestPath
}

function Create-ZipFromDir([string]$SourceDir, [string]$ZipPath) {
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    if (Test-Path -LiteralPath $ZipPath) { Remove-Item -LiteralPath $ZipPath -Force }
    $zip = [System.IO.Compression.ZipFile]::Open($ZipPath, [System.IO.Compression.ZipArchiveMode]::Create)
    try {
        $allFiles = @(Get-ChildItem -LiteralPath $SourceDir -Recurse -File | Sort-Object FullName)
        foreach ($f in $allFiles) {
            $rel = $f.FullName.Substring($SourceDir.Length).TrimStart('\', '/').Replace('\', '/')
            [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $f.FullName, $rel, [System.IO.Compression.CompressionLevel]::Optimal)
        }
    } finally {
        $zip.Dispose()
    }
}

# Validate WebView2 inputs BEFORE any build work so misconfigurations fail in < 1s.
if (-not [string]::IsNullOrWhiteSpace($WebView2InstallerPath)) {
    [void](Assert-WebView2InstallerMatchesMode -Path $WebView2InstallerPath -Mode $WebView2Mode)
}
if (-not [string]::IsNullOrWhiteSpace($OfflineWebView2InstallerPath)) {
    if ($WebView2Mode -ne "online") {
        throw "When -OfflineWebView2InstallerPath is supplied, -WebView2Mode must be 'online' for the default setup."
    }
    [void](Assert-WebView2InstallerMatchesMode -Path $OfflineWebView2InstallerPath -Mode "offline")
}

# Load single-source-of-truth release notes BEFORE building.
$releaseNotesJsonPath = Join-Path $RepoRoot "release_notes\$Version.json"
if (-not (Test-Path -LiteralPath $releaseNotesJsonPath -PathType Leaf)) {
    throw "Missing release notes file: $releaseNotesJsonPath"
}
$releaseNotesObj = (Read-Utf8Text $releaseNotesJsonPath) | ConvertFrom-Json
if ($null -eq $releaseNotesObj.PSObject.Properties["version"] -or ([string]$releaseNotesObj.version).Trim() -ne $Version) {
    throw "release_notes/$Version.json version field does not match '$Version'."
}
foreach ($langKey in @("notes_en", "notes_ar")) {
    $np = $releaseNotesObj.PSObject.Properties[$langKey]
    if ($null -eq $np -or $null -eq $np.Value -or -not ($np.Value -is [System.Array]) -or $np.Value.Count -lt 1) {
        throw "release_notes/$Version.json must contain a non-empty '$langKey' array."
    }
    foreach ($item in $np.Value) {
        if ($null -eq $item -or -not ($item -is [string]) -or [string]::IsNullOrWhiteSpace($item)) {
            throw "release_notes/$Version.json '$langKey' contains an empty or non-string entry."
        }
    }
}
$notesEnList = @($releaseNotesObj.notes_en | ForEach-Object { [string]$_ })
$notesArList = @($releaseNotesObj.notes_ar | ForEach-Object { [string]$_ })
$notesEnText = $notesEnList -join "`n"
$notesArText = $notesArList -join "`n"
$notesShort = $notesEnList[0]

New-Item -ItemType Directory -Path $OutFull -Force | Out-Null

# Read signing password from environment first (local -SignPassword fallback only).
$oldTauriPw = [Environment]::GetEnvironmentVariable("TAURI_SIGNING_PRIVATE_KEY_PASSWORD")
$envSignPw = [Environment]::GetEnvironmentVariable("REELFINCH_SIGN_PASSWORD")
$effectiveSignPassword = ""
if ($null -ne $envSignPw -and $envSignPw.Length -gt 0) {
    $effectiveSignPassword = $envSignPw
} elseif (-not [string]::IsNullOrEmpty($SignPassword)) {
    $effectiveSignPassword = $SignPassword
}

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

$wv2StageDir = Join-Path $RepoRoot "src-tauri\prereqs"
$wv2StageExe = Join-Path $wv2StageDir "MicrosoftEdgeWebView2RuntimeInstallerX64.exe"
$wv2ModeFile = Join-Path $wv2StageDir "rf_wv2_mode.nsh"
$stagedWv2 = $false
$tempSignDir = $null

function Set-StagedWebView2([string]$SourcePath, [string]$Mode) {
    $sz = Assert-WebView2InstallerMatchesMode -Path $SourcePath -Mode $Mode
    New-Item -ItemType Directory -Path $wv2StageDir -Force | Out-Null
    Copy-Item -LiteralPath $SourcePath -Destination $wv2StageExe -Force
    [System.IO.File]::WriteAllText($wv2ModeFile, "!define RF_WV2_MODE `"$Mode`"`n", [System.Text.UTF8Encoding]::new($false))
    $wv2Sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $wv2StageExe).Hash.ToLowerInvariant()
    Write-Output "Staged $Mode WebView2 prerequisite: $wv2Sha ($sz bytes)"
}

Write-Output "=== ReelFinch Release Packager (v$Version, wv2Mode=$WebView2Mode, testOverrides=$EnableTestOverrides) ==="
Write-Output "RepoRoot: $RepoRoot"
Write-Output "OutDir:   $OutFull"

Push-Location $RepoRoot
try {
    if (-not [string]::IsNullOrWhiteSpace($WebView2InstallerPath)) {
        Set-StagedWebView2 -SourcePath $WebView2InstallerPath -Mode $WebView2Mode
        $stagedWv2 = $true
    }

    if (-not $SkipFrontendBuild) {
        Write-Output "[1/7] Building frontend (pnpm build)..."
        & pnpm build
        if ($LASTEXITCODE -ne 0) { throw "pnpm build failed ($LASTEXITCODE)" }
    }

    $nsisDir = Join-Path $RepoRoot "src-tauri\target\release\bundle\nsis"
    $generatedNsi = Join-Path $RepoRoot "src-tauri\target\release\nsis\x64\installer.nsi"
    $instTarget = Join-Path $OutFull "ReelFinch_${Version}_x64-setup.exe"
    $offlineInstTarget = Join-Path $OutFull "ReelFinch_${Version}_x64-offline-setup.exe"
    $builtOffline = $false

    if (-not $SkipTauriBuild) {
        Write-Output "[2/7] Building Tauri 2 Release + default ($WebView2Mode) NSIS Installer..."
        if ($EnableTestOverrides) {
            & pnpm tauri build --bundles nsis -- --features test-updater-overrides
        } else {
            & pnpm tauri build --bundles nsis
        }
        if ($LASTEXITCODE -ne 0) { throw "pnpm tauri build failed ($LASTEXITCODE)" }

        Assert-NsisExcludesDevTools -NsiPath $generatedNsi
        $instSize = Copy-NewestNsisSetup -NsisDir $nsisDir -DestPath $instTarget
        Write-Output "Staged Default Installer ($WebView2Mode): $instTarget ($instSize bytes)"

        if (-not [string]::IsNullOrWhiteSpace($OfflineWebView2InstallerPath)) {
            Write-Output "[2b/7] Re-bundling NSIS Offline Installer with full standalone WebView2..."
            Set-StagedWebView2 -SourcePath $OfflineWebView2InstallerPath -Mode "offline"
            $stagedWv2 = $true
            if ($EnableTestOverrides) {
                & pnpm tauri bundle --bundles nsis --features test-updater-overrides
            } else {
                & pnpm tauri bundle --bundles nsis
            }
            if ($LASTEXITCODE -ne 0) { throw "pnpm tauri bundle (offline) failed ($LASTEXITCODE)" }

            Assert-NsisExcludesDevTools -NsiPath $generatedNsi
            $offlineInstSize = Copy-NewestNsisSetup -NsisDir $nsisDir -DestPath $offlineInstTarget
            $builtOffline = $true
            Write-Output "Staged Offline Installer: $offlineInstTarget ($offlineInstSize bytes)"
        }

        Write-Output "[3/7] Building runtime helpers (rf_updater, rf_native_host) and CI verifier (dev-tools: rf_verify_update)..."
        if ($EnableTestOverrides) {
            & cargo build --release --manifest-path src-tauri/Cargo.toml --features test-updater-overrides --bin rf_updater --bin rf_native_host
        } else {
            & cargo build --release --manifest-path src-tauri/Cargo.toml --bin rf_updater --bin rf_native_host
        }
        if ($LASTEXITCODE -ne 0) { throw "cargo build rf_updater/rf_native_host failed ($LASTEXITCODE)" }

        if ($EnableTestOverrides) {
            & cargo build --release --manifest-path src-tauri/Cargo.toml --features "dev-tools,test-updater-overrides" --bin rf_verify_update
        } else {
            & cargo build --release --manifest-path src-tauri/Cargo.toml --features dev-tools --bin rf_verify_update
        }
        if ($LASTEXITCODE -ne 0) { throw "cargo build rf_verify_update failed ($LASTEXITCODE)" }
    } else {
        $instSize = Copy-NewestNsisSetup -NsisDir $nsisDir -DestPath $instTarget
        Write-Output "Staged Installer (existing build): $instTarget ($instSize bytes)"
    }

    $relBinDir = Join-Path $RepoRoot "src-tauri\target\release"
    $mainExeSrc = Join-Path $relBinDir "reelfinch.exe"
    $updaterExeSrc = Join-Path $relBinDir "rf_updater.exe"
    $nativeHostExeSrc = Join-Path $relBinDir "rf_native_host.exe"
    if (-not (Test-Path -LiteralPath $mainExeSrc -PathType Leaf)) {
        throw "Missing main app binary: $mainExeSrc"
    }
    if (-not (Test-Path -LiteralPath $updaterExeSrc -PathType Leaf)) {
        throw "Missing updater binary: $updaterExeSrc"
    }
    if (-not (Test-Path -LiteralPath $nativeHostExeSrc -PathType Leaf)) {
        throw "Missing native messaging host binary: $nativeHostExeSrc"
    }

    # Mandatory RF29 PE subsystem gate against the exact staged release binaries before packaging.
    # Uses an isolated --target-dir so Cargo never rebuilds or overwrites src-tauri\target\release\reelfinch.exe.
    $expectedMainSha = (Get-FileHash -Algorithm SHA256 -LiteralPath $mainExeSrc).Hash.ToLowerInvariant()
    $expectedUpdaterSha = (Get-FileHash -Algorithm SHA256 -LiteralPath $updaterExeSrc).Hash.ToLowerInvariant()
    $expectedNativeSha = (Get-FileHash -Algorithm SHA256 -LiteralPath $nativeHostExeSrc).Hash.ToLowerInvariant()

    $peCheckDir = Join-Path $OutFull "_pe_check_${Version}"
    $peTargetDir = Join-Path $OutFull "_pe_test_target_${Version}"
    if (Test-Path -LiteralPath $peCheckDir) { Remove-Item -LiteralPath $peCheckDir -Recurse -Force }
    if (Test-Path -LiteralPath $peTargetDir) { Remove-Item -LiteralPath $peTargetDir -Recurse -Force }
    New-Item -ItemType Directory -Path $peCheckDir -Force | Out-Null
    try {
        Copy-Item -LiteralPath $mainExeSrc -Destination (Join-Path $peCheckDir "reelfinch.exe") -Force
        Copy-Item -LiteralPath $updaterExeSrc -Destination (Join-Path $peCheckDir "rf_updater.exe") -Force
        Copy-Item -LiteralPath $nativeHostExeSrc -Destination (Join-Path $peCheckDir "rf_native_host.exe") -Force
        $env:REELFINCH_PE_CHECK_DIR = $peCheckDir
        $prevEap = $ErrorActionPreference
        $ErrorActionPreference = "Continue"
        try {
            $peOut = (& cargo test --release --locked --target-dir $peTargetDir --manifest-path src-tauri/Cargo.toml --test rf29_pe -- --nocapture 2>&1 | Out-String)
            $peRc = $LASTEXITCODE
        } finally {
            $ErrorActionPreference = $prevEap
        }
        Write-Output $peOut
        if ($peRc -ne 0) {
            throw "PE subsystem gate failed (exit code $peRc)."
        }
        if ($peOut -notmatch 'test result: ok\. [1-9]\d* passed; 0 failed') {
            throw "PE subsystem gate did not run expected tests."
        }
    } finally {
        Remove-Item Env:REELFINCH_PE_CHECK_DIR -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $peCheckDir -Recurse -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $peTargetDir -Recurse -Force -ErrorAction SilentlyContinue
    }

    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $mainExeSrc).Hash.ToLowerInvariant() -ne $expectedMainSha) {
        throw "PE gate mutated staged reelfinch.exe bytes unexpectedly."
    }
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $updaterExeSrc).Hash.ToLowerInvariant() -ne $expectedUpdaterSha) {
        throw "PE gate mutated staged rf_updater.exe bytes unexpectedly."
    }
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $nativeHostExeSrc).Hash.ToLowerInvariant() -ne $expectedNativeSha) {
        throw "PE gate mutated staged rf_native_host.exe bytes unexpectedly."
    }

    # Assemble unified app-only Core Update ZIP (STRICTLY omits portable.marker, media tools, WebView2, dev tools!)
    Write-Output "[4/7] Assembling app-only Core Update ZIP..."
    $coreStage = Join-Path $OutFull "_core_stage_${Version}"
    if (Test-Path -LiteralPath $coreStage) { Remove-Item -LiteralPath $coreStage -Recurse -Force }
    New-Item -ItemType Directory -Path (Join-Path $coreStage "browser_extension") -Force | Out-Null

    Copy-Item -LiteralPath (Join-Path $relBinDir "reelfinch.exe") -Destination (Join-Path $coreStage "reelfinch.exe") -Force
    Copy-Item -LiteralPath $updaterExeSrc -Destination (Join-Path $coreStage "rf_updater.exe") -Force
    # One-release compatibility alias for v1.0.0 Portable callers.
    Copy-Item -LiteralPath $updaterExeSrc -Destination (Join-Path $coreStage "rf_portable_updater.exe") -Force
    Copy-Item -LiteralPath $nativeHostExeSrc -Destination (Join-Path $coreStage "rf_native_host.exe") -Force
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $coreStage "reelfinch.exe")).Hash.ToLowerInvariant() -ne $expectedMainSha -or
        (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $coreStage "rf_updater.exe")).Hash.ToLowerInvariant() -ne $expectedUpdaterSha -or
        (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $coreStage "rf_native_host.exe")).Hash.ToLowerInvariant() -ne $expectedNativeSha) {
        throw "Core stage binaries do not match PE-tested release binaries."
    }
    $nativeHostManifestObj = [ordered]@{
        name            = "app.reelfinch.companion"
        description     = "ReelFinch native messaging companion host"
        path            = "rf_native_host.exe"
        type            = "stdio"
        allowed_origins = @("chrome-extension://fccnaikfnkdlmmnancfboocbhfajeihm/")
    }
    [System.IO.File]::WriteAllText((Join-Path $coreStage "rf_native_host.json"), ($nativeHostManifestObj | ConvertTo-Json -Depth 3) + "`n", [System.Text.UTF8Encoding]::new($false))
    Copy-Item -LiteralPath (Join-Path $RepoRoot "LICENSE") -Destination $coreStage -Force
    Copy-Item -LiteralPath (Join-Path $RepoRoot "NOTICE") -Destination $coreStage -Force
    Copy-Item -LiteralPath (Join-Path $RepoRoot "THIRD_PARTY_NOTICES.md") -Destination $coreStage -Force

    $extSrc = Join-Path $RepoRoot "browser_extension"
    $extFiles = Get-ChildItem -Path $extSrc -Recurse -File | Where-Object { $_.Name -notlike "*.test.*" }
    foreach ($ef in $extFiles) {
        $relPath = $ef.FullName.Substring($extSrc.Length).TrimStart('\', '/')
        $destFile = Join-Path $coreStage "browser_extension\$relPath"
        $destParent = Split-Path -Parent $destFile
        if (-not (Test-Path -LiteralPath $destParent)) { New-Item -ItemType Directory -Path $destParent -Force | Out-Null }
        Copy-Item -LiteralPath $ef.FullName -Destination $destFile -Force
    }

    [void](Write-CoreManifestJson -StageDir $coreStage -Ver $Version)
    $coreZipTarget = Join-Path $OutFull "ReelFinch_${Version}_x64-core.zip"
    Create-ZipFromDir -SourceDir $coreStage -ZipPath $coreZipTarget
    $coreSize = (Get-Item -LiteralPath $coreZipTarget).Length
    if ($coreSize -gt $CoreHardMaxBytes) {
        Remove-Item -LiteralPath $coreStage -Recurse -Force -ErrorAction SilentlyContinue
        throw "Core update ZIP exceeds 8,000,000-byte hard limit: $coreSize bytes."
    }
    if ($coreSize -gt $CoreWarnBytes) {
        Write-Warning "Core update ZIP exceeds 7,200,000-byte soft warning threshold: $coreSize bytes."
    }
    Write-Output "Staged Core Update ZIP: $coreZipTarget ($coreSize bytes)"

    # Stage Portable Lite layout (STRICTLY omits WebView2 installers and dev-tools binaries!)
    Write-Output "[5/7] Assembling Portable Lite ZIP..."
    $stageRoot = Join-Path $OutFull "_portable_stage_${Version}"
    if (Test-Path -LiteralPath $stageRoot) { Remove-Item -LiteralPath $stageRoot -Recurse -Force }
    New-Item -ItemType Directory -Path $stageRoot -Force | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $stageRoot "binaries") -Force | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $stageRoot "browser_extension") -Force | Out-Null

    Copy-Item -LiteralPath (Join-Path $relBinDir "reelfinch.exe") -Destination $stageRoot -Force
    Copy-Item -LiteralPath $updaterExeSrc -Destination (Join-Path $stageRoot "rf_updater.exe") -Force
    Copy-Item -LiteralPath $updaterExeSrc -Destination (Join-Path $stageRoot "rf_portable_updater.exe") -Force
    Copy-Item -LiteralPath $nativeHostExeSrc -Destination (Join-Path $stageRoot "rf_native_host.exe") -Force
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $stageRoot "reelfinch.exe")).Hash.ToLowerInvariant() -ne $expectedMainSha -or
        (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $stageRoot "rf_updater.exe")).Hash.ToLowerInvariant() -ne $expectedUpdaterSha -or
        (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $stageRoot "rf_native_host.exe")).Hash.ToLowerInvariant() -ne $expectedNativeSha) {
        throw "Portable stage binaries do not match PE-tested release binaries."
    }
    Copy-Item -LiteralPath (Join-Path $coreStage "rf_native_host.json") -Destination (Join-Path $stageRoot "rf_native_host.json") -Force
    Copy-Item -LiteralPath (Join-Path $coreStage "rf_manifest.json") -Destination (Join-Path $stageRoot "rf_manifest.json") -Force
    Set-Content -Path (Join-Path $stageRoot "portable.marker") -Value "ReelFinch Portable Lite $Version" -Encoding ASCII -NoNewline
    Copy-Item -LiteralPath (Join-Path $RepoRoot "LICENSE") -Destination $stageRoot -Force
    Copy-Item -LiteralPath (Join-Path $RepoRoot "NOTICE") -Destination $stageRoot -Force
    Copy-Item -LiteralPath (Join-Path $RepoRoot "THIRD_PARTY_NOTICES.md") -Destination $stageRoot -Force

    Remove-Item -LiteralPath $coreStage -Recurse -Force

    $readmeLines = @(
        "ReelFinch Portable Lite v$Version (Windows x64)",
        "==============================================",
        "",
        "Portable Storage:",
        "- Keep portable.marker beside reelfinch.exe.",
        "- All settings, queue, history, logs, and WebView2 profile stay inside data\.",
        "- Default downloads folder is .\downloads (updates paths automatically if the USB drive letter changes).",
        "- Makes no writes to %LOCALAPPDATA%\ReelFinch.",
        "- If this folder is read-only, ReelFinch shows an error and exits instead of falling back to AppData.",
        "- Requires Microsoft Edge WebView2 Evergreen Runtime (Portable Lite does not install WebView2).",
        "",
        "Browser Companion Extension:",
        "- Load the browser_extension\ folder as an unpacked extension in Chrome or Edge.",
        "",
        "License: GPL-3.0-only (see LICENSE and THIRD_PARTY_NOTICES.md)."
    )
    Set-Content -Path (Join-Path $stageRoot "README_PORTABLE.txt") -Value ($readmeLines -join "`r`n") -Encoding UTF8

    $toolHashes = [ordered]@{}
    foreach ($tool in @("yt-dlp.exe", "ffmpeg.exe", "ffprobe.exe", "qjs.exe")) {
        $srcTool = Join-Path $RepoRoot "src-tauri\binaries\$tool"
        if (-not (Test-Path -LiteralPath $srcTool)) { throw "Missing bundled tool: $srcTool" }
        Copy-Item -LiteralPath $srcTool -Destination (Join-Path $stageRoot "binaries\$tool") -Force
        if ($tool -ne "yt-dlp.exe") {
            $toolHashes[$tool] = (Get-FileHash -Algorithm SHA256 -LiteralPath $srcTool).Hash.ToLowerInvariant()
        }
    }
    $toolHashes["yt_dlp_min_version"] = $YtDlpMinVersion

    foreach ($ef in $extFiles) {
        $relPath = $ef.FullName.Substring($extSrc.Length).TrimStart('\', '/')
        $destFile = Join-Path $stageRoot "browser_extension\$relPath"
        $destParent = Split-Path -Parent $destFile
        if (-not (Test-Path -LiteralPath $destParent)) { New-Item -ItemType Directory -Path $destParent -Force | Out-Null }
        Copy-Item -LiteralPath $ef.FullName -Destination $destFile -Force
    }

    $portZipTarget = Join-Path $OutFull "ReelFinch_${Version}_x64-portable.zip"
    Create-ZipFromDir -SourceDir $stageRoot -ZipPath $portZipTarget
    Remove-Item -LiteralPath $stageRoot -Recurse -Force
    $portSize = (Get-Item -LiteralPath $portZipTarget).Length
    Write-Output "Staged Portable ZIP: $portZipTarget ($portSize bytes)"

    # Create GPL-3.0-only Corresponding Source archive using git archive
    $srcZipTarget = Join-Path $OutFull "ReelFinch_${Version}_source.zip"
    if (-not $SkipSourceArchive) {
        Write-Output "[6/7] Exporting Corresponding Source archive (git archive)..."
        if (Test-Path -LiteralPath $srcZipTarget) { Remove-Item -LiteralPath $srcZipTarget -Force }
        & git archive --format=zip --output=$srcZipTarget HEAD
        if ($LASTEXITCODE -ne 0) { throw "git archive failed ($LASTEXITCODE)" }
        Write-Output "Staged Source ZIP: $srcZipTarget ($((Get-Item -LiteralPath $srcZipTarget).Length) bytes)"
    }

    Write-Output "[7/7] Computing SHA256SUMS, signing artifacts, and writing update manifests..."
    $instHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $instTarget).Hash.ToLowerInvariant()
    $coreHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $coreZipTarget).Hash.ToLowerInvariant()
    $portHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $portZipTarget).Hash.ToLowerInvariant()
    $sumLines = New-Object System.Collections.Generic.List[string]
    $sumLines.Add("$coreHash  ReelFinch_${Version}_x64-core.zip")
    $sumLines.Add("$instHash  ReelFinch_${Version}_x64-setup.exe")
    if ($builtOffline -and (Test-Path -LiteralPath $offlineInstTarget -PathType Leaf)) {
        $offlineHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $offlineInstTarget).Hash.ToLowerInvariant()
        $sumLines.Add("$offlineHash  ReelFinch_${Version}_x64-offline-setup.exe")
    }
    $sumLines.Add("$portHash  ReelFinch_${Version}_x64-portable.zip")
    if (Test-Path -LiteralPath $srcZipTarget -PathType Leaf) {
        $srcHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $srcZipTarget).Hash.ToLowerInvariant()
        $sumLines.Add("$srcHash  ReelFinch_${Version}_source.zip")
    }
    Set-Content -Path (Join-Path $OutFull "SHA256SUMS.txt") -Value ($sumLines -join "`r`n") -Encoding ASCII

    $instSig = $null
    $coreSig = $null
    $portSig = $null
    $canSign = (-not [string]::IsNullOrWhiteSpace($SignKeyPath) -and (Test-Path -LiteralPath $SignKeyPath -PathType Leaf))
    $cleanKeyPath = $null
    if ($canSign) {
        Write-Output "Signing artifacts with Minisign key (whitespace-sanitized temp copy outside repository)..."
        $tempSignDir = Join-Path ([System.IO.Path]::GetTempPath()) ("rf_sign_" + [guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory -Path $tempSignDir -Force | Out-Null
        $cleanKeyPath = Join-Path $tempSignDir "reelfinch.key"
        Write-SanitizedKeyFile -SourceKeyPath $SignKeyPath -DestKeyPath $cleanKeyPath

        $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $effectiveSignPassword
        & pnpm tauri signer sign -f $cleanKeyPath $coreZipTarget | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "tauri signer sign failed for core zip ($LASTEXITCODE)" }
        if (Test-Path -LiteralPath "$coreZipTarget.sig") { $coreSig = (Read-Utf8Text "$coreZipTarget.sig").Trim() }

        & pnpm tauri signer sign -f $cleanKeyPath $instTarget | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "tauri signer sign failed for installer ($LASTEXITCODE)" }
        if (Test-Path -LiteralPath "$instTarget.sig") { $instSig = (Read-Utf8Text "$instTarget.sig").Trim() }

        if ($builtOffline -and (Test-Path -LiteralPath $offlineInstTarget -PathType Leaf)) {
            & pnpm tauri signer sign -f $cleanKeyPath $offlineInstTarget | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "tauri signer sign failed for offline installer ($LASTEXITCODE)" }
        }

        & pnpm tauri signer sign -f $cleanKeyPath $portZipTarget | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "tauri signer sign failed for portable zip ($LASTEXITCODE)" }
        if (Test-Path -LiteralPath "$portZipTarget.sig") { $portSig = (Read-Utf8Text "$portZipTarget.sig").Trim() }
    }

    # Unified core-latest.json (primary updater manifest for both Installed and Portable).
    $coreManifest = [ordered]@{
        schema                      = 1
        version                     = $Version
        package_kind                = "core"
        arch                        = "x86_64"
        url                         = "$DownloadBaseUrl/ReelFinch_${Version}_x64-core.zip"
        size_bytes                  = $coreSize
        sha256                      = $coreHash
        signature                   = $coreSig
        min_compatible_data_version = 1
        min_updater_version         = $MinUpdaterVersion
        tools                       = $toolHashes
        full                        = [ordered]@{
            installer = [ordered]@{
                url        = "$DownloadBaseUrl/ReelFinch_${Version}_x64-setup.exe"
                size_bytes = $instSize
                sha256     = $instHash
                signature  = $instSig
            }
            portable = [ordered]@{
                url        = "$DownloadBaseUrl/ReelFinch_${Version}_x64-portable.zip"
                size_bytes = $portSize
                sha256     = $portHash
                signature  = $portSig
            }
        }
        notes_en = $notesEnList
        notes_ar = $notesArList
    }

    # Legacy bridge manifests:
    # - installer-latest.json points to default online setup.exe.
    # - portable-latest.json points to core.zip only when -BridgePortableToCore is enabled, else full portable.zip.
    $instManifest = [ordered]@{
        version                     = $Version
        package_kind                = "installer"
        arch                        = "x86_64"
        size_bytes                  = $instSize
        min_compatible_data_version = 1
        url                         = "$DownloadBaseUrl/ReelFinch_${Version}_x64-setup.exe"
        sha256                      = $instHash
        signature                   = $instSig
        notes                       = $notesShort
        notes_en                    = $notesEnText
        notes_ar                    = $notesArText
    }
    $portTargetUrl = if ($BridgePortableToCore) { "$DownloadBaseUrl/ReelFinch_${Version}_x64-core.zip" } else { "$DownloadBaseUrl/ReelFinch_${Version}_x64-portable.zip" }
    $portTargetSize = if ($BridgePortableToCore) { $coreSize } else { $portSize }
    $portTargetHash = if ($BridgePortableToCore) { $coreHash } else { $portHash }
    $portTargetSig = if ($BridgePortableToCore) { $coreSig } else { $portSig }

    $portManifest = [ordered]@{
        version                     = $Version
        package_kind                = "portable"
        arch                        = "x86_64"
        size_bytes                  = $portTargetSize
        min_compatible_data_version = 1
        url                         = $portTargetUrl
        sha256                      = $portTargetHash
        signature                   = $portTargetSig
        notes                       = $notesShort
        notes_en                    = $notesEnText
        notes_ar                    = $notesArText
    }

    $coreManifestPath = Join-Path $OutFull "core-latest.json"
    $instManifestPath = Join-Path $OutFull "installer-latest.json"
    $portManifestPath = Join-Path $OutFull "portable-latest.json"
    [System.IO.File]::WriteAllText($coreManifestPath, ($coreManifest | ConvertTo-Json -Depth 6) + "`n", [System.Text.UTF8Encoding]::new($false))
    [System.IO.File]::WriteAllText($instManifestPath, ($instManifest | ConvertTo-Json -Depth 4) + "`n", [System.Text.UTF8Encoding]::new($false))
    [System.IO.File]::WriteAllText($portManifestPath, ($portManifest | ConvertTo-Json -Depth 4) + "`n", [System.Text.UTF8Encoding]::new($false))

    if ($canSign) {
        & pnpm tauri signer sign -f $cleanKeyPath $coreManifestPath | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "tauri signer sign failed for core-latest.json ($LASTEXITCODE)" }
        & pnpm tauri signer sign -f $cleanKeyPath $instManifestPath | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "tauri signer sign failed for installer-latest.json ($LASTEXITCODE)" }
        & pnpm tauri signer sign -f $cleanKeyPath $portManifestPath | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "tauri signer sign failed for portable-latest.json ($LASTEXITCODE)" }
    }

    $notesLines = New-Object System.Collections.Generic.List[string]
    $notesLines.Add("# ReelFinch v$Version")
    $notesLines.Add("")
    $notesLines.Add("## Changes (English)")
    foreach ($line in $notesEnList) {
        $notesLines.Add("- $line")
    }
    $notesLines.Add("")
    $notesLines.Add("## التغييرات (العربية)")
    foreach ($line in $notesArList) {
        $notesLines.Add("- $line")
    }
    $notesLines.Add("")
    $fmtMb = { param([long]$bytes)
        if ($bytes -le 0) { return "varies" }
        $mb = $bytes / 1MB
        if ($mb -ge 10) { return "{0:N0} MB" -f $mb }
        return "{0:N1} MB" -f $mb
    }
    $coreMbText = & $fmtMb $coreSize
    $instMbText = & $fmtMb $instSize
    $portMbText = & $fmtMb $portSize
    $offlineMbText = if ($builtOffline -and (Test-Path -LiteralPath $offlineInstTarget -PathType Leaf)) {
        & $fmtMb (Get-Item -LiteralPath $offlineInstTarget).Length
    } else {
        "varies"
    }
    $srcMbText = if (Test-Path -LiteralPath $srcZipTarget -PathType Leaf) {
        & $fmtMb (Get-Item -LiteralPath $srcZipTarget).Length
    } else {
        "varies"
    }

    $notesLines.Add("## Windows x64 Downloads")
    $notesLines.Add("| File | WebView2 | Size | Best For |")
    $notesLines.Add("| --- | --- | --- | --- |")
    $notesLines.Add("| ReelFinch_${Version}_x64-core.zip | App-only update (requires existing install) | $coreMbText | Automatic updates |")
    if ($WebView2Mode -eq "offline") {
        $notesLines.Add("| ReelFinch_${Version}_x64-setup.exe | Bundled offline installer (no internet needed) | $instMbText | PCs without internet |")
    } else {
        $notesLines.Add("| ReelFinch_${Version}_x64-setup.exe | Online bootstrapper (downloads from Microsoft if missing) | $instMbText | Default download on PCs with internet |")
    }
    if ($builtOffline) {
        $notesLines.Add("| ReelFinch_${Version}_x64-offline-setup.exe | Bundled offline standalone x64 installer (no internet needed) | $offlineMbText | PCs without internet |")
    }
    $notesLines.Add("| ReelFinch_${Version}_x64-portable.zip | Not included (requires WebView2 already installed) | $portMbText | USB drives and portable folders |")
    if (Test-Path -LiteralPath $srcZipTarget -PathType Leaf) {
        $notesLines.Add("| ReelFinch_${Version}_source.zip | Source archive (GPL-3.0-only) | $srcMbText | Building from source |")
    }
    $notesLines.Add("")
    $notesLines.Add("## Integrity and Signing")
    $notesLines.Add("- Verify downloaded files against SHA256SUMS.txt.")
    $notesLines.Add("- Core update, installers, portable ZIP, and update manifests carry detached Minisign .sig files verified before publishing.")
    $notesLines.Add("- Windows Authenticode signing is not yet applied (requires an Authenticode certificate).")
    $notesLines.Add("")
    $notesLines.Add("## License")
    $notesLines.Add("- GNU General Public License v3.0 only (GPL-3.0-only).")

    [System.IO.File]::WriteAllText((Join-Path $OutFull "RELEASE_NOTES.md"), (($notesLines -join "`r`n") + "`r`n"), [System.Text.UTF8Encoding]::new($false))

    Write-Output "=== Packaging complete ==="
}
finally {
    $effectiveSignPassword = $null
    Remove-Item Env:REELFINCH_SIGN_PASSWORD -ErrorAction SilentlyContinue
    if ($null -eq $oldTauriPw) {
        Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue
    } else {
        $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $oldTauriPw
    }
    if ($null -ne $tempSignDir -and (Test-Path -LiteralPath $tempSignDir)) {
        Remove-Item -LiteralPath $tempSignDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($stagedWv2) {
        Remove-Item -LiteralPath $wv2StageExe -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $wv2ModeFile -Force -ErrorAction SilentlyContinue
    }
    Pop-Location
}
