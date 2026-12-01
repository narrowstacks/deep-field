# Builds everything for development: the root workspace (deepfield.exe, deepfield-wallpaper.exe)
# and the Customize window's own workspace (deepfield-settings.exe), with the same profile.
#
#   pwsh windows\scripts\dev.ps1                # release builds
#   pwsh windows\scripts\dev.ps1 -Debug         # debug builds
#   pwsh windows\scripts\dev.ps1 -Test          # also run the tests of both workspaces
#   pwsh windows\scripts\dev.ps1 -Run           # then (re)start the wallpaper
#   pwsh windows\scripts\dev.ps1 -DryRun        # print the commands, build nothing
#
# The two workspaces build into different target folders and building one never rebuilds the
# other, so a wallpaper built alone can open an old Customize window. This builds both and prints
# each program's timestamp. cargo reads CARGO_BUILD_JOBS itself.

[CmdletBinding()]
param(
    [switch]$Debug,
    [switch]$Test,
    [switch]$Run,
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
$windows = Split-Path -Parent $PSScriptRoot
$repo = Split-Path -Parent $windows
$settings = Join-Path $windows 'settings'
$profileName = if ($Debug) { 'debug' } else { 'release' }
$profileArgs = if ($Debug) { @() } else { @('--release') }

function Step($text) { Write-Host "==> $text" -ForegroundColor Cyan }

function Invoke-Checked {
    param([string]$Exe, [string[]]$Arguments, [string]$Dir = $PWD)
    if ($DryRun) { Write-Host "dry run: $Exe $($Arguments -join ' ')  (in $Dir)"; return }
    Push-Location $Dir
    try {
        & $Exe @Arguments
        if ($LASTEXITCODE -ne 0) { throw "$Exe $($Arguments -join ' ') failed ($LASTEXITCODE)" }
    } finally { Pop-Location }
}

Step "Building deepfield and deepfield-wallpaper ($profileName)"
Invoke-Checked cargo (@('build') + $profileArgs) $repo
Step "Building deepfield-settings ($profileName)"
Invoke-Checked cargo (@('build') + $profileArgs) $settings

if ($Test) {
    Step 'Testing the root workspace'
    Invoke-Checked cargo @('test', '--workspace', '--lib') $repo
    Step 'Testing deepfield-settings'
    Invoke-Checked cargo @('test') $settings
}

$cli = Join-Path $repo "target\$profileName\deepfield.exe"
$wallpaper = Join-Path $repo "target\$profileName\deepfield-wallpaper.exe"
$exes = @($cli, $wallpaper, (Join-Path $settings "target\$profileName\deepfield-settings.exe"))

if ($DryRun) {
    if ($Run) { Write-Host "dry run: $cli quit, then start $wallpaper" }
    return
}

Step 'Built'
foreach ($exe in $exes) {
    if (-not (Test-Path $exe)) { throw "$exe was not built" }
    '{0:yyyy-MM-dd HH:mm:ss}  {1}' -f (Get-Item $exe).LastWriteTime, $exe
}

if ($Run) {
    Step 'Restarting the wallpaper'
    # quit waits for the old process to go, and fails harmlessly when none is running
    & $cli quit *> $null
    Start-Process $wallpaper
}
