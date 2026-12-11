# Builds everything for development: the root workspace (deepfield.exe, deepfield-wallpaper.exe)
# and the Customize window's own workspace (deepfield-settings.exe), with the same profile.
#
#   pwsh crates\windows\scripts\dev.ps1                # release builds
#   pwsh crates\windows\scripts\dev.ps1 -DebugBuild    # debug builds
#   pwsh crates\windows\scripts\dev.ps1 -Test          # also run the tests of both workspaces
#   pwsh crates\windows\scripts\dev.ps1 -Run           # then (re)start the wallpaper
#   pwsh crates\windows\scripts\dev.ps1 -DevShaders    # builds that honor DEEPFIELD_METAL and DEEPFIELD_SHADERS
#   pwsh crates\windows\scripts\dev.ps1 -DryRun        # print the commands, build nothing
#
# The two workspaces build into different target folders and building one never rebuilds the
# other, so a wallpaper built alone can open an old Customize window. This builds both and prints
# each program's timestamp. cargo reads CARGO_BUILD_JOBS itself.

[CmdletBinding()]
param(
    [switch]$DebugBuild,
    [switch]$Test,
    [switch]$Run,
    [switch]$DevShaders,
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
$windows = Split-Path -Parent $PSScriptRoot
$repo = Split-Path -Parent (Split-Path -Parent $windows)
$settings = Join-Path $repo 'crates\customize'
$profileName = if ($DebugBuild) { 'debug' } else { 'release' }
# @(if ...) gives an empty array, not $null, which cargo would receive as an empty argument
$profileArgs = @(if (-not $DebugBuild) { '--release' })

# Releases carry no shader translator; with this the wallpaper and the Customize window's preview do, so shader edits show up without a rebuild
$featureArgs = @(if ($DevShaders) { '--features', 'deepfield/dev-shaders' })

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
Invoke-Checked cargo (@('build') + $profileArgs + $featureArgs) $repo
Step "Building deepfield-settings ($profileName)"
Invoke-Checked cargo (@('build') + $profileArgs + $featureArgs) $settings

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
    # quit waits for the old process to go and exits 0 when none is running; Windows PowerShell 5.1
    # turns anything a program writes to stderr into a terminating error under 'Stop', so relax it
    $ErrorActionPreference = 'Continue'
    & $cli quit 2>&1 | Out-Null
    $ErrorActionPreference = 'Stop'
    Start-Process $wallpaper
}
