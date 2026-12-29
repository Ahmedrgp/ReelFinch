[CmdletBinding()]
param(
    [string]$Version = "1.0.1",
    [string]$OutDir = "",
    [string]$SignKeyPath = "",
    [string]$SignPassword = "",
    [string]$DownloadBaseUrl = "http://127.0.0.1:48999",
    [ValidateSet("online", "offline")]
    [string]$WebView2Mode = "online",
    [string]$WebView2InstallerPath = "",
    [string]$OfflineWebView2InstallerPath = "",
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

# Helpers for strict WebView2 mode/size checks and honest NSIS staging.
$TenMB = 10L * 1024L * 1024L
$HundredFiftyMB = 150L * 1024L * 1024L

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
# AppUpdateManifest expects Option<String> for notes_en and notes_ar.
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
        Write-Output "[1/6] Building frontend (pnpm build)..."
        & pnpm build
        if ($LASTEXITCODE -ne 0) { throw "pnpm build failed ($LASTEXITCODE)" }
    }

    $nsisDir = Join-Path $RepoRoot "src-tauri\target\release\bundle\nsis"
    $generatedNsi = Join-Path $RepoRoot "src-tauri\target\release\nsis\x64\installer.nsi"
    $instTarget = Join-Path $OutFull "ReelFinch_${Version}_x64-setup.exe"
    $offlineInstTarget = Join-Path $OutFull "ReelFinch_${Version}_x64-offline-setup.exe"
    $builtOffline = $false

    if (-not $SkipTauriBuild) {
        Write-Output "[2/6] Building Tauri 2 Release + default ($WebView2Mode) NSIS Installer..."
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
            Write-Output "[2b/6] Re-bundling NSIS Offline Installer with full standalone WebView2..."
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

        Write-Output "[3/6] Building runtime helper (rf_portable_updater) and CI verifier (dev-tools: rf_verify_update)..."
        if ($EnableTestOverrides) {
            & cargo build --release --manifest-path src-tauri/Cargo.toml --features test-updater-overrides --bin rf_portable_updater
        } else {
            & cargo build --release --manifest-path src-tauri/Cargo.toml --bin rf_portable_updater
        }
        if ($LASTEXITCODE -ne 0) { throw "cargo build rf_portable_updater failed ($LASTEXITCODE)" }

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

    # Stage Portable Lite layout (STRICTLY omits WebView2 installers and dev-tools binaries!)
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

    # Create GPL-3.0-only Corresponding Source archive using git archive
    $srcZipTarget = Join-Path $OutFull "ReelFinch_${Version}_source.zip"
    if (-not $SkipSourceArchive) {
        Write-Output "[5/6] Exporting Corresponding Source archive (git archive)..."
        if (Test-Path $srcZipTarget) { Remove-Item -LiteralPath $srcZipTarget -Force }
        & git archive --format=zip --output=$srcZipTarget HEAD
        if ($LASTEXITCODE -ne 0) { throw "git archive failed ($LASTEXITCODE)" }
        Write-Output "Staged Source ZIP: $srcZipTarget ($((Get-Item $srcZipTarget).Length) bytes)"
    }

    Write-Output "[6/6] Computing SHA256SUMS, signing artifacts, and writing update manifests..."
    $instHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $instTarget).Hash.ToLowerInvariant()
    $portHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $portZipTarget).Hash.ToLowerInvariant()
    $sumLines = New-Object System.Collections.Generic.List[string]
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

    # installer-latest.json points to the default online setup.exe.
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
    $portManifest = [ordered]@{
        version                     = $Version
        package_kind                = "portable"
        arch                        = "x86_64"
        size_bytes                  = $portSize
        min_compatible_data_version = 1
        url                         = "$DownloadBaseUrl/ReelFinch_${Version}_x64-portable.zip"
        sha256                      = $portHash
        signature                   = $portSig
        notes                       = $notesShort
        notes_en                    = $notesEnText
        notes_ar                    = $notesArText
    }
    $instManifestPath = Join-Path $OutFull "installer-latest.json"
    $portManifestPath = Join-Path $OutFull "portable-latest.json"
    [System.IO.File]::WriteAllText($instManifestPath, ($instManifest | ConvertTo-Json -Depth 4) + "`n", [System.Text.UTF8Encoding]::new($false))
    [System.IO.File]::WriteAllText($portManifestPath, ($portManifest | ConvertTo-Json -Depth 4) + "`n", [System.Text.UTF8Encoding]::new($false))

    if ($canSign) {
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
    $notesLines.Add("## Windows x64 Downloads")
    $notesLines.Add("| File | WebView2 | Typical Size | Best For |")
    $notesLines.Add("| --- | --- | --- | --- |")
    if ($WebView2Mode -eq "offline") {
        $notesLines.Add("| ReelFinch_${Version}_x64-setup.exe | Bundled offline installer (no internet needed) | ~387 MB | PCs without internet |")
    } else {
        $notesLines.Add("| ReelFinch_${Version}_x64-setup.exe | Online bootstrapper (downloads from Microsoft if missing) | ~92 MB | Default download on PCs with internet |")
    }
    if ($builtOffline) {
        $notesLines.Add("| ReelFinch_${Version}_x64-offline-setup.exe | Bundled offline standalone x64 installer (no internet needed) | ~387 MB | PCs without internet |")
    }
    $notesLines.Add("| ReelFinch_${Version}_x64-portable.zip | Not included (requires WebView2 already installed) | ~112 MB | USB drives and portable folders |")
    $notesLines.Add("| ReelFinch_${Version}_source.zip | Source archive (GPL-3.0-only) | varies | Building from source |")
    $notesLines.Add("")
    $notesLines.Add("## Integrity and Signing")
    $notesLines.Add("- Verify downloaded files against SHA256SUMS.txt.")
    $notesLines.Add("- Installers, portable ZIP, and update manifests carry detached Minisign .sig files verified before publishing.")
    $notesLines.Add("- Windows Authenticode signing is not yet applied (requires an Authenticode certificate).")
    $notesLines.Add("")
    $notesLines.Add("## License")
    $notesLines.Add("- GNU General Public License v3.0 only (GPL-3.0-only). Corresponding source is attached as ReelFinch_${Version}_source.zip.")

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
