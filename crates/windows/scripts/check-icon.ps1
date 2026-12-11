# Fails unless each program given carries a loadable app icon (resource 1, crates/windows/assets/icon.rs).
# Windows falls back to its generic program icon without a word when the load fails, so a broken
# .ico or a resource that never got linked only shows on screen. Loads it the ways the programs do:
# 16 and 32 px (the tray's small-icon size) and the default size shared (GPUI's window class).
#
#   pwsh crates\windows\scripts\check-icon.ps1 target\ci\deepfield.exe target\ci\deepfield-wallpaper.exe

$ErrorActionPreference = 'Stop'
if (-not $args) { throw 'usage: check-icon.ps1 <program.exe>...' }

Add-Type -Namespace DeepField -Name Native -MemberDefinition @'
[DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
public static extern IntPtr LoadLibraryExW(string path, IntPtr file, uint flags);
[DllImport("user32.dll", SetLastError = true)]
public static extern IntPtr LoadImageW(IntPtr module, IntPtr name, uint type, int cx, int cy, uint flags);
[DllImport("kernel32.dll", SetLastError = true)]
public static extern bool FreeLibrary(IntPtr module);
'@

$IMAGE_ICON = 1
$LR_DEFAULTSIZE = 0x40
$LR_SHARED = 0x8000
$failed = 0
foreach ($exe in $args) {
    # LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE: reads its resources without running it
    $module = [DeepField.Native]::LoadLibraryExW((Resolve-Path $exe).Path, [IntPtr]::Zero, 0x22)
    if ($module -eq [IntPtr]::Zero) { throw "could not open $exe" }
    # package.ps1 runs this inside its own PowerShell process and signs these files next, and a
    # module left loaded keeps its file open until that process ends, so signtool found them in use
    try {
        foreach ($load in @(16, 0), @(32, 0), @(0, ($LR_DEFAULTSIZE -bor $LR_SHARED))) {
            $size, $flags = $load
            $icon = [DeepField.Native]::LoadImageW($module, [IntPtr]1, $IMAGE_ICON, $size, $size, $flags)
            $what = if ($size) { "$size px" } else { 'the default size' }
            if ($icon -eq [IntPtr]::Zero) {
                $code = [Runtime.InteropServices.Marshal]::GetLastWin32Error()
                Write-Host "::error::$exe has no icon 1 at $what (error $code)"
                $failed++
            } else {
                Write-Host "$exe icon 1 at $what loads"
            }
        }
    } finally { [void][DeepField.Native]::FreeLibrary($module) }
}
exit [int]($failed -gt 0)
