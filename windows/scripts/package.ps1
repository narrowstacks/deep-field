# Builds the Windows installer: windows\dist\DeepField-<version>-Windows-x64.exe.
#
#   pwsh windows\scripts\package.ps1                  # build, stage, sign (if set up), installer
#   pwsh windows\scripts\package.ps1 -SkipBuild       # reuse the last dist builds
#
# Steps: the three programs with the dist profile (thin LTO), staged in windows\dist\stage beside
# the DXC compiler DLLs (from the Windows SDK), WinSparkle (pinned, checked by its hash), the
# Earth maps, the license and an icon made from Design\Icons\AppIcon.png; then Inno Setup.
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
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$windows = Split-Path -Parent $PSScriptRoot
$repo = Split-Path -Parent $windows
if (-not $Version) { $Version = (Get-Content "$repo\VERSION" -Raw).Trim() }
$dist = Join-Path $windows 'dist'
$stage = Join-Path $dist 'stage'
$cache = Join-Path $dist 'cache'

$WinSparkleVersion = '0.9.4'
$WinSparkleSha256 = '6037df37fc263bd1650a1c4949681a9d40ffe991d01f35892a406cb5d103c976'

function Step($text) { Write-Host "==> $text" -ForegroundColor Cyan }

function Invoke-Checked {
    param([string]$Exe, [string[]]$Arguments, [string]$Dir = $PWD)
    Push-Location $Dir
    try {
        & $Exe @Arguments
        if ($LASTEXITCODE -ne 0) { throw "$Exe $($Arguments -join ' ') failed ($LASTEXITCODE)" }
    } finally { Pop-Location }
}

# The newest Windows SDK folder holding all of `names`.
function Find-SdkBin([string[]]$names) {
    $root = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
    $dirs = Get-ChildItem $root -Directory -ErrorAction SilentlyContinue | Where-Object Name -match '^\d+\.' |
        Sort-Object { [version]$_.Name } -Descending
    foreach ($d in $dirs) {
        $x64 = Join-Path $d.FullName 'x64'
        if (-not ($names | Where-Object { -not (Test-Path (Join-Path $x64 $_)) })) { return $x64 }
    }
    throw "No Windows SDK under $root has $($names -join ' and ') (install the Windows SDK)"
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

# A multi-size .ico with PNG entries (Windows Vista on reads them), for the setup, the Start menu
# entry and Apps & features.
function New-Icon([string]$png, [string]$out) {
    Add-Type -AssemblyName System.Drawing
    $src = [System.Drawing.Image]::FromFile($png)
    $sizes = 16, 24, 32, 48, 64, 128, 256
    $blobs = foreach ($s in $sizes) {
        $bmp = New-Object System.Drawing.Bitmap $s, $s
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
        $g.DrawImage($src, 0, 0, $s, $s)
        $ms = New-Object System.IO.MemoryStream
        $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
        $g.Dispose(); $bmp.Dispose()
        , $ms.ToArray()
    }
    $src.Dispose()
    $fs = [System.IO.File]::Create($out)
    $w = New-Object System.IO.BinaryWriter $fs
    $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
    $offset = 6 + 16 * $sizes.Count
    for ($i = 0; $i -lt $sizes.Count; $i++) {
        $s = $sizes[$i]; $len = $blobs[$i].Length
        $w.Write([byte]($s % 256)); $w.Write([byte]($s % 256))   # 256 is written as 0
        $w.Write([byte]0); $w.Write([byte]0)
        $w.Write([uint16]1); $w.Write([uint16]32)
        $w.Write([uint32]$len); $w.Write([uint32]$offset)
        $offset += $len
    }
    foreach ($b in $blobs) { $w.Write($b) }
    $w.Dispose()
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
    return Join-Path $out "WinSparkle-$WinSparkleVersion\x64\Release\WinSparkle.dll"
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

if (-not $SkipBuild) {
    Step "Building deepfield and deepfield-wallpaper $Version"
    Invoke-Checked cargo @('build', '--profile', 'dist') $windows
    Step 'Building deepfield-settings'
    Invoke-Checked cargo @('build', '--profile', 'dist') (Join-Path $windows 'settings')
}

# MARK: stage

Step "Staging in $stage"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force $stage | Out-Null
# the workspace (Cargo.toml at the repo root) builds into the root's target folder
Copy-Item "$repo\target\dist\deepfield.exe", "$repo\target\dist\deepfield-wallpaper.exe" $stage
Copy-Item "$windows\settings\target\dist\deepfield-settings.exe" $stage
$dxc = Find-SdkBin @('dxcompiler.dll', 'dxil.dll')
Copy-Item "$dxc\dxcompiler.dll", "$dxc\dxil.dll" $stage
Copy-Item (Get-WinSparkle) $stage
Copy-Item "$repo\Resources\Earth" (Join-Path $stage 'Earth') -Recurse
Copy-Item "$repo\LICENSE" (Join-Path $stage 'LICENSE.txt')
New-Icon "$repo\Design\Icons\AppIcon.png" (Join-Path $stage 'DeepField.ico')

# the staged copy reports the version this installer is for
$reported = & (Join-Path $stage 'deepfield.exe') version
if ($reported -ne $Version) { throw "deepfield.exe says $reported, but this is $Version (rebuild without -SkipBuild)" }

Step 'Rendering the installer artwork'
New-InstallerArt (Join-Path $stage 'deepfield.exe') "$repo\Design\Icons\AppIcon.png" (Join-Path $stage 'Art')

Invoke-Sign @((Join-Path $stage 'deepfield.exe'), (Join-Path $stage 'deepfield-wallpaper.exe'), (Join-Path $stage 'deepfield-settings.exe'))

# MARK: installer

Step 'Building the installer'
$iscc = Find-Iscc
Invoke-Checked $iscc @('/Q', "/DVersion=$Version", "/DStage=$stage", "/DOutput=$dist", (Join-Path $windows 'installer\DeepField.iss'))
$setup = Join-Path $dist "DeepField-$Version-Windows-x64.exe"
Invoke-Sign @($setup)
Step "Wrote $setup ($([math]::Round((Get-Item $setup).Length / 1MB, 1)) MB)"
