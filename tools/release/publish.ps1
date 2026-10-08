# ASTRA - builds this version on THIS PC, signs it with the update key (which
# never leaves this PC) and publishes it in the public repository for releases
# (jgr-ry/astra-releases): the Windows installer, its signature and latest.json,
# the manifest every installed ASTRA reads (ADR 0010, 0015).
#
# Needs, once: tools\release\new-update-key.cmd (the key and its password) and
# GitHub CLI signed in (gh auth login). Asks for the key's password each time;
# it lives only in this window's memory while the installer is built.
#
# Saved with a UTF-8 BOM: Windows PowerShell 5 reads files without one as ANSI.
param(
  [string]$Repo = 'jgr-ry/astra-releases'
)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
Set-Location $root

$version = (Get-Content package.json -Raw | ConvertFrom-Json).version
$tag = "v$version"
$updater = Get-Content crates\astra-app\updater.json -Raw | ConvertFrom-Json
if (-not $updater.pubkey -or -not $updater.endpoint) { throw "Primero crea la clave: tools\release\new-update-key.cmd" }
if ($updater.endpoint -notlike "https://github.com/$Repo/*") {
  Write-Host "Aviso: updater.json busca las actualizaciones en $($updater.endpoint), no en $Repo." -ForegroundColor Yellow
}
$key = Join-Path $env:USERPROFILE '.tauri\astra-updater.key'
if (-not (Test-Path $key)) { throw "No está la clave privada: $key" }
if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
  throw "Falta GitHub CLI (gh). Instálalo desde https://cli.github.com y ejecuta: gh auth login"
}
gh auth status *> $null
if ($LASTEXITCODE -ne 0) { throw "GitHub CLI no tiene sesión: ejecuta gh auth login" }

# The repository for releases: public, with nothing but the installers.
gh repo view $Repo *> $null
if ($LASTEXITCODE -ne 0) {
  $answer = Read-Host "No existe $Repo. ¿Lo creo como repositorio PÚBLICO, solo para las versiones? (s/n)"
  if ($answer -ne 's') { throw "Cancelado: no se ha publicado nada." }
  gh repo create $Repo --public --description "ASTRA: versiones e instaladores (el código está en un repositorio privado)."
  if ($LASTEXITCODE -ne 0) { throw "No se pudo crear $Repo." }
}
gh release view $tag --repo $Repo *> $null
if ($LASTEXITCODE -eq 0) { throw "$tag ya está publicada en $Repo. Sube la versión en package.json y Cargo.toml." }

Write-Host "Publicando ASTRA $version en $Repo." -ForegroundColor Cyan
$secure = Read-Host "Contraseña de la clave de actualizaciones" -AsSecureString
$bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
try {
  $env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content $key -Raw).Trim()
  $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr)
  npx tauri build --config crates/astra-app/bundle/windows.json --config crates/astra-app/bundle/updater.json
  if ($LASTEXITCODE -ne 0) { throw "La compilación falló (¿contraseña correcta?)." }
} finally {
  [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
  Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY, Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue
}

$setup = Get-ChildItem target\release\bundle\nsis\*-setup.exe | Where-Object { $_.Name -like "*$version*" } | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $setup -or -not (Test-Path "$($setup.FullName).sig")) { throw "No está el instalador firmado en target\release\bundle\nsis." }

# The notes: this version's news, as the drop shows them after updating.
$es = Get-Content locales\es-ES.json -Raw -Encoding UTF8 | ConvertFrom-Json
$news = $es.whatsNew."v$($version -replace '\.', '_')"
$lines = @()
if ($news) { foreach ($p in $news.PSObject.Properties) { $lines += "- $($p.Value)" } }
$notes = if ($lines.Count) { "Novedades de ASTRA $version`n`n" + ($lines -join "`n") } else { "ASTRA $version" }

$out = Join-Path $root ".astra-dev\release-$version"
New-Item -ItemType Directory -Force $out | Out-Null
$base = "https://github.com/$Repo/releases/download/$tag"
$entry = [ordered]@{ url = "$base/$([Uri]::EscapeDataString($setup.Name))"; signature = (Get-Content "$($setup.FullName).sig" -Raw).Trim() }
$manifest = [ordered]@{
  version = $version
  notes = $notes
  pub_date = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
  platforms = [ordered]@{ 'windows-x86_64-nsis' = $entry; 'windows-x86_64' = $entry }
}
$utf8 = New-Object System.Text.UTF8Encoding($false)
[IO.File]::WriteAllText((Join-Path $out 'latest.json'), ($manifest | ConvertTo-Json -Depth 5), $utf8)
[IO.File]::WriteAllText((Join-Path $out 'notes.md'), $notes, $utf8)

gh release create $tag --repo $Repo --title "ASTRA $version" --notes-file (Join-Path $out 'notes.md') `
  $setup.FullName "$($setup.FullName).sig" (Join-Path $out 'latest.json')
if ($LASTEXITCODE -ne 0) { throw "gh release create falló." }
Write-Host ""
Write-Host "Publicada: https://github.com/$Repo/releases/tag/$tag" -ForegroundColor Green
Write-Host "Las copias instaladas la verán en Ajustes > Actualizaciones."
