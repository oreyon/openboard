# Ukur prototype GPUI: waktu start, working set, CPU idle dan minimized.
# Windows PowerShell 5.1. Keluaran: satu baris `METRIC <nama>=<nilai>` per angka.
# Angka keputusan selalu tanpa -Quick; -Quick hanya untuk verify kartu.
[CmdletBinding()]
param(
    [string]$Exe,
    [switch]$Quick
)

$ErrorActionPreference = 'Stop'
$inv = [System.Globalization.CultureInfo]::InvariantCulture
$desktop = Split-Path -Parent $PSScriptRoot
$repo = Split-Path -Parent $desktop
if (-not $Exe) { $Exe = Join-Path $desktop 'target\release\openboard-desktop.exe' }
if (-not (Test-Path $Exe)) { throw "exe tidak ada: $Exe (build dulu: cargo build --release dari desktop/)" }
$Exe = (Resolve-Path $Exe).Path
$seed = Join-Path $repo 'samples\sample-data.json'

if ($Quick) { $settleSec = 5; $cpuSec = 10 } else { $settleSec = 20; $cpuSec = 60 }

Add-Type -Namespace ObMeasure -Name Win -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
'@

# Folder kerja sendiri: store baru, log start. Dihapus di akhir.
$work = Join-Path ([System.IO.Path]::GetTempPath()) ("ob-measure-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
$store = Join-Path $work 'store.sqlite'
$started = New-Object System.Collections.ArrayList

function Start-App([string]$log) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    $psi.UseShellExecute = $false
    $psi.WorkingDirectory = $work
    # Env hanya untuk proses anak, bukan sesi ini.
    $psi.EnvironmentVariables['OPENBOARD_STORE'] = $store
    $psi.EnvironmentVariables['OPENBOARD_SEED'] = $seed
    $psi.EnvironmentVariables['OPENBOARD_STARTUP_LOG'] = $log
    $p = [System.Diagnostics.Process]::Start($psi)
    [void]$started.Add($p)
    return $p
}

function Wait-Log([System.Diagnostics.Process]$p, [string]$log) {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ($sw.Elapsed.TotalSeconds -lt 30) {
        if ($p.HasExited) { throw "app keluar dengan kode $($p.ExitCode) sebelum frame pertama" }
        if ((Test-Path $log) -and ((Get-Item $log).Length -gt 0)) {
            return [int64]::Parse((Get-Content $log -Raw).Trim(), $inv)
        }
        Start-Sleep -Milliseconds 20
    }
    throw "frame pertama tidak muncul dalam 30 detik ($log)"
}

function Stop-App([System.Diagnostics.Process]$p) {
    if (-not $p.HasExited) {
        $p.Kill()
        [void]$p.WaitForExit(5000)
    }
}

# Persen satu core: selisih TotalProcessorTime dibagi waktu dinding.
function Measure-Cpu([System.Diagnostics.Process]$p, [int]$seconds) {
    $p.Refresh()
    $cpu0 = $p.TotalProcessorTime
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds $seconds
    $p.Refresh()
    $cpu1 = $p.TotalProcessorTime
    $sw.Stop()
    if ($p.HasExited) { throw 'app keluar saat CPU diukur' }
    return ($cpu1 - $cpu0).TotalMilliseconds / $sw.Elapsed.TotalMilliseconds * 100.0
}

try {
    # Start: 5 kali, run 1 dibuang (ikut seed store dan cache dingin).
    $starts = @()
    $app = $null
    for ($i = 1; $i -le 5; $i++) {
        $log = Join-Path $work "start-$i.log"
        $p = Start-App $log
        $frameMs = Wait-Log $p $log
        $startUtc = $p.StartTime.ToUniversalTime()
        $startMs = ([DateTimeOffset]::new($startUtc)).ToUnixTimeMilliseconds()
        $ms = $frameMs - $startMs
        $starts += $ms
        Write-Output ("start run {0}: {1} ms" -f $i, $ms)
        if ($i -lt 5) { Stop-App $p } else { $app = $p }
    }
    $avg = ($starts[1..4] | Measure-Object -Average).Average
    Write-Output ("METRIC start_avg_ms={0}" -f [math]::Round($avg).ToString($inv))

    # Run terakhir tetap hidup untuk working set dan CPU.
    Start-Sleep -Seconds $settleSec
    $app.Refresh()
    $ws = $app.WorkingSet64 / 1MB
    Write-Output ("METRIC working_set_mb={0}" -f [math]::Round($ws).ToString($inv))

    $idle = Measure-Cpu $app $cpuSec
    Write-Output ("METRIC cpu_idle_pct={0}" -f $idle.ToString('0.00', $inv))

    $app.Refresh()
    $hwnd = $app.MainWindowHandle
    if ($hwnd -eq [IntPtr]::Zero) { throw 'window utama tidak ditemukan untuk diminimize' }
    [void][ObMeasure.Win]::ShowWindow($hwnd, 6)  # SW_MINIMIZE
    Start-Sleep -Seconds 2
    $min = Measure-Cpu $app $cpuSec
    Write-Output ("METRIC cpu_minimized_pct={0}" -f $min.ToString('0.00', $inv))
}
finally {
    # Hanya proses yang dibuka skrip ini yang ditutup.
    foreach ($p in $started) { try { Stop-App $p } catch { } }
    Start-Sleep -Milliseconds 300
    Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
