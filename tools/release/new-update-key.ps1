# ASTRA - creates the key that signs updates, on THIS PC, and puts its public
# half (and where to look for updates) in crates/astra-app/updater.json.
#
# The private key never leaves this PC unless you upload it yourself (as a
# GitHub Actions secret, so the release workflow can sign). Keep a copy of it
# and its password somewhere safe: without them no installed ASTRA can be
# updated again (they only trust this key).
#
# Saved with a UTF-8 BOM: Windows PowerShell 5 reads files without one as ANSI.
param(
  [string]$Endpoint = 'https://github.com/jgr-ry/astra-releases/releases/latest/download/latest.json'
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
Write-Host "Para que GitHub Actions firme las versiones, súbela como secreto (opcional):"
Write-Host "  gh secret set TAURI_SIGNING_PRIVATE_KEY < `"$key`""
Write-Host "  gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD"
