param(
    [string]$Tag = ""
)

$ErrorActionPreference = "Stop"

function Write-ProgressMarker {
    param([int]$Pct, [string]$Msg)
    Write-Output "TUNER_PROGRESS:${Pct}:${Msg}"
}

$RepoUrl = if ([string]::IsNullOrWhiteSpace($env:TUNER_REPO_URL)) {
    "https://github.com/spuntik1205/tuner-desktop.git"
} else {
    $env:TUNER_REPO_URL
}

Write-ProgressMarker 5 "Preparing update workspace..."

# True when switching versions in this checkout cannot lose work: no uncommitted
# changes to tracked files (Cargo.lock is rewritten by builds, so it is ignored).
function Test-CleanCheckout {
    param([string]$Dir)
    $Changes = git -C $Dir status --porcelain --untracked-files=no -- . ":(exclude)Cargo.lock"
    return ($LASTEXITCODE -eq 0) -and [string]::IsNullOrWhiteSpace("$Changes")
}

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
if ((Test-Path (Join-Path $ScriptDir ".git")) -and (Test-Path (Join-Path $ScriptDir "install.ps1")) -and (Test-CleanCheckout $ScriptDir)) {
    $SrcDir = $ScriptDir
} else {
    $SrcDir = Join-Path $env:LOCALAPPDATA "tuner\src"
}

if (-not (Test-Path (Join-Path $SrcDir ".git"))) {
    Write-ProgressMarker 15 "Cloning Tuner repository..."
    $Parent = Split-Path -Parent $SrcDir
    New-Item -ItemType Directory -Force -Path $Parent | Out-Null
    if (Test-Path $SrcDir) { Remove-Item -Path $SrcDir -Recurse -Force }
    git clone $RepoUrl $SrcDir
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Set-Location $SrcDir
Write-ProgressMarker 25 "Fetching latest changes from GitHub..."
git fetch --tags origin
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

if (-not [string]::IsNullOrWhiteSpace($Tag)) {
    git rev-parse "refs/tags/$Tag" 2>$null | Out-Null
    if ($LASTEXITCODE -eq 0) {
        Write-ProgressMarker 35 "Checking out $Tag..."
        git checkout -f "refs/tags/$Tag"
    } else {
        Write-ProgressMarker 35 "Pulling latest main..."
        git checkout -f main
        git pull --ff-only origin main
    }
} else {
    Write-ProgressMarker 35 "Pulling latest main..."
    git checkout -f main
    git pull --ff-only origin main
}
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-ProgressMarker 45 "Building & installing Tuner..."
& (Join-Path $SrcDir "install.ps1")
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-ProgressMarker 100 "Update installed! Restart Tuner to apply."
