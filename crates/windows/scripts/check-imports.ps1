# Fails unless Media Foundation (mfplat.dll, mfreadwrite.dll) is delay-loaded in the programs
# that save movies and absent from the wallpaper. Windows' N editions leave it out until the Media
# Feature Pack is added, and the loader refuses to start a program that imports it the usual way
# (crates/windows/assets/media_foundation.rs). Reads the import tables with dumpbin /dependents.
#
#   pwsh crates\windows\scripts\check-imports.ps1 target\ci\deepfield.exe target\ci\deepfield-wallpaper.exe

$ErrorActionPreference = 'Stop'
if (-not $args) { throw 'usage: check-imports.ps1 <program.exe>...' }

$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if (-not (Test-Path $vswhere)) { throw "no vswhere.exe at $vswhere (the Visual Studio Build Tools have dumpbin)" }
$dumpbin = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 `
    -find 'VC\Tools\MSVC\**\bin\Hostx64\x64\dumpbin.exe' | Select-Object -First 1
if (-not $dumpbin) { throw 'dumpbin.exe not found (install the Visual Studio C++ build tools)' }

$media = 'mfplat.dll', 'mfreadwrite.dll'
$failed = 0
foreach ($exe in $args) {
    $out = & $dumpbin /nologo /dependents (Resolve-Path $exe).Path
    if ($LASTEXITCODE) { throw "dumpbin failed on $exe ($LASTEXITCODE)" }
    # "Image has the following dependencies:" then the normal imports, one per line, then
    # "Image has the following delay load dependencies:" and the delayed ones, then "Summary"
    $normal = @(); $delayed = @(); $section = $null
    foreach ($line in $out) {
        if ($line -match 'following delay load dependencies') { $section = 'delayed' }
        elseif ($line -match 'following dependencies') { $section = 'normal' }
        elseif ($line -match '^\s*Summary') { $section = $null }
        elseif ($section -and $line -match '^\s+(\S+\.dll)\s*$') {
            if ($section -eq 'normal') { $normal += $Matches[1].ToLower() } else { $delayed += $Matches[1].ToLower() }
        }
    }
    # every program imports kernel32 the usual way: none means the output wasn't read right
    if ($normal -notcontains 'kernel32.dll') { Write-Host ($out | Out-String); throw "could not read the imports of $exe" }
    $wallpaper = (Split-Path $exe -Leaf) -eq 'deepfield-wallpaper.exe'
    foreach ($dll in $media) {
        if ($normal -contains $dll) {
            Write-Host "::error::$exe imports $dll at load time, so it won't start on Windows N without the Media Feature Pack"
            $failed++
        } elseif ($wallpaper -and $delayed -contains $dll) {
            Write-Host "::error::$exe delay-loads $dll, but the wallpaper never writes movies"
            $failed++
        } elseif (-not $wallpaper -and $delayed -notcontains $dll) {
            # the command line and the Customize window write movies, so a missing entry means the
            # output or the movie code changed, and this check no longer proves anything
            Write-Host "::error::$exe doesn't delay-load $dll (dependencies: $($normal -join ', '); delayed: $($delayed -join ', '))"
            $failed++
        } else {
            $how = if ($wallpaper) { 'no import of' } else { 'delay-loads' }
            Write-Host "$exe $how $dll"
        }
    }
}
exit [int]($failed -gt 0)
