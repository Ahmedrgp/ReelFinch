[CmdletBinding(PositionalBinding = $false)]
param(
    [string]$Version = "",
    [string]$RepoRoot = "",
    [string]$VerifyReleaseDir = "",
    [string]$Pubkey = "",
    [string]$PubkeyFile = "",
    [string]$VerifierExe = "",
    [switch]$RequireOfflineSetup
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

# Windows PowerShell 5.1 leaves $PSScriptRoot empty inside param() defaults when run with -File.
if ([string]::IsNullOrWhiteSpace($RepoRoot)) {
    $RepoRoot = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
}

if ([string]::IsNullOrWhiteSpace($Version)) {
    throw "Missing required parameter: -Version (example: -Version 1.0.1)."
}

$Version = $Version.Trim()
if ($Version -notmatch '^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$') {
    throw "Invalid version format '$Version'. Expected SemVer such as 1.0.1."
}

if ($Version -eq "1.0.0") {
    throw "Refusing version 1.0.0: the legacy private v1.0.0 tag must never be published or overwritten from CI."
}

function Read-Utf8Text([string]$Path) {
    return [System.IO.File]::ReadAllText($Path, [System.Text.Encoding]::UTF8)
}

function Test-CoreAllowedPath([string]$RawPath) {
    if ([string]::IsNullOrWhiteSpace($RawPath)) { return $false }
    if ($RawPath.StartsWith("/") -or $RawPath.StartsWith("\") -or $RawPath.Contains(":")) { return $false }
    $norm = $RawPath.Replace('\', '/')
    if ($norm.EndsWith("/") -or $norm.Contains("//")) { return $false }
    $parts = $norm -split '/'
    foreach ($p in $parts) {
        if ($p -eq "" -or $p -eq "." -or $p -eq "..") { return $false }
    }
    if ($parts.Length -eq 1) {
        $low = $parts[0].ToLowerInvariant()
        return (
            $low -eq "reelfinch.exe" -or
            ($low.StartsWith("rf_") -and $low.EndsWith(".exe") -and $low.Length -gt 7) -or
            ($low.StartsWith("rf_") -and $low.EndsWith(".json") -and $low.Length -gt 8) -or
            $low -eq "license" -or
            $low -eq "notice" -or
            $low -eq "third_party_notices.md"
        )
    }
    if ($parts[0].Equals("browser_extension", [System.StringComparison]::OrdinalIgnoreCase) -and $parts.Length -ge 2) {
        return $true
    }
    return $false
}

function Test-ForbiddenCopy([string]$Text, [string]$Label) {
    $emDash = [char]0x2014
    $enDash = [char]0x2013
    if ($Text.IndexOf($emDash) -ge 0) {
        throw "$Label contains forbidden em-dash (U+2014)."
    }
    if ($Text.IndexOf($enDash) -ge 0) {
        throw "$Label contains forbidden en-dash (U+2013)."
    }

    $bannedEn = @(
        '\bcalm\b',
        '\bquiet\b',
        '\bpeace of mind\b',
        '\bzen\b',
        '\bserene\b',
        '\bminimalist\b',
        '\bseamless(?:ly)?\b',
        '\beffortless(?:ly)?\b',
        '\bdelightful\b',
        '\bpowerful\b',
        '\belegant(?:ly)?\b',
        '\bstreamlined\b',
        '\bcrafted\b',
        '\bcurated\b',
        '\bbespoke\b',
        '\bflagship\b',
        '\bcutting-edge\b',
        '\bnext-gen\b',
        '\bmodern\b',
        '\bintuitive\b',
        '\bfrictionless\b',
        '\brobust\b',
        '\bblazingly fast\b',
        '\bthoughtfully designed\b',
        '\breimagined\b',
        '\belevate\b',
        '\bsupercharge\b',
        '\bunleash\b',
        '\bempower\b',
        '\bsmart\b',
        '\blocal-first\b',
        '\bworkflow\b',
        '\butility\b',
        '\bexperience\b'
    )
    foreach ($pat in $bannedEn) {
        if ([regex]::IsMatch($Text, $pat, [System.Text.RegularExpressions.RegexOptions]::IgnoreCase)) {
            throw "$Label contains banned AI buzzword matching /$pat/."
        }
    }

    $bannedAr = @(
        'هادئة',
        'الهادئ',
        'هادئ',
        'احترافي',
        'احترافية',
        'ذكي',
        'ذكية',
        'سلسة',
        'بكل سلاسة',
        'سلاسة',
        'دقة وموثوقية',
        'فخم',
        'عالمي',
        'متطور',
        'ثوري',
        'مصمم بعناية',
        'تجربة مستخدم متكاملة',
        'سير العمل',
        'بضغطة زر واحدة',
        'أمان تام'
    )
    foreach ($word in $bannedAr) {
        if ($Text.IndexOf($word, [System.StringComparison]::Ordinal) -ge 0) {
            throw "$Label contains banned Arabic marketing filler phrase: '$word'."
        }
    }
}

function Get-CargoPackageVersion([string]$CargoPath) {
    $content = Read-Utf8Text $CargoPath
    $inPackage = $false
    foreach ($rawLine in ($content -split "`r?`n")) {
        $line = $rawLine.Trim()
        if ($line -match '^\[([^\]]+)\]$') {
            $inPackage = ($Matches[1].Trim() -eq "package")
            continue
        }
        if ($inPackage -and $line -match '^version\s*=\s*"([^"]+)"') {
            return $Matches[1]
        }
    }
    throw "Could not find [package].version in $CargoPath"
}

function Get-JsonVersion([string]$JsonPath) {
    $obj = (Read-Utf8Text $JsonPath) | ConvertFrom-Json
    if ($null -eq $obj.PSObject.Properties["version"] -or [string]::IsNullOrWhiteSpace([string]$obj.version)) {
        throw "Missing 'version' field in $JsonPath"
    }
    return ([string]$obj.version).Trim()
}

function Format-CleanPubkey([string]$Raw) {
    $trimmed = $Raw.Trim()
    if ([string]::IsNullOrWhiteSpace($trimmed)) {
        throw "Public key is empty."
    }
    if ($trimmed.StartsWith("untrusted comment:", [System.StringComparison]::Ordinal)) {
        $lines = ($trimmed -split "`r?`n") | ForEach-Object { $_.Trim() } | Where-Object { $_ -ne "" }
        return ($lines -join "`n")
    }
    return ($trimmed -replace '\s', '')
}

function Get-PinnedToolHashesFromFetchScript([string]$FetchScriptPath) {
    $result = @{}
    if (-not (Test-Path -LiteralPath $FetchScriptPath -PathType Leaf)) {
        return $result
    }
    $text = Read-Utf8Text $FetchScriptPath
    if ($text -match 'FfmpegSha\s*=\s*"([0-9a-fA-F]{64})"') { $result["ffmpeg.exe"] = $Matches[1].ToLowerInvariant() }
    if ($text -match 'FfprobeSha\s*=\s*"([0-9a-fA-F]{64})"') { $result["ffprobe.exe"] = $Matches[1].ToLowerInvariant() }
    if ($text -match 'quickjs\s*=\s*@\{[\s\S]*?Sha256\s*=\s*"([0-9a-fA-F]{64})"') { $result["qjs.exe"] = $Matches[1].ToLowerInvariant() }
    return $result
}

# 1. Version parity across all 4 project manifests.
$cargoPath = Join-Path $RepoRoot "src-tauri\Cargo.toml"
$tauriConfPath = Join-Path $RepoRoot "src-tauri\tauri.conf.json"
$packageJsonPath = Join-Path $RepoRoot "package.json"
$extManifestPath = Join-Path $RepoRoot "browser_extension\manifest.json"

$versionChecks = @(
    @{ Label = "src-tauri/Cargo.toml"; Path = $cargoPath; Reader = { param($p) Get-CargoPackageVersion $p } },
    @{ Label = "src-tauri/tauri.conf.json"; Path = $tauriConfPath; Reader = { param($p) Get-JsonVersion $p } },
    @{ Label = "package.json"; Path = $packageJsonPath; Reader = { param($p) Get-JsonVersion $p } },
    @{ Label = "browser_extension/manifest.json"; Path = $extManifestPath; Reader = { param($p) Get-JsonVersion $p } }
)

$mismatches = New-Object System.Collections.Generic.List[string]
foreach ($vc in $versionChecks) {
    if (-not (Test-Path -LiteralPath $vc.Path -PathType Leaf)) {
        $mismatches.Add("$($vc.Label): file missing ($($vc.Path))")
        continue
    }
    $actual = & $vc.Reader $vc.Path
    if ($actual -ne $Version) {
        $mismatches.Add("$($vc.Label): expected '$Version', found '$actual'")
    }
}
if ($mismatches.Count -gt 0) {
    throw ("Version parity check failed:`n  - " + ($mismatches -join "`n  - "))
}
Write-Output "PASS: Version parity confirmed ($Version) across all 4 version files."

# 2. Release notes JSON validation.
$notesPath = Join-Path $RepoRoot "release_notes\$Version.json"
if (-not (Test-Path -LiteralPath $notesPath -PathType Leaf)) {
    throw "Missing release notes file: $notesPath"
}
$notesRaw = Read-Utf8Text $notesPath
Test-ForbiddenCopy -Text $notesRaw -Label "release_notes/$Version.json"
try {
    $notesObj = $notesRaw | ConvertFrom-Json
} catch {
    throw "Invalid JSON in release_notes/$Version.json: $($_.Exception.Message)"
}

if ($null -eq $notesObj.PSObject.Properties["version"] -or ([string]$notesObj.version).Trim() -ne $Version) {
    throw "release_notes/$Version.json version field does not match '$Version'."
}

foreach ($langKey in @("notes_en", "notes_ar")) {
    $prop = $notesObj.PSObject.Properties[$langKey]
    if ($null -eq $prop -or $null -eq $prop.Value -or -not ($prop.Value -is [System.Array])) {
        throw "release_notes/$Version.json must define '$langKey' as a non-empty JSON array of strings."
    }
    if ($prop.Value.Count -lt 1) {
        throw "release_notes/$Version.json '$langKey' array must not be empty."
    }
    foreach ($entry in $prop.Value) {
        if ($null -eq $entry -or -not ($entry -is [string]) -or [string]::IsNullOrWhiteSpace($entry)) {
            throw "release_notes/$Version.json '$langKey' contains an empty or non-string entry."
        }
    }
}
Write-Output "PASS: release_notes/$Version.json valid (EN=$($notesObj.notes_en.Count), AR=$($notesObj.notes_ar.Count))."

# 2b. SETTINGS_VERSION schema-migration guard (MASTER_PLAN Section 5 & RF17-8).
$storeRsPath = Join-Path $RepoRoot "src-tauri\src\store.rs"
if (Test-Path -LiteralPath $storeRsPath -PathType Leaf) {
    $storeRs = Read-Utf8Text $storeRsPath
    if ($storeRs -match 'pub\s+const\s+SETTINGS_VERSION\s*:\s*u32\s*=\s*(\d+)\s*;') {
        $settingsVer = [int]$Matches[1]
        if ($settingsVer -ne 1) {
            throw "SETTINGS_VERSION changed to $settingsVer. Add explicit data schema backup and rollback support before raising SETTINGS_VERSION."
        }
        Write-Output "PASS: SETTINGS_VERSION remains 1."
    }
}

# 2c. Pinned NSIS template CLI version guard (RF21).
$nsisTplPath = Join-Path $RepoRoot "src-tauri\nsis\installer.nsi"
$cliPkgPath = Join-Path $RepoRoot "node_modules\@tauri-apps\cli\package.json"
if ((Test-Path -LiteralPath $nsisTplPath -PathType Leaf) -and (Test-Path -LiteralPath $cliPkgPath -PathType Leaf)) {
    $tplText = Read-Utf8Text $nsisTplPath
    if ($tplText -notmatch 'PINNED_TAURI_CLI_VERSION\s*=\s*(\d+)\.(\d+)\.(\d+)') {
        throw "src-tauri/nsis/installer.nsi is missing PINNED_TAURI_CLI_VERSION=X.Y.Z header."
    }
    $tplMajor = $Matches[1]
    $tplMinor = $Matches[2]
    $tplFull = "$tplMajor.$tplMinor.$($Matches[3])"
    $cliVer = [string]((Read-Utf8Text $cliPkgPath | ConvertFrom-Json).version)
    if ($cliVer -notmatch '^(\d+)\.(\d+)\.(\d+)') {
        throw "Could not parse @tauri-apps/cli version '$cliVer'."
    }
    $cliMajor = $Matches[1]
    $cliMinor = $Matches[2]
    if ($tplMajor -ne $cliMajor -or $tplMinor -ne $cliMinor) {
        throw "NSIS template pinned to @tauri-apps/cli $tplFull, but installed CLI is $cliVer. Review and update src-tauri/nsis/installer.nsi."
    }
    Write-Output "PASS: NSIS template pinned version ($tplFull) matches installed @tauri-apps/cli ($cliVer)."
}

# 3. Optional cryptographic + SHA-256 + size + core allow-list + manifest verification mode.
if (-not [string]::IsNullOrWhiteSpace($VerifyReleaseDir)) {
    $dirFull = [System.IO.Path]::GetFullPath($VerifyReleaseDir)
    if (-not (Test-Path -LiteralPath $dirFull -PathType Container)) {
        throw "Release verification directory not found: $dirFull"
    }
    if ([string]::IsNullOrWhiteSpace($VerifierExe) -or -not (Test-Path -LiteralPath $VerifierExe -PathType Leaf)) {
        throw "Verifier executable (rf_verify_update.exe) not found: $VerifierExe"
    }

    $rawPub = ""
    if (-not [string]::IsNullOrWhiteSpace($PubkeyFile)) {
        if (-not (Test-Path -LiteralPath $PubkeyFile -PathType Leaf)) {
            throw "Public key file not found: $PubkeyFile"
        }
        $rawPub = Read-Utf8Text $PubkeyFile
    } elseif (-not [string]::IsNullOrWhiteSpace($Pubkey)) {
        $rawPub = $Pubkey
    } else {
        throw "Missing public key for verification: supply -Pubkey or -PubkeyFile."
    }
    $cleanPub = Format-CleanPubkey $rawPub

    $tmpPubDir = Join-Path ([System.IO.Path]::GetTempPath()) ("rf_verify_pub_" + [guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Path $tmpPubDir -Force | Out-Null
    $tmpPubPath = Join-Path $tmpPubDir "reelfinch.pub"
    [System.IO.File]::WriteAllText($tmpPubPath, $cleanPub, [System.Text.UTF8Encoding]::new($false))

    try {
        $coreName = "ReelFinch_${Version}_x64-core.zip"
        $setupName = "ReelFinch_${Version}_x64-setup.exe"
        $offlineSetupName = "ReelFinch_${Version}_x64-offline-setup.exe"
        $portableName = "ReelFinch_${Version}_x64-portable.zip"
        $sourceName = "ReelFinch_${Version}_source.zip"

        $corePath = Join-Path $dirFull $coreName
        $setupPath = Join-Path $dirFull $setupName
        $offlineSetupPath = Join-Path $dirFull $offlineSetupName
        $portablePath = Join-Path $dirFull $portableName
        $sourcePath = Join-Path $dirFull $sourceName
        $coreManifestPath = Join-Path $dirFull "core-latest.json"
        $instManifestPath = Join-Path $dirFull "installer-latest.json"
        $portManifestPath = Join-Path $dirFull "portable-latest.json"
        $sumsPath = Join-Path $dirFull "SHA256SUMS.txt"
        $relNotesMdPath = Join-Path $dirFull "RELEASE_NOTES.md"

        $hasCore = Test-Path -LiteralPath $corePath -PathType Leaf
        $hasCoreManifest = Test-Path -LiteralPath $coreManifestPath -PathType Leaf
        $requiredList = @(
            $setupName, "$setupName.sig",
            $portableName, "$portableName.sig",
            "installer-latest.json", "installer-latest.json.sig",
            "portable-latest.json", "portable-latest.json.sig",
            "SHA256SUMS.txt", "RELEASE_NOTES.md"
        )
        if ($hasCore -or $hasCoreManifest) {
            $requiredList += @($coreName, "$coreName.sig", "core-latest.json", "core-latest.json.sig")
        }

        foreach ($reqFile in $requiredList) {
            $p = Join-Path $dirFull $reqFile
            if (-not (Test-Path -LiteralPath $p -PathType Leaf)) {
                throw "Missing required release artifact: $reqFile"
            }
        }

        $hasOffline = Test-Path -LiteralPath $offlineSetupPath -PathType Leaf
        if ($RequireOfflineSetup -and -not $hasOffline) {
            throw "Missing required offline installer: $offlineSetupName"
        }
        if ($hasOffline -and -not (Test-Path -LiteralPath "$offlineSetupPath.sig" -PathType Leaf)) {
            throw "Missing signature file for offline installer: $offlineSetupName.sig"
        }

        # Verify RELEASE_NOTES.md has content and zero forbidden dashes.
        $relNotesText = Read-Utf8Text $relNotesMdPath
        if ([string]::IsNullOrWhiteSpace($relNotesText)) {
            throw "RELEASE_NOTES.md is empty."
        }
        if ($relNotesText.IndexOf([char]0x2014) -ge 0 -or $relNotesText.IndexOf([char]0x2013) -ge 0) {
            throw "RELEASE_NOTES.md contains forbidden U+2013/U+2014 dash."
        }

        # Verify size bounds.
        $mb = 1024L * 1024L
        $setupSize = (Get-Item -LiteralPath $setupPath).Length
        if ($setupSize -le 0 -or $setupSize -gt (100L * $mb)) {
            throw "Size out of bounds for ${setupName}: $setupSize bytes (expected > 0 and <= $(100L * $mb) bytes / 100 MB)."
        }

        if ($hasOffline) {
            $offlineSize = (Get-Item -LiteralPath $offlineSetupPath).Length
            if ($offlineSize -lt (350L * $mb) -or $offlineSize -gt (450L * $mb)) {
                throw "Size out of bounds for ${offlineSetupName}: $offlineSize bytes (expected between $(350L * $mb) and $(450L * $mb) bytes / 350..450 MB)."
            }
        }

        $portableSize = (Get-Item -LiteralPath $portablePath).Length
        if ($portableSize -le 0 -or $portableSize -gt (120L * $mb)) {
            throw "Size out of bounds for ${portableName}: $portableSize bytes (expected > 0 and <= $(120L * $mb) bytes / 120 MB)."
        }

        $coreSize = 0L
        if ($hasCore) {
            $coreSize = (Get-Item -LiteralPath $corePath).Length
            if ($coreSize -le 0 -or $coreSize -gt 8000000L) {
                throw "Size out of bounds for ${coreName}: $coreSize bytes (expected > 0 and <= 8000000 bytes / 8 MB)."
            }
            if ($coreSize -gt 7200000L) {
                Write-Warning "Core ZIP exceeds 7,200,000-byte warning threshold: $coreSize bytes."
            }

            # Verify strict allow-list inside core ZIP.
            Add-Type -AssemblyName System.IO.Compression
            Add-Type -AssemblyName System.IO.Compression.FileSystem
            $cz = [System.IO.Compression.ZipFile]::OpenRead($corePath)
            try {
                $sawManifest = $false
                foreach ($ent in $cz.Entries) {
                    if ($ent.FullName.EndsWith("/") -or $ent.FullName.EndsWith("\")) { continue }
                    if (-not (Test-CoreAllowedPath $ent.FullName)) {
                        throw "Core ZIP contains disallowed entry outside allow-list: '$($ent.FullName)'."
                    }
                    if ($ent.FullName.Equals("rf_manifest.json", [System.StringComparison]::OrdinalIgnoreCase)) {
                        $sawManifest = $true
                    }
                }
                if (-not $sawManifest) {
                    throw "Core ZIP is missing rf_manifest.json."
                }
            } finally {
                $cz.Dispose()
            }
            Write-Output "PASS: Core ZIP allow-list and size budget verified ($coreSize bytes)."
        }

        # Verify SHA256SUMS.txt completeness and every listed hash.
        $sumMap = @{}
        $rawSums = Read-Utf8Text $sumsPath
        $sumLines = @($rawSums -split "`r?`n" | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
        if ($sumLines.Count -lt 2) {
            throw "SHA256SUMS.txt has fewer than 2 entries."
        }
        foreach ($line in $sumLines) {
            if ($line -notmatch '^([0-9a-fA-F]{64})\s+\*?(.+)$') {
                throw "Malformed line in SHA256SUMS.txt: $line"
            }
            $expectedHash = $Matches[1].ToLowerInvariant()
            $fileName = $Matches[2].Trim()
            if ($fileName -match '[\\/]' -or $fileName -eq ".." -or $fileName.Contains("..")) {
                throw "Invalid filename in SHA256SUMS.txt: $fileName"
            }
            if ($sumMap.ContainsKey($fileName)) {
                throw "Duplicate entry in SHA256SUMS.txt: $fileName"
            }
            $targetPath = Join-Path $dirFull $fileName
            if (-not (Test-Path -LiteralPath $targetPath -PathType Leaf)) {
                throw "File listed in SHA256SUMS.txt is missing: $fileName"
            }
            $actualHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $targetPath).Hash.ToLowerInvariant()
            if ($actualHash -ne $expectedHash) {
                throw "SHA-256 mismatch for ${fileName}: expected $expectedHash, got $actualHash."
            }
            $sumMap[$fileName] = $actualHash
        }

        $requiredInSums = New-Object System.Collections.Generic.List[string]
        $requiredInSums.Add($setupName)
        $requiredInSums.Add($portableName)
        if ($hasCore) { $requiredInSums.Add($coreName) }
        if ($hasOffline) { $requiredInSums.Add($offlineSetupName) }
        if (Test-Path -LiteralPath $sourcePath -PathType Leaf) { $requiredInSums.Add($sourceName) }
        foreach ($rf in $requiredInSums) {
            if (-not $sumMap.ContainsKey($rf)) {
                throw "SHA256SUMS.txt is missing required entry: $rf"
            }
        }
        Write-Output "PASS: SHA256SUMS.txt verified ($($sumMap.Count) files)."

        # Verify every .sig file cryptographically with rf_verify_update.exe.
        $sigFiles = @(Get-ChildItem -LiteralPath $dirFull -Filter "*.sig" -File | Sort-Object Name)
        if ($sigFiles.Count -lt 4) {
            throw "Expected at least 4 .sig files in $dirFull, found $($sigFiles.Count)."
        }
        foreach ($sf in $sigFiles) {
            $payloadPath = $sf.FullName.Substring(0, $sf.FullName.Length - 4)
            $payloadName = Split-Path -Leaf $payloadPath
            if (-not (Test-Path -LiteralPath $payloadPath -PathType Leaf)) {
                throw "Signature file '$($sf.Name)' has no matching target file '$payloadName'."
            }
            $prevEap = $ErrorActionPreference
            $ErrorActionPreference = "Continue"
            try {
                $verifyOut = & $VerifierExe --verify-file $payloadPath --sig $sf.FullName --pubkey $tmpPubPath 2>&1
                $verifyExit = $LASTEXITCODE
            } finally {
                $ErrorActionPreference = $prevEap
            }
            if ($verifyExit -ne 0) {
                throw "Cryptographic signature verification failed for ${payloadName}: $($verifyOut | Out-String)"
            }
            Write-Output "PASS: Verified signature for $payloadName."
        }

        # Verify core-latest.json schema if present.
        $coreObj = $null
        if ($hasCoreManifest) {
            $coreObj = (Read-Utf8Text $coreManifestPath) | ConvertFrom-Json
            if ([int]$coreObj.schema -ne 1) { throw "core-latest.json schema must be 1." }
            if ([string]$coreObj.version -ne $Version) { throw "core-latest.json version mismatch." }
            if ([string]$coreObj.package_kind -ne "core") { throw "core-latest.json package_kind must be 'core'." }
            if ([string]$coreObj.arch -ne "x86_64") { throw "core-latest.json arch must be 'x86_64'." }
            if (-not ([string]$coreObj.url).EndsWith("/$coreName")) { throw "core-latest.json url does not target $coreName." }
            if ([long]$coreObj.size_bytes -ne [long]$coreSize) { throw "core-latest.json size_bytes mismatch." }
            if (([string]$coreObj.sha256).ToLowerInvariant() -ne $sumMap[$coreName]) { throw "core-latest.json sha256 mismatch." }
            $expCoreSig = (Read-Utf8Text "$corePath.sig").Trim()
            if (([string]$coreObj.signature).Trim() -ne $expCoreSig) { throw "core-latest.json signature mismatch." }
            if ($null -eq $coreObj.tools -or $null -eq $coreObj.full -or $null -eq $coreObj.full.installer -or $null -eq $coreObj.full.portable) {
                throw "core-latest.json missing required tools or full fallback blocks."
            }
            if (-not ($coreObj.notes_en -is [System.Array]) -or $coreObj.notes_en.Count -lt 1) {
                throw "core-latest.json notes_en must be a non-empty array."
            }
            if (-not ($coreObj.notes_ar -is [System.Array]) -or $coreObj.notes_ar.Count -lt 1) {
                throw "core-latest.json notes_ar must be a non-empty array."
            }
            Write-Output "PASS: Manifest bindings verified for core-latest.json."
        }

        # Verify legacy installer-latest.json & portable-latest.json metadata bindings.
        $portObj = (Read-Utf8Text $portManifestPath) | ConvertFrom-Json
        $portBridgesCore = ([string]$portObj.url).EndsWith("/$coreName")
        if ($portBridgesCore) {
            if ($null -eq $coreObj) {
                throw "portable-latest.json points to $coreName, but core-latest.json is missing."
            }
            $pinnedTools = Get-PinnedToolHashesFromFetchScript (Join-Path $RepoRoot "scripts\fetch_tools.ps1")
            foreach ($tk in $pinnedTools.Keys) {
                $tp = $coreObj.tools.PSObject.Properties[$tk]
                if ($null -eq $tp -or ([string]$tp.Value).ToLowerInvariant() -ne $pinnedTools[$tk]) {
                    throw "portable-latest.json cannot bridge to core ZIP because tool '$tk' hash does not match pinned v1.0.0 hash."
                }
            }
        }

        $manifestChecks = @(
            @{
                Name = "installer-latest.json"
                Path = $instManifestPath
                Kind = "installer"
                TargetName = $setupName
                TargetSize = $setupSize
                TargetHash = $sumMap[$setupName]
                TargetSigPath = "$setupPath.sig"
            },
            @{
                Name = "portable-latest.json"
                Path = $portManifestPath
                Kind = "portable"
                TargetName = if ($portBridgesCore) { $coreName } else { $portableName }
                TargetSize = if ($portBridgesCore) { $coreSize } else { $portableSize }
                TargetHash = if ($portBridgesCore) { $sumMap[$coreName] } else { $sumMap[$portableName] }
                TargetSigPath = if ($portBridgesCore) { "$corePath.sig" } else { "$portablePath.sig" }
            }
        )

        foreach ($mc in $manifestChecks) {
            $mObj = (Read-Utf8Text $mc.Path) | ConvertFrom-Json
            if ([string]$mObj.version -ne $Version) {
                throw "$($mc.Name): version mismatch (expected '$Version', got '$($mObj.version)')."
            }
            if ([string]$mObj.package_kind -ne $mc.Kind) {
                throw "$($mc.Name): package_kind mismatch (expected '$($mc.Kind)', got '$($mObj.package_kind)')."
            }
            if ([string]$mObj.arch -ne "x86_64") {
                throw "$($mc.Name): arch mismatch (expected 'x86_64', got '$($mObj.arch)')."
            }
            if (-not ([string]$mObj.url).EndsWith("/$($mc.TargetName)")) {
                throw "$($mc.Name): url '$($mObj.url)' does not point to '$($mc.TargetName)'."
            }
            if ([long]$mObj.size_bytes -ne [long]$mc.TargetSize) {
                throw "$($mc.Name): size_bytes mismatch (expected $($mc.TargetSize), got $($mObj.size_bytes))."
            }
            if (([string]$mObj.sha256).ToLowerInvariant() -ne $mc.TargetHash) {
                throw "$($mc.Name): sha256 mismatch (expected $($mc.TargetHash), got $($mObj.sha256))."
            }
            $expectedSig = (Read-Utf8Text $mc.TargetSigPath).Trim()
            if (([string]$mObj.signature).Trim() -ne $expectedSig) {
                throw "$($mc.Name): signature field does not match $($mc.TargetName).sig."
            }
            foreach ($nKey in @("notes", "notes_en", "notes_ar")) {
                $np = $mObj.PSObject.Properties[$nKey]
                if ($null -eq $np -or $null -eq $np.Value -or -not ($np.Value -is [string]) -or [string]::IsNullOrWhiteSpace($np.Value)) {
                    throw "$($mc.Name): '$nKey' must be a non-empty string."
                }
            }
            Write-Output "PASS: Manifest bindings verified for $($mc.Name)."
        }

        Write-Output "PASS: Full release verification succeeded for v$Version ($dirFull)."
    } finally {
        Remove-Item -LiteralPath $tmpPubDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
