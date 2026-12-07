# Installs OpenBoard on Windows for this user, in %LOCALAPPDATA%\Programs\OpenBoard: the app
# (openboard-app.exe), the agent command (openboard.exe), and a Start menu shortcut. No GTK and
# nothing that needs administrator rights.
#
#   powershell -ExecutionPolicy Bypass -File desktop\install.ps1 [-Target <folder>] [-NoShortcut]
#
# From a release download (openboard-app.exe, openboard.exe, and openboard.png beside this script)
# it installs those. From the source it builds first, which needs Rust (rustup, MSVC).
param(
    [string]$Target = (Join-Path $env:LOCALAPPDATA 'Programs\OpenBoard'),
    [switch]$NoShortcut
)
$ErrorActionPreference = 'Stop'
$Target = [IO.Path]::GetFullPath($Target).TrimEnd('\')

$running = Get-Process -Name 'openboard-app', 'openboard' -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -and $_.Path.StartsWith("$Target\", 'OrdinalIgnoreCase') }
if ($running) { throw "OpenBoard is running (process $($running.Id -join ', ')). Close it, and agents using it, then run this again." }

$release = (Test-Path "$PSScriptRoot\openboard-app.exe") -and (Test-Path "$PSScriptRoot\openboard.exe") -and
    (Test-Path "$PSScriptRoot\openboard.png")
if ($release) {
    $appSource = "$PSScriptRoot\openboard-app.exe"
    $commandSource = "$PSScriptRoot\openboard.exe"
    $pngSource = "$PSScriptRoot\openboard.png"
} else {
    function Invoke-CargoBuild([string]$Crate, [string[]]$Extra) {
        Push-Location (Join-Path $PSScriptRoot $Crate)
        try {
            & cargo build --release --locked --target-dir target @Extra
            if ($LASTEXITCODE -ne 0) { throw "cargo build failed in $Crate" }
        } finally { Pop-Location }
    }
    Invoke-CargoBuild '.' @()
    Invoke-CargoBuild '..\core' @('--bin', 'openboard')
    $appSource = "$PSScriptRoot\target\release\openboard-desktop.exe"
    $commandSource = "$PSScriptRoot\..\core\target\release\openboard.exe"
    $pngSource = "$PSScriptRoot\..\site\shared\icons\columns-dark.png"
}

# What the GTK app left behind: its session bus may still run, and a running program can't be removed.
Get-Process -Name 'gdbus' -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -and $_.Path.StartsWith("$Target\", 'OrdinalIgnoreCase') } |
    ForEach-Object { Stop-Process -InputObject $_ -Force; $null = $_.WaitForExit(5000) }

$null = New-Item -ItemType Directory -Force $Target
Get-ChildItem $Target -Filter *.dll -File | Remove-Item -Force
foreach ($leftover in 'gdbus.exe', 'share') {
    $path = Join-Path $Target $leftover
    if (Test-Path $path) { Remove-Item $path -Recurse -Force }
}

$app = Join-Path $Target 'openboard-app.exe'
$command = Join-Path $Target 'openboard.exe'
Copy-Item $appSource $app -Force
Copy-Item $commandSource $command -Force

# The shortcut's icon: an .ico file is a short header in front of the PNG (256 by 256).
$png = [IO.File]::ReadAllBytes($pngSource)
$ico = Join-Path $Target 'openboard.ico'
$writer = New-Object IO.BinaryWriter([IO.File]::Create($ico))
try {
    foreach ($value in 0, 1, 1) { $writer.Write([uint16]$value) }        # reserved, icon, one image
    foreach ($value in 0, 0, 0, 0) { $writer.Write([byte]$value) }       # 256 by 256, no palette
    foreach ($value in 1, 32) { $writer.Write([uint16]$value) }          # planes, bits per pixel
    foreach ($value in $png.Length, 22) { $writer.Write([uint32]$value) } # size, offset
    $writer.Write($png)
} finally { $writer.Close() }

if (-not $NoShortcut) {
    $link = Join-Path ([Environment]::GetFolderPath('Programs')) 'OpenBoard.lnk'
    $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
    $shortcut.TargetPath = $app
    $shortcut.WorkingDirectory = $Target
    $shortcut.IconLocation = $ico
    $shortcut.Description = 'Plan. Organize. Execute.'
    $shortcut.Save()
}

Write-Output "installed $app"
Write-Output "agent command: $command"
