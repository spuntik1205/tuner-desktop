param(
    [string]$Version = "",
    [string]$InstallDir = "$env:LOCALAPPDATA\Programs\Tuner"
)

$ErrorActionPreference = "Stop"
$RootDir = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $RootDir

$CargoToml = Get-Content "Cargo.toml" -Raw
if ($CargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
    $CrateVersion = $Matches[1]
} else {
    throw "Could not read version from Cargo.toml"
}

$GitSha = ""
if (Get-Command git -ErrorAction SilentlyContinue) {
    try {
        $GitSha = (git rev-parse --short HEAD 2>$null).Trim()
    } catch {
        $GitSha = ""
    }
}

if ([string]::IsNullOrWhiteSpace($Version)) {
    if (-not [string]::IsNullOrWhiteSpace($env:TUNER_BUILD_VERSION)) {
        $BuildVersion = $env:TUNER_BUILD_VERSION
    } elseif (-not [string]::IsNullOrWhiteSpace($GitSha)) {
        $BuildVersion = "$CrateVersion+$GitSha"
    } else {
        $BuildVersion = $CrateVersion
    }
} else {
    $BuildVersion = $Version
}

$env:TUNER_BUILD_VERSION = $BuildVersion
Write-Host "Building Tuner v$BuildVersion..."
cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
$ExeDest = Join-Path $InstallDir "tuner.exe"
Copy-Item "target\release\tuner.exe" $ExeDest -Force
Copy-Item "assets\logo.png" (Join-Path $InstallDir "logo.png") -Force

$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($UserPath -notlike "*$InstallDir*") {
    $NewPath = if ([string]::IsNullOrWhiteSpace($UserPath)) { $InstallDir } else { "$UserPath;$InstallDir" }
    [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
    Write-Host "Added $InstallDir to your User PATH."
}

$StartMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$ShortcutPath = Join-Path $StartMenuDir "Tuner.lnk"
$WshShell = New-Object -ComObject WScript.Shell
$Shortcut = $WshShell.CreateShortcut($ShortcutPath)
$Shortcut.TargetPath = $ExeDest
$Shortcut.WorkingDirectory = $InstallDir
$Shortcut.Description = "Tuner v$BuildVersion"
$Shortcut.Save()

Write-Host "Installed Tuner v$BuildVersion to $ExeDest"
Write-Host "Start Menu shortcut created at $ShortcutPath"
