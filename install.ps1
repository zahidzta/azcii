param(
    [string]$Version = "latest"
)

$ErrorActionPreference = "Stop"

$Repo = "zahidzta/azcii"
$AssetName = "azcii-x86_64-pc-windows-msvc.zip"

if ($Version -eq "latest") {
    $BaseUrl = "https://github.com/$Repo/releases/latest/download"
} else {
    $Tag = if ($Version.StartsWith("v")) { $Version } else { "v$Version" }
    $BaseUrl = "https://github.com/$Repo/releases/download/$Tag"
}

$ArchiveUrl = "$BaseUrl/$AssetName"
$ChecksumUrl = "$ArchiveUrl.sha256"

$InstallDir = Join-Path $env:LOCALAPPDATA "azcii\bin"
$TempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("azcii-install-" + [System.Guid]::NewGuid().ToString("N"))

try {
    New-Item -ItemType Directory -Force -Path $TempDir | Out-Null
    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

    $ArchivePath = Join-Path $TempDir $AssetName
    $ChecksumPath = Join-Path $TempDir "$AssetName.sha256"

    Write-Host "Downloading $AssetName from $ArchiveUrl..."
    Invoke-WebRequest -Uri $ArchiveUrl -OutFile $ArchivePath -UseBasicParsing
    Invoke-WebRequest -Uri $ChecksumUrl -OutFile $ChecksumPath -UseBasicParsing

    $ExpectedHash = ([System.IO.File]::ReadAllText($ChecksumPath).Trim() -split '\s+')[0].ToLowerInvariant()
    if ($ExpectedHash -notmatch '^[a-f0-9]{64}$') {
        throw "Invalid SHA-256 checksum file downloaded from $ChecksumUrl"
    }

    $ActualHash = (Get-FileHash -Path $ArchivePath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($ActualHash -ne $ExpectedHash) {
        throw "SHA-256 mismatch for $AssetName. Expected $ExpectedHash, got $ActualHash."
    }

    Expand-Archive -LiteralPath $ArchivePath -DestinationPath $InstallDir -Force

    $ExePath = Join-Path $InstallDir "azcii.exe"
    if (-not (Test-Path $ExePath)) {
        throw "Expected binary azcii.exe was not found in $InstallDir after extraction."
    }

    $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $PathEntries = if ([string]::IsNullOrWhiteSpace($UserPath)) {
        @()
    } else {
        $UserPath -split ';' | Where-Object { -not [string]::IsNullOrWhiteSpace($_) }
    }

    if ($PathEntries -notcontains $InstallDir) {
        $NewUserPath = ($PathEntries + $InstallDir) -join ';'
        [Environment]::SetEnvironmentVariable("Path", $NewUserPath, "User")
        Write-Host "Added $InstallDir to your User PATH."
    }

    $SessionEntries = $env:PATH -split ';'
    if ($SessionEntries -notcontains $InstallDir) {
        $env:PATH = "$env:PATH;$InstallDir"
    }

    Write-Host "Installed azcii to $ExePath"
    Write-Host "Run 'azcii' to launch the terminal camera (restart your terminal if another shell is already open)."
} finally {
    if (Test-Path $TempDir) {
        Remove-Item -Recurse -Force -Path $TempDir -ErrorAction SilentlyContinue
    }
}
