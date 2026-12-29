param(
    [string]$TargetDir = "",
    [switch]$Force
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

if ([string]::IsNullOrWhiteSpace($TargetDir)) {
    $scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
    $TargetDir = Join-Path (Resolve-Path (Join-Path $scriptDir "..")).Path "src-tauri\binaries"
}

# Pinned official Windows x64 tool releases and SHA-256 checksums (RF01).
$pins = @{
    yt_dlp = @{
        Name        = "yt-dlp.exe"
        Url         = "https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp.exe"
        SumsUrl     = "https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/SHA2-256SUMS"
        Sha256      = "4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6"
        Version     = "2026.12.12"
    }
    quickjs = @{
        Name        = "qjs.exe"
        Url         = "https://github.com/quickjs-ng/quickjs/releases/download/v0.19.0/qjs-windows-x86_64.exe"
        Sha256      = "b1315b129faab4fd7fa466946289f33446917476e86cbb5ad523124318e6628c"
        Version     = "v0.19.0"
    }
    ffmpeg_archive = @{
        Url         = "https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip"
        Sha256      = "b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd"
        Version     = "9.1"
        FfmpegSha   = "ed8f66cb877087a96f5bbb40a2944f0e764f2ad8870d5cb647360d912e62bc07"
        FfprobeSha  = "df0199f606faa88e9ad192732a7c3987acfb647663534c297772e17730611a08"
    }
}

function Assert-Sha256([string]$Path, [string]$Expected, [string]$Label) {
    $actual = (Get-FileHash -Path $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    $exp = $Expected.ToLowerInvariant()
    if ($actual -ne $exp) {
        throw "SHA-256 mismatch for $Label! Expected $exp, got $actual"
    }
    Write-Output "VERIFIED $Label sha256=$actual"
}

if (-not (Test-Path $TargetDir)) {
    New-Item -ItemType Directory -Path $TargetDir -Force | Out-Null
}

# 1. yt-dlp.exe
$ytDest = Join-Path $TargetDir $pins.yt_dlp.Name
if ($Force -or -not (Test-Path $ytDest)) {
    $tmp = "$ytDest.tmp"
    Invoke-WebRequest -Uri $pins.yt_dlp.Url -OutFile $tmp -UseBasicParsing
    try {
        Assert-Sha256 -Path $tmp -Expected $pins.yt_dlp.Sha256 -Label "yt-dlp.exe"
        $sumsTmp = "$ytDest.sums.tmp"
        Invoke-WebRequest -Uri $pins.yt_dlp.SumsUrl -OutFile $sumsTmp -UseBasicParsing
        try {
            $sumLine = Get-Content $sumsTmp | Where-Object { $_ -match "\syt-dlp\.exe$" } | Select-Object -First 1
            if (-not $sumLine) { throw "yt-dlp.exe entry missing from official SHA2-256SUMS" }
            $officialSha = ($sumLine -split "\s+")[0].ToLowerInvariant()
            if ($officialSha -ne $pins.yt_dlp.Sha256) {
                throw "Official SHA2-256SUMS disagrees with pinned hash for yt-dlp.exe"
            }
        } finally {
            Remove-Item $sumsTmp -Force -ErrorAction SilentlyContinue
        }
        Move-Item -Path $tmp -Destination $ytDest -Force
    } catch {
        Remove-Item $tmp -Force -ErrorAction SilentlyContinue
        throw
    }
} else {
    Assert-Sha256 -Path $ytDest -Expected $pins.yt_dlp.Sha256 -Label "yt-dlp.exe"
}

# 2. qjs.exe
$qjDest = Join-Path $TargetDir $pins.quickjs.Name
if ($Force -or -not (Test-Path $qjDest)) {
    $tmp = "$qjDest.tmp"
    Invoke-WebRequest -Uri $pins.quickjs.Url -OutFile $tmp -UseBasicParsing
    try {
        Assert-Sha256 -Path $tmp -Expected $pins.quickjs.Sha256 -Label "qjs.exe"
        Move-Item -Path $tmp -Destination $qjDest -Force
    } catch {
        Remove-Item $tmp -Force -ErrorAction SilentlyContinue
        throw
    }
} else {
    Assert-Sha256 -Path $qjDest -Expected $pins.quickjs.Sha256 -Label "qjs.exe"
}

# 3. ffmpeg.exe and ffprobe.exe
$ffDest = Join-Path $TargetDir "ffmpeg.exe"
$fpDest = Join-Path $TargetDir "ffprobe.exe"
$needFf = $Force -or -not (Test-Path $ffDest) -or -not (Test-Path $fpDest)
if ($needFf) {
    $zipTmp = Join-Path $TargetDir "_ffmpeg_archive_tmp.zip"
    $extractDir = Join-Path $TargetDir "_ffmpeg_extract_tmp"
    try {
        Invoke-WebRequest -Uri $pins.ffmpeg_archive.Url -OutFile $zipTmp -UseBasicParsing
        Assert-Sha256 -Path $zipTmp -Expected $pins.ffmpeg_archive.Sha256 -Label "ffmpeg-9.1-essentials_build.zip"
        if (Test-Path $extractDir) { Remove-Item $extractDir -Recurse -Force }
        Expand-Archive -Path $zipTmp -DestinationPath $extractDir -Force
        $ffSrc = Get-ChildItem -Path $extractDir -Recurse -Filter "ffmpeg.exe" | Select-Object -First 1
        $fpSrc = Get-ChildItem -Path $extractDir -Recurse -Filter "ffprobe.exe" | Select-Object -First 1
        if (-not $ffSrc -or -not $fpSrc) {
            throw "ffmpeg.exe or ffprobe.exe missing from archive"
        }
        Assert-Sha256 -Path $ffSrc.FullName -Expected $pins.ffmpeg_archive.FfmpegSha -Label "ffmpeg.exe"
        Assert-Sha256 -Path $fpSrc.FullName -Expected $pins.ffmpeg_archive.FfprobeSha -Label "ffprobe.exe"
        Copy-Item -Path $ffSrc.FullName -Destination $ffDest -Force
        Copy-Item -Path $fpSrc.FullName -Destination $fpDest -Force
    } finally {
        Remove-Item $zipTmp -Force -ErrorAction SilentlyContinue
        Remove-Item $extractDir -Recurse -Force -ErrorAction SilentlyContinue
    }
} else {
    Assert-Sha256 -Path $ffDest -Expected $pins.ffmpeg_archive.FfmpegSha -Label "ffmpeg.exe"
    Assert-Sha256 -Path $fpDest -Expected $pins.ffmpeg_archive.FfprobeSha -Label "ffprobe.exe"
}

Write-Output "All pinned media tools are present and SHA-256 verified in $TargetDir"
