[CmdletBinding(PositionalBinding = $false)]
param(
    [string]$RepoRoot = "",
    [string]$PatternFile = "",
    [string[]]$ArtifactPaths = @(),
    [string]$ReportPath = ""
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

# Windows PowerShell 5.1 leaves $PSScriptRoot empty inside param() defaults when run with -File.
if ([string]::IsNullOrWhiteSpace($RepoRoot)) {
    $RepoRoot = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
}

# Build runtime-derived forbidden patterns without hardcoding personal values in tracked code.
$patterns = New-Object System.Collections.Generic.List[object]

function Add-Pattern([string]$Category, [string]$Value, [bool]$IsRegex = $false, [bool]$CaseSensitive = $false) {
    if ([string]::IsNullOrWhiteSpace($Value)) { return }
    $patterns.Add([pscustomobject]@{
        Category      = $Category
        Value         = $Value
        IsRegex       = $IsRegex
        CaseSensitive = $CaseSensitive
    })
}

# Host-derived user identity checks (computed dynamically at runtime)
$runtimeUser = $env:USERNAME
if (-not [string]::IsNullOrWhiteSpace($runtimeUser) -and $runtimeUser.Length -ge 2) {
    $escapedUser = [regex]::Escape($runtimeUser)
    Add-Pattern -Category "host_username_path" -Value ("(?i)Users[\\/]" + $escapedUser + "(?:[\\/]|$|\s|['""])") -IsRegex $true
    if ($runtimeUser.Length -ge 4) {
        Add-Pattern -Category "host_username_token" -Value ("(?i)\b" + $escapedUser + "\b") -IsRegex $true
    } else {
        # Short usernames (2-3 chars) are checked in path/email/author contexts to avoid false positives in hex/code
        Add-Pattern -Category "host_username_short_context" -Value ("(?i)(?:user(?:name)?|author|owner|home|desktop|documents|downloads)[\\/:=\s]+" + $escapedUser + "\b") -IsRegex $true
        Add-Pattern -Category "host_username_exact_word" -Value ("\b" + $escapedUser + "\b") -IsRegex $true -CaseSensitive $true
    }
}

if (-not [string]::IsNullOrWhiteSpace($env:USERPROFILE)) {
    Add-Pattern -Category "host_userprofile_path" -Value ([regex]::Escape($env:USERPROFILE)) -IsRegex $true
    $slashProfile = $env:USERPROFILE.Replace("\", "/")
    Add-Pattern -Category "host_userprofile_posix_path" -Value ([regex]::Escape($slashProfile)) -IsRegex $true
}

# Generic secret, forbidden dash, and personal email checks
Add-Pattern -Category "em_dash_u2014" -Value ([char]0x2014).ToString()
Add-Pattern -Category "en_dash_u2013" -Value ([char]0x2013).ToString()
Add-Pattern -Category "private_key_header" -Value ("BEGIN " + "(?:RSA |EC |OPENSSH |PGP )?PRIVATE KEY") -IsRegex $true
Add-Pattern -Category "github_token" -Value ("gh" + "[pousr]_[A-Za-z0-9_]{20,}") -IsRegex $true
Add-Pattern -Category "aws_access_key" -Value ("AK" + "IA[0-9A-Z]{16}") -IsRegex $true
Add-Pattern -Category "minisign_secret_header" -Value ("untrusted comment: " + "minisign encrypted secret key")
Add-Pattern -Category "legacy_mit_notice" -Value ("Permission is hereby " + "granted, free of charge, to any person obtaining a copy")
Add-Pattern -Category "personal_email" -Value ("(?i)(?<![A-Za-z0-9._%+-])(?!reelfinch-dev@users\.noreply\.github\.com|gnu@gnu\.org|example\.com|example\.org|licenses@fsf\.org|noreply@)[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}") -IsRegex $true
Add-Pattern -Category "legacy_user_dir_literal" -Value ("(?i)C:[\\/]+" + "Users[\\/]+(?!Public\b|Default\b|runneradmin\b)[^\\/\s'""<>|]+") -IsRegex $true

# Optional external pattern file stored outside Git
if (-not [string]::IsNullOrWhiteSpace($PatternFile) -and (Test-Path $PatternFile)) {
    $idx = 0
    foreach ($line in Get-Content -Path $PatternFile -Encoding UTF8) {
        $trimmed = $line.Trim()
        if ([string]::IsNullOrWhiteSpace($trimmed) -or $trimmed.StartsWith("#")) { continue }
        $idx++
        if ($trimmed.Contains("=")) {
            $parts = $trimmed.Split("=", 2)
            Add-Pattern -Category ("external_" + $parts[0].Trim()) -Value $parts[1].Trim()
        } else {
            Add-Pattern -Category ("external_rule_" + $idx) -Value $trimmed
        }
    }
}

$findings = New-Object System.Collections.Generic.List[object]

function Test-Content([string]$Target, [string]$Text, [bool]$AllowKnownEmails = $false, [bool]$SkipShortWord = $false) {
    foreach ($p in $patterns) {
        if ($SkipShortWord -and $p.Category -eq "host_username_exact_word") { continue }
        if ($AllowKnownEmails -and $p.Category -eq "personal_email") { continue }
        $matched = $false
        if ($p.IsRegex) {
            if ($p.CaseSensitive) {
                $matched = [regex]::IsMatch($Text, $p.Value, [System.Text.RegularExpressions.RegexOptions]::None)
            } else {
                $matched = [regex]::IsMatch($Text, $p.Value, [System.Text.RegularExpressions.RegexOptions]::IgnoreCase)
            }
        } else {
            $cmp = if ($p.CaseSensitive) { [System.StringComparison]::Ordinal } else { [System.StringComparison]::OrdinalIgnoreCase }
            $matched = $Text.IndexOf($p.Value, $cmp) -ge 0
        }
        if ($matched) {
            # Never emit raw matched personal values; emit ONLY target and category.
            $findings.Add([pscustomobject]@{
                Target   = $Target
                Category = $p.Category
            })
        }
    }
}

# 1. Scan all tracked Git files (plus LICENSE check excluding standard FSF contact email)
$trackedFiles = & git -C $RepoRoot ls-files
if ($LASTEXITCODE -ne 0) {
    throw "Failed to enumerate tracked files in $RepoRoot"
}

$scannedFiles = 0
foreach ($rel in $trackedFiles) {
    $full = Join-Path $RepoRoot $rel
    if (-not (Test-Path $full -PathType Leaf)) { continue }
    $bytes = [System.IO.File]::ReadAllBytes($full)
    # Skip binary files containing null bytes in first 4096 bytes
    $probeLen = [Math]::Min($bytes.Length, 4096)
    $isBinary = $false
    for ($i = 0; $i -lt $probeLen; $i++) {
        if ($bytes[$i] -eq 0) { $isBinary = $true; break }
    }
    if ($isBinary) { continue }
    $text = [System.Text.Encoding]::UTF8.GetString($bytes)
    $isLicense = ($rel -eq "LICENSE" -or $rel -eq "THIRD_PARTY_NOTICES.md")
    Test-Content -Target ("file:" + $rel) -Text $text -AllowKnownEmails:$isLicense
    $scannedFiles++
}

# 2. Scan full Git commit log metadata and messages
$gitLog = & git -C $RepoRoot log --all --format=fuller
$commitCount = 0
if ($LASTEXITCODE -eq 0 -and $gitLog) {
    $logText = ($gitLog -join "`n")
    $commitCount = (& git -C $RepoRoot rev-list --all --count)
    Test-Content -Target "git:log_metadata_and_messages" -Text $logText
}

# 3. Scan release binary / artifact strings if provided
$scannedArtifacts = 0
foreach ($art in $ArtifactPaths) {
    if (-not (Test-Path $art -PathType Leaf)) {
        Write-Warning ("Artifact path missing: " + (Split-Path $art -Leaf))
        continue
    }
    $bytes = [System.IO.File]::ReadAllBytes($art)
    # Fast vectorized extraction of printable ASCII runs (length >= 6)
    $rawAscii = [System.Text.Encoding]::GetEncoding(28591).GetString($bytes)
    $runs = [regex]::Matches($rawAscii, '[\x20-\x7E]{6,}')
    $sb = New-Object System.Text.StringBuilder($bytes.Length)
    foreach ($m in $runs) {
        [void]$sb.AppendLine($m.Value)
    }
    $asciiText = $sb.ToString()
    $leafName = Split-Path $art -Leaf
    # In compiled PE binaries, skip generic short-word checks and generic email regexes
    # while strictly checking paths, usernames-in-paths, private keys, tokens, and external rules.
    $oldPatterns = $patterns
    $filteredFindingsBefore = $findings.Count
    foreach ($p in $oldPatterns) {
        if ($p.Category -in @("host_username_exact_word", "personal_email", "em_dash_u2014", "en_dash_u2013", "legacy_mit_notice")) { continue }
        $matched = $false
        if ($p.IsRegex) {
            $matched = [regex]::IsMatch($asciiText, $p.Value, [System.Text.RegularExpressions.RegexOptions]::IgnoreCase)
        } else {
            $matched = $asciiText.IndexOf($p.Value, [System.StringComparison]::OrdinalIgnoreCase) -ge 0
        }
        if ($matched) {
            $findings.Add([pscustomobject]@{
                Target   = "artifact:" + $leafName
                Category = $p.Category
            })
        }
    }
    # Also scan UTF-16LE encoding specifically for Windows path patterns
    $utf16Text = [System.Text.Encoding]::Unicode.GetString($bytes)
    foreach ($p in $oldPatterns) {
        if ($p.Category -notin @("host_username_path", "host_userprofile_path", "host_userprofile_posix_path", "legacy_user_dir_literal")) { continue }
        if ([regex]::IsMatch($utf16Text, $p.Value, [System.Text.RegularExpressions.RegexOptions]::IgnoreCase)) {
            $findings.Add([pscustomobject]@{
                Target   = "artifact_utf16:" + $leafName
                Category = $p.Category
            })
        }
    }
    $scannedArtifacts++
}

# 4. Also check git local identity settings (report pass/fail without leaking values)
$localName = (& git -C $RepoRoot config --local --get user.name)
$localEmail = (& git -C $RepoRoot config --local --get user.email)
$identityOk = ($localName -eq "ReelFinch Project") -and ($localEmail -eq "reelfinch-dev@users.noreply.github.com")
if (-not $identityOk) {
    $findings.Add([pscustomobject]@{
        Target   = "git:local_identity"
        Category = "non_neutral_local_git_identity"
    })
}

$roots = @(& git -C $RepoRoot rev-list --max-parents=0 HEAD 2>$null)
$remotes = @(& git -C $RepoRoot remote -v 2>$null)
$tags = @(& git -C $RepoRoot tag 2>$null)

$reportLines = New-Object System.Collections.Generic.List[string]
$reportLines.Add("ReelFinch Privacy and Hygiene Audit")
$reportLines.Add("Tracked text files scanned: $scannedFiles")
$reportLines.Add("Git commits scanned: $commitCount")
$reportLines.Add("Release artifacts scanned: $scannedArtifacts")
$reportLines.Add("Root commit count: $($roots.Count)")
$reportLines.Add("Remote count: $($remotes.Count)")
$reportLines.Add("Tag count: $($tags.Count)")
$reportLines.Add("Neutral local identity check: $(if ($identityOk) { 'PASS' } else { 'FAIL' })")
$reportLines.Add("Total findings: $($findings.Count)")

if ($findings.Count -gt 0) {
    $reportLines.Add("FINDINGS (target and category only, values redacted):")
    foreach ($f in $findings) {
        $reportLines.Add("  - $($f.Target) :: $($f.Category)")
    }
} else {
    $reportLines.Add("RESULT: PASS (0 leaks detected)")
}

$reportText = ($reportLines -join "`r`n") + "`r`n"
if (-not [string]::IsNullOrWhiteSpace($ReportPath)) {
    $parent = Split-Path -Parent $ReportPath
    if ($parent -and -not (Test-Path $parent)) { New-Item -ItemType Directory -Path $parent -Force | Out-Null }
    Set-Content -Path $ReportPath -Value $reportText -Encoding UTF8
}
Write-Output $reportText

if ($findings.Count -gt 0) {
    exit 1
}
exit 0
