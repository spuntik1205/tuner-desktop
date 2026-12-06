param(
    [string]$InstallDir = "$env:LOCALAPPDATA\Programs\Tuner",
    [switch]$Purge
)

$ErrorActionPreference = "Stop"

if (Test-Path $InstallDir) {
    Remove-Item -Path $InstallDir -Recurse -Force
    Write-Host "Removed $InstallDir"
}

$StartMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$ShortcutPath = Join-Path $StartMenuDir "Tuner.lnk"
if (Test-Path $ShortcutPath) {
    Remove-Item -Path $ShortcutPath -Force
    Write-Host "Removed $ShortcutPath"
}

$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if (-not [string]::IsNullOrWhiteSpace($UserPath)) {
    $Filtered = ($UserPath -split ';' | Where-Object { $_ -and ($_ -ne $InstallDir) }) -join ';'
    if ($Filtered -ne $UserPath) {
        [Environment]::SetEnvironmentVariable("Path", $Filtered, "User")
        Write-Host "Removed $InstallDir from User PATH."
    }
}

if ($Purge) {
    foreach ($Dir in @(
        (Join-Path $env:APPDATA "tuner"),
        (Join-Path $env:LOCALAPPDATA "tuner")
    )) {
        if (Test-Path $Dir) {
            Remove-Item -Path $Dir -Recurse -Force
            Write-Host "Purged $Dir"
        }
    }
}

Write-Host "Tuner uninstalled."
