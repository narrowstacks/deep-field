# Builds the Windows installer: windows\dist\DeepField-<version>-Windows-<arch>.exe.
#
#   pwsh windows\scripts\package.ps1                  # build, stage, sign (if set up), installer
#   pwsh windows\scripts\package.ps1 -Arch arm64      # the same for Windows on Arm
#   pwsh windows\scripts\package.ps1 -SkipBuild       # reuse the last dist builds
#
# -Arch picks the programs' architecture, x64 (the default) or arm64. An arm64 installer builds on
# an x64 machine (the MSVC ARM64 build tools and `rustup target add aarch64-pc-windows-msvc`), and
# since its programs can't run there, a quick deepfield.exe for the machine itself is built too, to
# check the version and render the installer's artwork. The signing tools stay x64 either way: Azure Artifact
# Signing's client only comes for x86 and x64.
#
# Steps: the three programs with the dist profile (thin LTO), staged in windows\dist\stage beside
# the DXC compiler DLLs and WinSparkle (each a pinned release, checked by its hash), the Earth
# maps, the license and the icon (windows\assets\DeepField.ico); then every scene is rendered with
# that DXC (check-scenes.ps1), and Inno Setup makes the installer.
#
# Signing happens when one of these is set, and is skipped with a warning otherwise:
#   WINDOWS_SIGN_PFX_B64, WINDOWS_SIGN_PFX_PASSWORD     a code signing certificate (.pfx, base64)
#   AZURE_SIGNING_ENDPOINT, AZURE_SIGNING_ACCOUNT, AZURE_SIGNING_PROFILE
#                                                      Azure Artifact Signing, authenticated with
#                                                      AZURE_TENANT_ID, AZURE_CLIENT_ID and
#                                                      AZURE_CLIENT_SECRET
# Our three programs and the setup are signed; the DLLs keep their makers' signatures.

[CmdletBinding()]
param(
    [string]$Version,
    [ValidateSet('x64', 'arm64')]
    [string]$Arch = 'x64',
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$windows = Split-Path -Parent $PSScriptRoot
$repo = Split-Path -Parent $windows
if (-not $Version) { $Version = (Get-Content "$repo\VERSION" -Raw).Trim() }
$dist = Join-Path $windows 'dist'
$stage = Join-Path $dist 'stage'
$cache = Join-Path $dist 'cache'
$triple = @{ x64 = 'x86_64-pc-windows-msvc'; arm64 = 'aarch64-pc-windows-msvc' }[$Arch]
$hostArch = if ([System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture -eq 'Arm64') { 'arm64' } else { 'x64' }

$WinSparkleVersion = '0.9.4'
$WinSparkleSha256 = '6037df37fc263bd1650a1c4949681a9d40ffe991d01f35892a406cb5d103c976'
# wgpu 30 needs DXC 1.8.2502 or newer (Dx12Compiler::DynamicDxc), which a runner's Windows SDK
# may not have, so a named release is shipped rather than whichever the build machine has
$DxcVersion = '1.10.2611'
$DxcZip = 'dxc_2026_11_26.zip'
$DxcSha256 = 'c3a3a2ae487b80907671eb2b141749a875fe316f50de228d1bf20eb96374f113'

function Step($text) { Write-Host "==> $text" -ForegroundColor Cyan }

function Invoke-Checked {
    param([string]$Exe, [string[]]$Arguments, [string]$Dir = $PWD)
    Push-Location $Dir
    try {
        & $Exe @Arguments
        if ($LASTEXITCODE -ne 0) { throw "$Exe $($Arguments -join ' ') failed ($LASTEXITCODE)" }
    } finally { Pop-Location }
}

# The newest Windows SDK folder for `arch` (x64 or arm64) holding all of `names`.
function Find-SdkBin([string[]]$names, [string]$arch = 'x64') {
    $root = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
    $dirs = Get-ChildItem $root -Directory -ErrorAction SilentlyContinue | Where-Object Name -match '^\d+\.' |
        Sort-Object { [version]$_.Name } -Descending
    foreach ($d in $dirs) {
        $bin = Join-Path $d.FullName $arch
        if (-not ($names | Where-Object { -not (Test-Path (Join-Path $bin $_)) })) { return $bin }
    }
    throw "No Windows SDK under $root has $arch $($names -join ' and ') (install the Windows SDK)"
}

# Inno Setup 7: the installer's dark style and background image need it, so an older one on the
# PATH is passed over.
function Find-Iscc {
    foreach ($base in $env:ProgramFiles, ${env:ProgramFiles(x86)}, "$env:LOCALAPPDATA\Programs") {
        $p = Join-Path $base 'Inno Setup 7\ISCC.exe'
        if (Test-Path $p) { return $p }
    }
    throw 'Inno Setup 7 not found (winget install JRSoftware.InnoSetup)'
}

# The installer's artwork in windows\dist\stage\Art: the Black Hole scene as the wizard's
# background, and the app icon for its corner, each rendered at every size Inno Setup picks
# between by DPI (its image areas at 100% to 250%), so the dither pixels are never resampled.
function New-InstallerArt([string]$cli, [string]$png, [string]$out) {
    New-Item -ItemType Directory -Force $out | Out-Null
    foreach ($size in '596x432', '796x576', '994x720', '1193x864', '1272x922', '1471x1066', '1630x1148') {
        # a calm moment with no sky events, so every size shows the same frame
        Invoke-Checked $cli @('--snapshot', (Join-Path $out "back-$size.png"), '--defaults', '--scene', 'blackHole',
                              '--size', $size, '--time', '300', '--no-events')
    }
    Add-Type -AssemblyName System.Drawing
    $src = [System.Drawing.Image]::FromFile($png)
    foreach ($s in 58, 77, 97, 116, 124, 143, 159) {
        $bmp = New-Object System.Drawing.Bitmap $s, $s
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
        $g.DrawImage($src, 0, 0, $s, $s)
        $bmp.Save((Join-Path $out "icon-$s.png"), [System.Drawing.Imaging.ImageFormat]::Png)
        $g.Dispose(); $bmp.Dispose()
    }
    $src.Dispose()
}

function Get-WinSparkle {
    New-Item -ItemType Directory -Force $cache | Out-Null
    $zip = Join-Path $cache "WinSparkle-$WinSparkleVersion.zip"
    if (-not (Test-Path $zip)) {
        Invoke-WebRequest "https://github.com/vslavik/winsparkle/releases/download/v$WinSparkleVersion/WinSparkle-$WinSparkleVersion.zip" -OutFile $zip
    }
    $hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
    if ($hash -ne $WinSparkleSha256) {
        Remove-Item $zip
        throw "WinSparkle $WinSparkleVersion download has the wrong SHA-256 ($hash)"
    }
    $out = Join-Path $cache "WinSparkle-$WinSparkleVersion"
    if (-not (Test-Path $out)) { Expand-Archive $zip $out }
    # the zip has a build per architecture: Win32, x64 and ARM64
    $folder = @{ x64 = 'x64'; arm64 = 'ARM64' }[$Arch]
    return Join-Path $out "WinSparkle-$WinSparkleVersion\$folder\Release\WinSparkle.dll"
}

# The folder in the pinned DXC release holding `arch`'s (x64 or arm64) dxcompiler.dll and
# dxil.dll; the zip has a bin folder per architecture.
function Get-Dxc([string]$arch) {
    New-Item -ItemType Directory -Force $cache | Out-Null
    $zip = Join-Path $cache "dxc-$DxcVersion.zip"
    if (-not (Test-Path $zip)) {
        Invoke-WebRequest "https://github.com/microsoft/DirectXShaderCompiler/releases/download/v$DxcVersion/$DxcZip" -OutFile $zip
    }
    $hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
    if ($hash -ne $DxcSha256) {
        Remove-Item $zip
        throw "DXC $DxcVersion download has the wrong SHA-256 ($hash)"
    }
    $out = Join-Path $cache "dxc-$DxcVersion"
    if (-not (Test-Path $out)) { Expand-Archive $zip $out }
    $dll = Get-ChildItem $out -Recurse -Filter 'dxcompiler.dll' |
        Where-Object { $_.Directory.Name -eq $arch -and (Test-Path (Join-Path $_.DirectoryName 'dxil.dll')) } |
        Select-Object -First 1
    if (-not $dll) { throw "DXC $DxcVersion has no $arch dxcompiler.dll and dxil.dll side by side" }
    return $dll.DirectoryName
}

function Invoke-Sign([string[]]$files) {
    $signtool = Join-Path (Find-SdkBin @('signtool.exe')) 'signtool.exe'
    $common = @('sign', '/fd', 'SHA256', '/td', 'SHA256', '/d', 'Deep Field', '/du', 'https://github.com/narrowstacks/deep-field')
    if ($env:WINDOWS_SIGN_PFX_B64) {
        Step "Signing with the certificate: $($files | Split-Path -Leaf)"
        $pfx = Join-Path ([System.IO.Path]::GetTempPath()) "deepfield-$([guid]::NewGuid()).pfx"
        [System.IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:WINDOWS_SIGN_PFX_B64))
        try {
            Invoke-Checked $signtool ($common + @('/tr', 'http://timestamp.digicert.com', '/f', $pfx, '/p', $env:WINDOWS_SIGN_PFX_PASSWORD) + $files)
        } finally { Remove-Item $pfx -Force -ErrorAction SilentlyContinue }
    } elseif ($env:AZURE_SIGNING_ENDPOINT) {
        Step "Signing with Azure Artifact Signing: $($files | Split-Path -Leaf)"
        $client = Join-Path $cache 'signing-client'
        if (-not (Test-Path $client)) {
            New-Item -ItemType Directory -Force $cache | Out-Null
            $nupkg = Join-Path $cache 'signing-client.zip'
            Invoke-WebRequest 'https://www.nuget.org/api/v2/package/Microsoft.Trusted.Signing.Client' -OutFile $nupkg
            Expand-Archive $nupkg $client
        }
        $dlib = Get-ChildItem $client -Recurse -Filter 'Azure.CodeSigning.Dlib.dll' | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -First 1
        if (-not $dlib) { throw 'Azure.CodeSigning.Dlib.dll (x64) not found in the signing client package' }
        $metadata = Join-Path $cache 'signing-metadata.json'
        @{ Endpoint = $env:AZURE_SIGNING_ENDPOINT; CodeSigningAccountName = $env:AZURE_SIGNING_ACCOUNT
           CertificateProfileName = $env:AZURE_SIGNING_PROFILE } | ConvertTo-Json | Set-Content $metadata
        Invoke-Checked $signtool ($common + @('/tr', 'http://timestamp.acs.microsoft.com', '/dlib', $dlib.FullName, '/dmdf', $metadata) + $files)
    } else {
        Write-Warning "Not signing $($files | Split-Path -Leaf): no certificate is set up (see the top of this script). SmartScreen will warn about unsigned builds."
    }
}

# MARK: build

# Always with --target, so each architecture's programs have their own folder
# (target\<triple>\dist) and an x64 and an arm64 package can be made from one checkout.
if (-not $SkipBuild) {
    Step "Building deepfield and deepfield-wallpaper $Version for $Arch"
    # the programs are the app crate's (app/), over the Windows host crate (windows/)
    Invoke-Checked cargo @('build', '--profile', 'dist', '--target', $triple) (Join-Path $repo 'app')
    Step "Building deepfield-settings for $Arch"
    Invoke-Checked cargo @('build', '--profile', 'dist', '--target', $triple) (Join-Path $repo 'customize')
    if ($Arch -ne $hostArch) {
        # the ci profile (Cargo.toml) builds quickest, and this copy only renders the artwork
        Step "Building a $hostArch deepfield.exe to run here"
        Invoke-Checked cargo @('build', '--profile', 'ci', '--bin', 'deepfield') (Join-Path $repo 'app')
    }
}

# MARK: stage

Step "Staging in $stage"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force $stage | Out-Null
# the workspace (Cargo.toml at the repo root) builds into the root's target folder
Copy-Item "$repo\target\$triple\dist\deepfield.exe", "$repo\target\$triple\dist\deepfield-wallpaper.exe" $stage
Copy-Item "$repo\customize\target\$triple\dist\deepfield-settings.exe" $stage
$programs = 'deepfield.exe', 'deepfield-wallpaper.exe', 'deepfield-settings.exe' | ForEach-Object { Join-Path $stage $_ }
& (Join-Path $PSScriptRoot 'check-icon.ps1') @programs
if ($LASTEXITCODE) { throw 'a program has no loadable app icon' }
& (Join-Path $PSScriptRoot 'check-imports.ps1') @programs
if ($LASTEXITCODE) { throw 'a program imports Media Foundation at load time' }
$dxc = Get-Dxc $Arch
Copy-Item "$dxc\dxcompiler.dll", "$dxc\dxil.dll" $stage
Copy-Item (Get-WinSparkle) $stage
Copy-Item "$repo\Resources\Earth" (Join-Path $stage 'Earth') -Recurse
Copy-Item "$repo\LICENSE" (Join-Path $stage 'LICENSE.txt')
Copy-Item "$repo\windows\assets\DeepField.ico" (Join-Path $stage 'DeepField.ico')

# The staged copy runs here when it's this machine's architecture; otherwise the copy built for
# this machine from the same checkout stands in for it.
$cli = if ($Arch -eq $hostArch) { Join-Path $stage 'deepfield.exe' } else { "$repo\target\ci\deepfield.exe" }
if (-not (Test-Path $cli)) { throw "$cli is missing (rebuild without -SkipBuild)" }

# it reports the version this installer is for
$reported = & $cli version
if ($reported -ne $Version) { throw "deepfield.exe says $reported, but this is $Version (rebuild without -SkipBuild)" }

# Every scene with the DXC that ships, so one the compiler rejects stops the release instead of
# showing a black desktop. The staged programs run here when they're this machine's
# architecture; otherwise the copy built for this machine runs beside the same release's DLLs
# for this machine, in a folder of its own under windows\dist (which finds the repo's Earth maps).
Step "Rendering every scene with DXC $DxcVersion"
$check = Join-Path $dist 'check'
if ($Arch -eq $hostArch) {
    $checkCli = Join-Path $stage 'deepfield.exe'
} else {
    if (Test-Path $check) { Remove-Item $check -Recurse -Force }
    $bin = Join-Path $check 'bin'
    New-Item -ItemType Directory -Force $bin | Out-Null
    $hostDxc = Get-Dxc $hostArch
    Copy-Item $cli, "$hostDxc\dxcompiler.dll", "$hostDxc\dxil.dll" $bin
    $checkCli = Join-Path $bin 'deepfield.exe'
}
& (Join-Path $PSScriptRoot 'check-scenes.ps1') -Exe $checkCli -Compiler DXC -Out (Join-Path $check 'scenes')

Step 'Rendering the installer artwork'
New-InstallerArt $cli "$repo\Design\Icons\AppIcon.png" (Join-Path $stage 'Art')

Invoke-Sign @((Join-Path $stage 'deepfield.exe'), (Join-Path $stage 'deepfield-wallpaper.exe'), (Join-Path $stage 'deepfield-settings.exe'))

# MARK: installer

Step 'Building the installer'
$iscc = Find-Iscc
Invoke-Checked $iscc @('/Q', "/DVersion=$Version", "/DArch=$Arch", "/DStage=$stage", "/DOutput=$dist", (Join-Path $windows 'installer\DeepField.iss'))
$setup = Join-Path $dist "DeepField-$Version-Windows-$Arch.exe"
Invoke-Sign @($setup)
Step "Wrote $setup ($([math]::Round((Get-Item $setup).Length / 1MB, 1)) MB)"
