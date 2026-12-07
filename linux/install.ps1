# Installs OpenBoard on Windows for this user, in %LOCALAPPDATA%\Programs\OpenBoard: the app
# (openboard-app.exe) with the GTK files it needs, the agent command (openboard.exe), and a Start
# menu shortcut. Installs the Inter font for this user too. Nothing needs administrator rights.
#
#   powershell -ExecutionPolicy Bypass -File linux\install.ps1
#
# Needs Rust (rustup, MSVC) and GTK 4: unpack GTK4_Gvsbuild_<version>_x64.zip from
# https://github.com/wingtk/gvsbuild/releases into C:\gtk, or name another folder with -Gtk.
param(
    [string]$Gtk = 'C:\gtk',
    [string]$Target = (Join-Path $env:LOCALAPPDATA 'Programs\OpenBoard')
)
$ErrorActionPreference = 'Stop'

$gtkBin = Join-Path $Gtk 'bin'
if (-not (Test-Path "$gtkBin\gtk-4-1.dll")) { throw "No GTK 4 in $Gtk. Unpack the gvsbuild zip there, or pass -Gtk <folder>." }

$running = Get-Process -Name 'openboard-app', 'openboard' -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -and $_.Path.StartsWith("$Target\", 'OrdinalIgnoreCase') }
if ($running) { throw "OpenBoard is running (process $($running.Id -join ', ')). Close it, and agents using it, then run this again." }

function Invoke-CargoBuild([string]$Crate) {
    Push-Location (Join-Path $PSScriptRoot $Crate)
    try {
        & cargo build --release --locked --bin openboard --target-dir target
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed in $Crate" }
    } finally { Pop-Location }
}

# GTK is on the paths for this build only.
$saved = @{}
foreach ($name in 'PATH', 'LIB', 'PKG_CONFIG', 'PKG_CONFIG_PATH') { $saved[$name] = [Environment]::GetEnvironmentVariable($name) }
try {
    $env:PATH = "$gtkBin;$env:PATH"
    $env:LIB = "$Gtk\lib;$env:LIB"
    $env:PKG_CONFIG = "$gtkBin\pkg-config.exe"
    $env:PKG_CONFIG_PATH = "$Gtk\lib\pkgconfig;$Gtk\share\pkgconfig"
    Invoke-CargoBuild '.'
    Invoke-CargoBuild '..\core'
} finally {
    foreach ($name in $saved.Keys) { [Environment]::SetEnvironmentVariable($name, $saved[$name]) }
}

# The session bus stays a while after the app closes, and a running program can't be replaced.
Get-Process -Name 'gdbus' -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -and $_.Path.StartsWith("$Target\", 'OrdinalIgnoreCase') } |
    ForEach-Object { Stop-Process -InputObject $_ -Force; $null = $_.WaitForExit(5000) }

$null = New-Item -ItemType Directory -Force $Target
$app = Join-Path $Target 'openboard-app.exe'
Copy-Item "$PSScriptRoot\target\release\openboard.exe" $app
Copy-Item "$PSScriptRoot\..\core\target\release\openboard.exe" (Join-Path $Target 'openboard.exe')

# The GTK libraries the app uses, and those they use: a library names the ones it loads in its own
# bytes. gdbus.exe runs the session bus that keeps the app to one window.
$latin1 = [Text.Encoding]::GetEncoding(28591)
$libraries = Get-ChildItem $gtkBin -Filter *.dll
$needed = @{}
$queue = New-Object System.Collections.Queue
$queue.Enqueue($app)
$queue.Enqueue("$gtkBin\gdbus.exe")
while ($queue.Count -gt 0) {
    $bytes = $latin1.GetString([IO.File]::ReadAllBytes($queue.Dequeue()))
    foreach ($library in $libraries) {
        if (-not $needed.ContainsKey($library.Name) -and $bytes.IndexOf($library.Name, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
            $needed[$library.Name] = $true
            $queue.Enqueue($library.FullName)
        }
    }
}
$needed.Keys | ForEach-Object { Copy-Item (Join-Path $gtkBin $_) $Target }
Copy-Item "$gtkBin\gdbus.exe" $Target

# What GTK reads at run time: settings schemas (file dialogs) and the icon theme index.
foreach ($file in 'share\glib-2.0\schemas\gschemas.compiled', 'share\icons\hicolor\index.theme') {
    $source = Join-Path $Gtk $file
    if (Test-Path $source) {
        $null = New-Item -ItemType Directory -Force (Split-Path (Join-Path $Target $file))
        Copy-Item $source (Join-Path $Target $file)
    }
}

# Inter, as a font of this user's: loading it inside the app adds two seconds to every start, because
# Pango then reads all of Windows' fonts again. A copy that is installed already stays as it is, since
# Windows keeps fonts open.
$fontKey = 'Software\Microsoft\Windows NT\CurrentVersion\Fonts'
$installed = foreach ($hive in 'HKCU:', 'HKLM:') {
    $key = Get-Item "$hive\$fontKey" -ErrorAction SilentlyContinue
    if ($key) {
        $key.GetValueNames() | ForEach-Object { [string]$key.GetValue($_) } |
            Where-Object { (Split-Path $_ -Leaf) -eq 'InterVariable.ttf' } |
            Where-Object { Test-Path ([IO.Path]::Combine("$env:windir\Fonts", $_)) }
    }
}
if (-not $installed) {
    $font = Join-Path $env:LOCALAPPDATA 'Microsoft\Windows\Fonts\InterVariable.ttf'
    $null = New-Item -ItemType Directory -Force (Split-Path $font)
    if (-not (Test-Path $font)) { Copy-Item "$PSScriptRoot\fonts\InterVariable.ttf" $font }
    if (-not (Test-Path "HKCU:\$fontKey")) { $null = New-Item "HKCU:\$fontKey" }
    $null = New-ItemProperty "HKCU:\$fontKey" -Name 'Inter Variable (TrueType)' -Value $font -PropertyType String -Force
    # Windows reads the key at sign-in; this makes the font usable now.
    $native = Add-Type -Namespace OpenBoard -Name Fonts -PassThru -MemberDefinition @'
[DllImport("gdi32.dll", CharSet = CharSet.Unicode)]
public static extern int AddFontResource(string file);
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern IntPtr SendMessageTimeout(IntPtr window, uint message, IntPtr w, IntPtr l, uint flags, uint milliseconds, out IntPtr result);
'@
    if ($native::AddFontResource($font) -eq 0) { Write-Warning 'Inter shows after you sign in to Windows again.' }
    $result = [IntPtr]::Zero
    # WM_FONTCHANGE to every window, skipping those that hang.
    $null = $native::SendMessageTimeout([IntPtr]0xFFFF, 0x1D, [IntPtr]::Zero, [IntPtr]::Zero, 2, 1000, [ref]$result)
    Write-Output "installed the Inter font for this user: $font"
}

# The shortcut's icon: an .ico file is a short header in front of the PNG.
$png = [IO.File]::ReadAllBytes("$PSScriptRoot\..\site\shared\icons\columns-dark.png")
$ico = Join-Path $Target 'openboard.ico'
$writer = New-Object IO.BinaryWriter([IO.File]::Create($ico))
foreach ($value in 0, 1, 1) { $writer.Write([uint16]$value) }        # reserved, icon, one image
foreach ($value in 0, 0, 0, 0) { $writer.Write([byte]$value) }       # 256 by 256, no palette
foreach ($value in 1, 32) { $writer.Write([uint16]$value) }          # planes, bits per pixel
foreach ($value in $png.Length, 22) { $writer.Write([uint32]$value) } # size, offset
$writer.Write($png)
$writer.Close()

$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'OpenBoard.lnk'
$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
$shortcut.TargetPath = $app
$shortcut.WorkingDirectory = $Target
$shortcut.IconLocation = $ico
$shortcut.Description = 'Plan. Organize. Execute.'
$shortcut.Save()

Write-Output "installed $app"
Write-Output "agent command: $(Join-Path $Target 'openboard.exe')"
