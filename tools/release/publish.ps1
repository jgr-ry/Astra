# ASTRA - builds this version on THIS PC, signs it with the update key (which
# never leaves this PC) and publishes it in JoseGR's public repository for
# updates, github.com/jgr-ry/ASTRA-UPDATES (ADR 0017), with a plain git push:
#
#   releases/<version>/ASTRA_<version>_x64-setup.exe   the installer
#   releases/<version>/ASTRA_<version>_x64-setup.exe.sig
#   releases/<version>/NOTES.md                        what's new (es / en)
#   latest.json      what every installed ASTRA reads (raw.githubusercontent.com)
#   index.json       every version published, newest first
#   README.md        the download page (made from index.json)
#   LICENSE          ASTRA's licence
#
# Needs, once: tools\release\new-update-key.cmd (the key and its password).
# Asks for the key's password each time; it lives only in this window's
# memory while the installer is built.
#
# Saved with a UTF-8 BOM: Windows PowerShell 5 reads files without one as ANSI.
param(
  [string]$Repo = 'jgr-ry/ASTRA-UPDATES',
  # Where to clone it from (a test uses a local copy); GitHub by default.
  [string]$Remote = ''
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path (Join-Path $PSScriptRoot '..') '..')).Path
Set-Location $root
$dev = Join-Path $root '.astra-dev'
New-Item -ItemType Directory -Force $dev | Out-Null
$log = Join-Path $dev 'publish.log'
"== ASTRA publish $(Get-Date -Format s) ==" | Out-File $log -Encoding utf8
function Say($text, $color = 'Gray') { Write-Host $text -ForegroundColor $color; $text | Out-File $log -Append -Encoding utf8 }
function Fail($text) { "RESULT: FAILED - $text" | Out-File $log -Append -Encoding utf8; throw $text }
# git and tauri write their progress to stderr. Windows PowerShell 5 turns
# each of those lines into an error, and with 'Stop' the first one ends the
# script ("Cloning into ...", RemoteException): run them with 'Continue', into
# the log, and judge them by their exit code.
function Native([scriptblock]$cmd) {
  $ErrorActionPreference = 'Continue'
  & $cmd 2>&1 | ForEach-Object { if ($_ -is [Management.Automation.ErrorRecord]) { $_.Exception.Message } else { "$_" } } |
    Out-File $log -Append -Encoding utf8
}
$utf8 = New-Object System.Text.UTF8Encoding($false)
$inv = [Globalization.CultureInfo]::InvariantCulture

# --- Checks ---------------------------------------------------------------
$version = (Get-Content package.json -Raw | ConvertFrom-Json).version
$cargo = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if ($version -ne $cargo) { Fail "package.json ($version) y Cargo.toml ($cargo) no tienen la misma versión." }
$app = Join-Path (Join-Path $root 'crates') 'astra-app'
$updater = Get-Content (Join-Path $app 'updater.json') -Raw | ConvertFrom-Json
if (-not $updater.pubkey -or -not $updater.endpoint) { Fail "Primero crea la clave: tools\release\new-update-key.cmd" }
$raw = "https://raw.githubusercontent.com/$Repo/main"
if ($updater.endpoint -ne "$raw/latest.json") { Fail "updater.json busca las actualizaciones en $($updater.endpoint), no en $raw/latest.json." }
$conf = Get-Content (Join-Path $app 'tauri.conf.json') -Raw | ConvertFrom-Json
if ($conf.plugins.updater.pubkey -ne $updater.pubkey) { Fail "La clave pública de tauri.conf.json no es la de updater.json: vuelve a ejecutar tools\release\new-update-key.cmd (si la clave ya existe no crea otra, solo copia su parte pública a los dos)." }
$key = Join-Path (Join-Path $env:USERPROFILE '.tauri') 'astra-updater.key'
if (-not (Test-Path $key)) { Fail "No está la clave privada: $key" }
if (-not (Get-Command git -ErrorAction SilentlyContinue)) { Fail "Falta git." }

# The repository for updates, next to the build (cloned once, then pulled).
$site = Join-Path $dev 'ASTRA-UPDATES'
if (Test-Path (Join-Path $site '.git')) {
  Native { git -C $site pull --ff-only }
  if ($LASTEXITCODE -ne 0) { Fail "git pull de $Repo falló." }
} else {
  if (-not $Remote) { $Remote = "https://github.com/$Repo.git" }
  Native { git clone $Remote $site }
  if ($LASTEXITCODE -ne 0) { Fail "git clone de $Repo falló." }
}
# A run that failed before its commit (no git identity, no network) leaves
# its files here uncommitted: they are only this script's output, so they go
# and the published state is what counts.
$dirty = git -C $site status --porcelain 2>$null
if ($dirty) {
  Native { git -C $site reset --hard }
  Native { git -C $site clean -fd }
}
$dest = Join-Path (Join-Path $site 'releases') $version
if (Test-Path $dest) { Fail "$version ya está publicada. Sube la versión en package.json y Cargo.toml." }

# --- Build and sign ----------------------------------------------------------
Say "Publicando ASTRA $version en github.com/$Repo." Cyan
$secure = Read-Host "Contraseña de la clave de actualizaciones" -AsSecureString
$bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
try {
  $env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content $key -Raw).Trim()
  $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr)
  Get-Process astra -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Say "Compilando y firmando (unos minutos)..."
  Native { npx tauri build --config crates/astra-app/bundle/windows.json --config crates/astra-app/bundle/updater.json }
  if ($LASTEXITCODE -ne 0) { Fail "La compilación falló: mira .astra-dev\publish.log (¿contraseña correcta?)." }
} finally {
  [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
  Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY, Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue
}
$nsis = Join-Path (Join-Path (Join-Path (Join-Path $root 'target') 'release') 'bundle') 'nsis'
$setup = Get-ChildItem (Join-Path $nsis '*-setup.exe') | Where-Object { $_.Name -like "*_${version}_*" } |
  Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $setup -or -not (Test-Path "$($setup.FullName).sig")) { Fail "No está el instalador firmado en target\release\bundle\nsis." }
Say "Instalador: $($setup.Name) ($([math]::Round($setup.Length / 1MB, 1)) MB)"

# --- What's new, from the catalogues (as the drop shows it) -----------------
$id = 'v' + ($version -replace '[^0-9A-Za-z]', '_')
# Read with node (it builds ASTRA anyway): the catalogues have keys that only
# differ in case, which PowerShell's JSON reader refuses. Printed as ASCII
# (\u escapes), so the console's code page cannot garble an accent. No double
# quotes in the script: Windows PowerShell 5 hands them to node unescaped.
function News($file) {
  $js = 'const c=require(process.argv[1]);const n=(c.whatsNew||{})[process.argv[2]]||{};' +
    'const l=Object.keys(n).sort((a,b)=>a-b).map(k=>n[k]);' +
    'console.log(JSON.stringify(l).replace(/[\u007f-\uffff]/g,c=>''\\u''+c.charCodeAt(0).toString(16).padStart(4,''0'')))'
  $out = & node -e $js (Join-Path (Join-Path $root 'locales') $file) $id
  if ($LASTEXITCODE -ne 0) { Fail "No se pudieron leer las novedades de $file." }
  $lines = @()
  foreach ($l in ($out | Out-String | ConvertFrom-Json)) { $lines += "- $l" }
  return $lines
}
$es = News 'es-ES.json'
$en = News 'en-US.json'
if (-not $es.Count) { Fail "No hay novedades para $version en locales (whatsNew.$id)." }
$notes = "Novedades de ASTRA $version`n`n" + ($es -join "`n")
$date = (Get-Date).ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", $inv)
$day = (Get-Date).ToString("yyyy-MM-dd", $inv)

# --- The files in the repository ----------------------------------------------
New-Item -ItemType Directory -Force $dest | Out-Null
Copy-Item $setup.FullName (Join-Path $dest $setup.Name)
Copy-Item "$($setup.FullName).sig" (Join-Path $dest "$($setup.Name).sig")
$md = "# ASTRA $version`n`n$day`n`n## Novedades`n`n" + ($es -join "`n") + "`n`n## What's new`n`n" + ($en -join "`n") + "`n"
[IO.File]::WriteAllText((Join-Path $dest 'NOTES.md'), $md, $utf8)

$url = "$raw/releases/$version/$([Uri]::EscapeDataString($setup.Name))"
$entry = [ordered]@{ url = $url; signature = (Get-Content "$($setup.FullName).sig" -Raw).Trim() }
$latest = [ordered]@{
  version = $version
  notes = $notes
  pub_date = $date
  platforms = [ordered]@{ 'windows-x86_64-nsis' = $entry; 'windows-x86_64' = $entry }
}
[IO.File]::WriteAllText((Join-Path $site 'latest.json'), ($latest | ConvertTo-Json -Depth 5), $utf8)

$indexFile = Join-Path $site 'index.json'
$index = @([pscustomobject]@{ version = $version; date = $day; file = $setup.Name; size = $setup.Length })
if (Test-Path $indexFile) {
  # foreach, not @(): Windows PowerShell hands a JSON array over as one object.
  $before = Get-Content $indexFile -Raw -Encoding UTF8 | ConvertFrom-Json
  foreach ($i in $before) { $index += $i }
}
[IO.File]::WriteAllText($indexFile, (ConvertTo-Json -InputObject $index -Depth 3), $utf8)

Copy-Item (Join-Path $root 'LICENSE') (Join-Path $site 'LICENSE') -Force

$rows = ($index | ForEach-Object {
  $mb = [math]::Round([double]$_.size / 1MB, 1).ToString($inv)
  "| [$($_.version)](releases/$($_.version)/NOTES.md) | $($_.date) | [$($_.file)]($raw/releases/$($_.version)/$([Uri]::EscapeDataString($_.file))) ($mb MB) |"
}) -join "`n"
$readme = @"
# ASTRA

**ASTRA**, de JoseGR: una gota (o un notch) en el borde de arriba de tu pantalla con tu música, tus agentes de código, un chat con la IA que elijas, tus avisos y tus archivos. Para Windows 10 y 11.

## Descargar

**[Descargar ASTRA $version para Windows]($url)** · [novedades](releases/$version/NOTES.md)

1. Abre el instalador. Como aún no está firmado, Windows puede decir "Windows protegió tu PC": pulsa *Más información* → *Ejecutar de todas formas*.
2. Elige idioma, acepta la licencia y pulsa *Instalar* (no pide administrador). Si a tu PC le falta WebView2, el instalador lo pone primero.
3. La primera vez, ASTRA te enseña qué hace con tus datos y una configuración corta.

ASTRA se actualiza sola desde aquí (Ajustes › Actualizaciones): cada versión va firmada y ASTRA no instala nada que no lleve su firma.

## Privacidad

ASTRA no tiene servidor, ni cuentas, ni telemetría: lo que guarda se queda en tu PC. Solo sale algo cuando usas una función que lo necesita (la IA que elijas, tus integraciones, el tiempo, tus calendarios, buscar actualizaciones aquí), y solo a ese servicio. Todo al detalle en Ajustes › Privacidad y seguridad.

## Versiones

| Versión | Fecha | Instalador |
|---|---|---|
$rows

---

**ASTRA**, by JoseGR: a drop (or a notch) at the top edge of your screen with your music, your coding agents, a chat with the AI you choose, your notifications and your files. For Windows 10 and 11. **[Download ASTRA $version for Windows]($url)**. The installer is not signed yet: if Windows says "Windows protected your PC", choose *More info* → *Run anyway*. ASTRA updates itself from here (Settings › Updates) and only installs versions signed by JoseGR. No server, no account, no telemetry: Settings › Privacy & security has every detail.

© 2026 JoseGR. Todos los derechos reservados / All rights reserved. Uso personal según [LICENSE](LICENSE) / personal use under [LICENSE](LICENSE).
"@
[IO.File]::WriteAllText((Join-Path $site 'README.md'), $readme.Replace("`r`n", "`n"), $utf8)

# --- Publish -------------------------------------------------------------------
Native { git -C $site add -A }
# A fresh PC has no git identity, and git refuses to commit without one.
if (-not (git -C $site config user.email) -or -not (git -C $site config user.name)) {
  Fail "git no sabe quién eres en este PC. Ejecuta: git config --global user.name ""TuNombre"" y git config --global user.email ""tu@correo"", y vuelve a publicar."
}
Native { git -C $site commit -m "ASTRA $version" }
if ($LASTEXITCODE -ne 0) { Fail "git commit falló (mira .astra-dev\publish.log)." }
Native { git -C $site push }
if ($LASTEXITCODE -ne 0) { Fail "git push a $Repo falló (¿sesión de GitHub en este PC?)." }

Say ""
Say "Publicada: https://github.com/$Repo" Green
Say "Descarga directa: $url"
Say "Las copias instaladas la verán en Ajustes > Actualizaciones (y en unas horas, solas)."
"RESULT: OK" | Out-File $log -Append -Encoding utf8
