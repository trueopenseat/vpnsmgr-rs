# Starts the official SoftEther VPN Server for Windows for live tests.
#   scripts/live-server-windows.ps1 <work dir> <admin password> [port]
# Downloads the official installer, unpacks it with softether-sfx.py (no setup
# wizard), installs vpnserver as a service and sets the admin password.
# Needs administrator rights and Python with pefile.
param(
  [Parameter(Mandatory)][string]$Work,
  [Parameter(Mandatory)][string]$Password,
  [int]$Port = 5555
)
$ErrorActionPreference = 'Stop'
$Url = if ($env:SOFTETHER_WINDOWS_URL) { $env:SOFTETHER_WINDOWS_URL } else {
  'https://www.softether-download.com/files/softether/v4.44-9807-rtm-2025.04.16-tree/Windows/SoftEther_VPN_Server_and_VPN_Bridge/softether-vpnserver_vpnbridge-v4.44-9807-rtm-2025.04.16-windows-x86_x64-intel.exe'
}
New-Item -ItemType Directory -Force $Work | Out-Null
$exe = Join-Path $Work 'installer.exe'
$dir = Join-Path $Work 'server'
if (-not (Test-Path $exe)) { Invoke-WebRequest -Uri $Url -OutFile $exe }
python -I (Join-Path $PSScriptRoot 'softether-sfx.py') $exe $dir
if ($LASTEXITCODE) { throw 'unpacking the installer failed' }

$server = Join-Path $dir 'vpnserver_x64.exe'
$cmd = Join-Path $dir 'vpncmd_x64.exe'
& $server /install /silent
for ($i = 0; $i -lt 60; $i++) {
  & $cmd localhost:443 /SERVER /CMD About *> $null
  if ($LASTEXITCODE -eq 0) { break }
  Start-Sleep 1
}
& $cmd localhost:443 /SERVER /CMD ServerPasswordSet $Password *> $null
if ($LASTEXITCODE) { throw 'setting the admin password failed' }
& $cmd localhost:443 /SERVER /PASSWORD:$Password /CMD ListenerCreate $Port *> $null
Get-Service | Where-Object Name -like 'SEVPN*' | Format-Table -AutoSize
exit 0
