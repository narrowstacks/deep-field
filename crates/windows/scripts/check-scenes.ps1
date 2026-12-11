# Renders every listed scene with one Direct3D 12 shader compiler and fails on any error, or on
# any line the renderer prints that isn't its usual startup trace, so a scene whose HLSL the
# compiler rejects can't ship as a black desktop. Each scene is drawn twice, once in each format
# its scene pass can draw to (below), as each format is a pipeline of its own.
#
#   pwsh crates\windows\scripts\check-scenes.ps1 crates\windows\dist\stage\deepfield.exe            # DXC beside it
#   pwsh crates\windows\scripts\check-scenes.ps1 target\ci\deepfield.exe -Compiler FXC       # FXC only
#
# -Compiler DXC needs dxcompiler.dll and dxil.dll beside the program and checks that those were
# the ones used, not a Windows SDK's. -Compiler FXC points DEEPFIELD_DXC_PATH at a missing file,
# as a machine whose DXC can't load does, so the renderer falls back to FXC. On a runner without
# a GPU both draw with WARP, Direct3D 12's software rasterizer, which compiles the same shaders.
# Prints each render's time: FXC is slow on big shaders, and the wallpaper compiles every scene
# with it at startup on such a machine.

[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string]$Exe,
    [ValidateSet('DXC', 'FXC')]
    [string]$Compiler = 'DXC',
    # where the PNGs go; small, since only compiling matters here and WARP draws on the CPU
    [string]$Out = (Join-Path ([System.IO.Path]::GetTempPath()) "deepfield-scenes-$Compiler"),
    [string]$Size = '320x180'
)

$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null

# The renderer's startup trace (DEEPFIELD_TRACE) and the warnings it gives on the way to a
# software adapter or to FXC. Anything else it prints (a GPU error, a pipeline that failed, a
# missing Earth map) fails the check.
$expected = @(
    '^deepfield: (DXC from |FXC \(|adapter )'
    '^deepfield: (device|bake module|modules|bake pipelines|shaders warm)$'
    '^deepfield: Direct3D 12 with DXC offered only a software adapter; trying FXC$'
    '^deepfield: Direct3D 12 found no adapter with DXC; trying FXC$'
)

# Runs the program with $arguments, returning its exit code and every line it printed. Its
# stderr is merged in, with errors not stopping the script, as Windows PowerShell would
# otherwise throw on the first stderr line.
function Invoke-Deepfield([string[]]$arguments) {
    $ErrorActionPreference = 'Continue'
    $lines = @(& $Exe @arguments 2>&1 | ForEach-Object { "$_" })
    return @{ Code = $LASTEXITCODE; Lines = $lines }
}

# The scene pass draws to linear float light (Rgba16Float) when bloom follows and to 8-bit cells
# otherwise (Renderer::scene_format): the defaults have bloom on, and a config with bloom 0 turns
# it off. Aurora Orbit, Protoplanetary Disk and Dyson Swarm add bloom of their own
# (SceneKind::extra_bloom), so their bloom-0 render is the float format again.
$noBloom = Join-Path $Out 'no-bloom.json'
Set-Content $noBloom '{"bloom": 0}'
$formats = [ordered]@{ bloom = @('--defaults'); 'no-bloom' = @('--config', $noBloom) }

$saved = $env:DEEPFIELD_DXC_PATH
$savedTrace = $env:DEEPFIELD_TRACE
try {
    $env:DEEPFIELD_TRACE = '1'
    if ($Compiler -eq 'FXC') {
        $env:DEEPFIELD_DXC_PATH = Join-Path $Out 'missing\dxcompiler.dll'
    } else {
        Remove-Item Env:DEEPFIELD_DXC_PATH -ErrorAction SilentlyContinue
        $dir = Split-Path -Parent $Exe
        foreach ($dll in 'dxcompiler.dll', 'dxil.dll') {
            if (-not (Test-Path (Join-Path $dir $dll))) { throw "$dll is not beside $Exe" }
        }
    }

    $listed = Invoke-Deepfield @('--list-scenes')
    if ($listed.Code -ne 0) { $listed.Lines | Write-Host; throw "deepfield --list-scenes failed ($($listed.Code))" }
    # one scene a line: its kind, then its title
    $scenes = @($listed.Lines | Where-Object { $_ -match '^\S' } | ForEach-Object { ($_ -split '\s+')[0] })
    if ($scenes.Count -eq 0) { throw 'deepfield --list-scenes listed no scenes' }
    Write-Host "Rendering $($scenes.Count) scenes in $($formats.Count) formats with $Compiler at $Size"

    $failed = @()
    $total = [System.Diagnostics.Stopwatch]::StartNew()
    foreach ($scene in $scenes) {
        foreach ($format in $formats.Keys) {
            $png = Join-Path $Out "$scene-$format.png"
            Remove-Item $png -ErrorAction SilentlyContinue
            $clock = [System.Diagnostics.Stopwatch]::StartNew()
            # a calm moment with no sky events, as the installer's artwork uses
            $run = Invoke-Deepfield (@('--snapshot', $png, '--scene', $scene, '--size', $Size, '--time', '300', '--no-events') + $formats[$format])
            $seconds = $clock.Elapsed.TotalSeconds
            $problems = @()
            if ($run.Code -ne 0) { $problems += "exit code $($run.Code)" }
            $unexpected = @($run.Lines | Where-Object { $line = $_; $line.Trim() -and -not ($expected | Where-Object { $line -match $_ }) })
            if ($unexpected) { $problems += 'unexpected output' }
            # the trace's adapter line ends with the compiler the renderer settled on
            $want = @{ DXC = 'Some(Dxc)'; FXC = 'Some(Fxc)' }[$Compiler]
            if (-not ($run.Lines | Where-Object { $_ -match '^deepfield: adapter ' -and $_.EndsWith($want) })) {
                $problems += "not drawn with $Compiler"
            }
            if ($Compiler -eq 'DXC') {
                # the DLLs beside the program, not a Windows SDK's that the renderer would also find
                $from = $run.Lines | Where-Object { $_ -match '^deepfield: DXC from (.+)$' } | ForEach-Object { $Matches[1].TrimEnd('\') }
                if ($from -ne $dir.TrimEnd('\')) { $problems += "DXC came from $from, not $dir" }
            }
            if (-not $problems -and -not ((Test-Path $png) -and (Get-Item $png).Length -gt 0)) { $problems += 'no image' }
            if ($problems) {
                Write-Host ('{0,-20} {1,-9} {2,6:N1} s  FAILED: {3}' -f $scene, $format, $seconds, ($problems -join ', ')) -ForegroundColor Red
                $run.Lines | ForEach-Object { Write-Host "    $_" }
                $failed += "$scene ($format)"
            } else {
                Write-Host ('{0,-20} {1,-9} {2,6:N1} s' -f $scene, $format, $seconds)
            }
        }
    }
    Write-Host ('{0} renders with {1} in {2:N0} s' -f ($scenes.Count * $formats.Count), $Compiler, $total.Elapsed.TotalSeconds)
    if ($failed) { throw "$($failed.Count) scene renders failed with ${Compiler}: $($failed -join ', ')" }
} finally {
    $env:DEEPFIELD_DXC_PATH = $saved
    $env:DEEPFIELD_TRACE = $savedTrace
}
