# Screenshot window prototype GPUI ke PNG lewat PrintWindow(PW_RENDERFULLCONTENT).
# Windows PowerShell 5.1. Exit 1 bila gambar cuma satu warna (window belum tergambar).
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Out,
    [ValidateSet('light', 'dark')][string]$Appearance = 'light',
    # Diteruskan ke OPENBOARD_VIEW, OPENBOARD_PROJECT (key), dan OPENBOARD_TODAY (YYYY-MM-DD).
    [ValidateSet('', 'home', 'overview', 'board', 'list', 'modules', 'labels', 'archived')][string]$View = '',
    [string]$Project,
    [string]$Today,
    # Diteruskan ke OPENBOARD_TASK: OB-7, OB-7/notes, atau OB-7/history.
    [string]$Task,
    # Diteruskan ke OPENBOARD_OPEN: dialog atau picker yang dibuka sejak start.
    [ValidateSet('', 'new-task', 'new-project', 'project', 'settings', 'search', 'icon', 'theme')][string]$Open = '',
    [string]$Store,
    [string]$Exe
)

$ErrorActionPreference = 'Stop'
$inv = [System.Globalization.CultureInfo]::InvariantCulture
$desktop = Split-Path -Parent $PSScriptRoot
$repo = Split-Path -Parent $desktop
if (-not $Exe) { $Exe = Join-Path $desktop 'target\release\openboard-desktop.exe' }
if (-not (Test-Path $Exe)) { throw "exe tidak ada: $Exe (build dulu: cargo build --release dari desktop/)" }
$Exe = (Resolve-Path $Exe).Path
$Out = [System.IO.Path]::GetFullPath($Out)

Add-Type -AssemblyName System.Drawing
Add-Type -Namespace ObShot -Name Win -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
[DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
'@
# Ukuran window dalam piksel fisik, bukan yang diskalakan DPI.
[void][ObShot.Win]::SetProcessDPIAware()

$work = Join-Path ([System.IO.Path]::GetTempPath()) ("ob-shot-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
$log = Join-Path $work 'start.log'
# Sample data hanya dimuat ke store yang masih kosong, jadi -Store berisi data tidak tersentuh.
$seed = Join-Path $repo 'samples\sample-data.json'
if (-not $Store) { $Store = Join-Path $work 'store.sqlite' }

$p = $null
try {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    $psi.UseShellExecute = $false
    $psi.WorkingDirectory = $work
    $psi.EnvironmentVariables['OPENBOARD_STORE'] = $Store
    $psi.EnvironmentVariables['OPENBOARD_APPEARANCE'] = $Appearance
    $psi.EnvironmentVariables['OPENBOARD_STARTUP_LOG'] = $log
    $psi.EnvironmentVariables['OPENBOARD_SEED'] = $seed
    if ($View) { $psi.EnvironmentVariables['OPENBOARD_VIEW'] = $View }
    if ($Project) { $psi.EnvironmentVariables['OPENBOARD_PROJECT'] = $Project }
    if ($Today) { $psi.EnvironmentVariables['OPENBOARD_TODAY'] = $Today }
    if ($Task) { $psi.EnvironmentVariables['OPENBOARD_TASK'] = $Task }
    if ($Open) { $psi.EnvironmentVariables['OPENBOARD_OPEN'] = $Open }
    $p = [System.Diagnostics.Process]::Start($psi)

    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while (-not ((Test-Path $log) -and ((Get-Item $log).Length -gt 0))) {
        if ($p.HasExited) { throw "app keluar dengan kode $($p.ExitCode) sebelum frame pertama" }
        if ($sw.Elapsed.TotalSeconds -gt 30) { throw 'frame pertama tidak muncul dalam 30 detik' }
        Start-Sleep -Milliseconds 50
    }
    Start-Sleep -Seconds 1

    $p.Refresh()
    $hwnd = $p.MainWindowHandle
    if ($hwnd -eq [IntPtr]::Zero) { throw 'window utama tidak ditemukan' }
    $rect = New-Object ObShot.Win+RECT
    [void][ObShot.Win]::GetWindowRect($hwnd, [ref]$rect)
    $w = $rect.Right - $rect.Left
    $h = $rect.Bottom - $rect.Top
    if ($w -le 0 -or $h -le 0) { throw "ukuran window tidak valid: ${w}x${h}" }

    $bmp = New-Object System.Drawing.Bitmap($w, $h, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    try {
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $hdc = $g.GetHdc()
        $ok = [ObShot.Win]::PrintWindow($hwnd, $hdc, 2)  # PW_RENDERFULLCONTENT
        $g.ReleaseHdc($hdc)
        $g.Dispose()
        if (-not $ok) { throw 'PrintWindow gagal' }

        # Cek lebih dari satu warna dengan sampling grid; cukup untuk membedakan window kosong hitam.
        $first = $bmp.GetPixel(0, 0).ToArgb()
        $varied = $false
        for ($y = 0; $y -lt $h -and -not $varied; $y += 7) {
            for ($x = 0; $x -lt $w; $x += 7) {
                if ($bmp.GetPixel($x, $y).ToArgb() -ne $first) { $varied = $true; break }
            }
        }
        if (-not $varied) {
            Write-Error 'gambar cuma satu warna; window belum tergambar atau capture tidak didukung'
            exit 1
        }
        $dir = Split-Path -Parent $Out
        if ($dir -and -not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir | Out-Null }
        $bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
        Write-Output ("SHOT {0} {1}x{2}" -f $Out, $w, $h)
    }
    finally { $bmp.Dispose() }
}
finally {
    if ($p -and -not $p.HasExited) { $p.Kill(); [void]$p.WaitForExit(5000) }
    Start-Sleep -Milliseconds 300
    Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
