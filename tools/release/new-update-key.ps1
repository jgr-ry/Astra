# ASTRA - creates the key that signs updates, on THIS PC, and puts its public
# half (and where to look for updates) in crates/astra-app/updater.json.
#
# The private key never leaves this PC unless you upload it yourself. Keep a
# copy of it and its password somewhere safe (a USB stick, a password
# manager): without them no installed ASTRA can be updated again (they only
# trust this key). tools\release\publish.cmd signs each version with it.
#
# Saved with a UTF-8 BOM: Windows PowerShell 5 reads files without one as ANSI.
param(
  [string]$Endpoint = 'https://raw.githubusercontent.com/jgr-ry/ASTRA-UPDATES/main/latest.json'
)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
Set-Location $root
if (-not $Endpoint.StartsWith('https://')) { throw "The update address must be https://" }

$dir = Join-Path $env:USERPROFILE '.tauri'
$key = Join-Path $dir 'astra-updater.key'
New-Item -ItemType Directory -Force $dir | Out-Null
if (Test-Path $key) {
  Write-Host "Ya existe $key : no se sobrescribe (una clave nueva dejaría sin actualizaciones a quien tenga ASTRA instalado)." -ForegroundColor Yellow
} else {
  Write-Host "Creando la clave (te pedirá una contraseña; apúntala en un lugar seguro)..."
  npx tauri signer generate -w $key
  if ($LASTEXITCODE -ne 0 -or -not (Test-Path "$key.pub")) { throw "tauri signer generate failed" }
}

$pub = (Get-Content "$key.pub" -Raw).Trim()
$json = [ordered]@{ pubkey = $pub; endpoint = $Endpoint } | ConvertTo-Json
# UTF-8 without BOM (Set-Content -Encoding UTF8 would add one on PowerShell 5).
[IO.File]::WriteAllText((Join-Path $root 'crates\astra-app\updater.json'), $json + "`n")
Write-Host ""
Write-Host "Listo: crates\astra-app\updater.json lleva la clave pública y la dirección." -ForegroundColor Green
Write-Host "Clave privada: $key (y su .pub)."
Write-Host ""
Write-Host "IMPORTANTE: guarda una copia de $key y de su contraseña en un sitio seguro." -ForegroundColor Yellow
Write-Host "Sin ellas, nadie que tenga ASTRA instalado podrá recibir más actualizaciones."
New-Item -ItemType Directory -Force (Join-Path $root '.astra-dev') | Out-Null
"RESULT: OK" | Out-File (Join-Path $root '.astra-dev\update-key.log') -Encoding utf8
