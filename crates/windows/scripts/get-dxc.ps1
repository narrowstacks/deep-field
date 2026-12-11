# Downloads the pinned DXC release (once, into -Cache), checks its SHA-256 and prints the folder
# holding -Arch's (x64 or arm64) dxcompiler.dll and dxil.dll. wgpu 30 needs DXC 1.8.2502 or newer
# (Dx12Compiler::DynamicDxc), which a runner's Windows SDK may not have, so the installer ships a
# named release rather than whichever the build machine has. package.ps1 stages it, and CI
# renders every scene with it, so a wrong pin or a new zip layout shows on a pull request.
#
#   pwsh crates\windows\scripts\get-dxc.ps1 -Arch x64

[CmdletBinding()]
param(
    [ValidateSet('x64', 'arm64')]
    [string]$Arch = 'x64',
    [string]$Cache = (Join-Path (Split-Path -Parent $PSScriptRoot) 'dist\cache')
)

$ErrorActionPreference = 'Stop'

$DxcVersion = '1.10.2611'
$DxcZip = 'dxc_2026_11_26.zip'
$DxcSha256 = 'c3a3a2ae487b80907671eb2b141749a875fe316f50de228d1bf20eb96374f113'

New-Item -ItemType Directory -Force $Cache | Out-Null
$zip = Join-Path $Cache "dxc-$DxcVersion.zip"
if (-not (Test-Path $zip)) {
    $ProgressPreference = 'SilentlyContinue'
    Invoke-WebRequest "https://github.com/microsoft/DirectXShaderCompiler/releases/download/v$DxcVersion/$DxcZip" -OutFile $zip
}
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
if ($hash -ne $DxcSha256) {
    Remove-Item $zip
    throw "DXC $DxcVersion download has the wrong SHA-256 ($hash)"
}
$out = Join-Path $Cache "dxc-$DxcVersion"
if (-not (Test-Path $out)) { Expand-Archive $zip $out }
# the zip has a bin folder per architecture
$dll = Get-ChildItem $out -Recurse -Filter 'dxcompiler.dll' |
    Where-Object { $_.Directory.Name -eq $Arch -and (Test-Path (Join-Path $_.DirectoryName 'dxil.dll')) } |
    Select-Object -First 1
if (-not $dll) { throw "DXC $DxcVersion has no $Arch dxcompiler.dll and dxil.dll side by side" }
Write-Output $dll.DirectoryName
