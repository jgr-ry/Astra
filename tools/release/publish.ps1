# ASTRA - builds this version on THIS PC, signs it with the update key (which
# never leaves this PC) and publishes it as a GitHub Release of ASTRA's own
# public repository, github.com/jgr-ry/Astra:
#
#   v<version>                     the tag, on the commit already on GitHub
#   ASTRA_<version>_x64-setup.exe  the installer
#   ASTRA_<version>_x64-setup.exe.sig
#   latest.json                    what every installed ASTRA reads:
#     https://github.com/jgr-ry/Astra/releases/latest/download/latest.json
#
# The release notes are the version's news (locales, whatsNew) in Spanish
# and English. The GitHub Actions workflow (release.yml) then adds the Linux
# packages to the same release (and leaves the signed installer as it is).
#
# Needs, once: tools\release\new-update-key.cmd (the key and its password),
# and the GitHub CLI signed in on this PC (winget install GitHub.cli, then
# gh auth login). Asks for the key's password each time; it lives only in
# this window's memory while the installer is built.
#
# Saved with a UTF-8 BOM: Windows PowerShell 5 reads files without one as ANSI.
param(
  [string]$Repo = 'jgr-ry/Astra'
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
# git, gh and tauri write their progress to stderr. Windows PowerShell 5
# turns each of those lines into an error, and with 'Stop' the first one ends
# the script: run them with 'Continue', into the log, and judge them by their
# exit code.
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
$tag = "v$version"
$app = Join-Path (Join-Path $root 'crates') 'astra-app'
$updater = Get-Content (Join-Path $app 'updater.json') -Raw | ConvertFrom-Json
if (-not $updater.pubkey -or -not $updater.endpoint) { Fail "Primero crea la clave: tools\release\new-update-key.cmd" }
$manifest = "https://github.com/$Repo/releases/latest/download/latest.json"
if ($updater.endpoint -ne $manifest) { Fail "updater.json busca las actualizaciones en $($updater.endpoint), no en $manifest." }
$conf = Get-Content (Join-Path $app 'tauri.conf.json') -Raw | ConvertFrom-Json
if ($conf.plugins.updater.pubkey -ne $updater.pubkey) { Fail "La clave pública de tauri.conf.json no es la de updater.json: vuelve a ejecutar tools\release\new-update-key.cmd (si la clave ya existe no crea otra, solo copia su parte pública a los dos)." }
$key = Join-Path (Join-Path $env:USERPROFILE '.tauri') 'astra-updater.key'
if (-not (Test-Path $key)) { Fail "No está la clave privada: $key" }
if (-not (Get-Command git -ErrorAction SilentlyContinue)) { Fail "Falta git." }
if (-not (Get-Command gh -ErrorAction SilentlyContinue)) { Fail "Falta GitHub CLI: winget install GitHub.cli, y después gh auth login." }
Native { gh auth status }
if ($LASTEXITCODE -ne 0) { Fail "GitHub CLI no tiene sesión en este PC: ejecuta gh auth login y vuelve a publicar." }

# What is released is exactly what is on GitHub: no changes of this PC's
# own, and this copy at the commit main has there.
$dirty = git status --porcelain --untracked-files=no 2>$null
if ($dirty) { Fail "Hay cambios sin subir en esta carpeta (git status): súbelos o descártalos antes de publicar." }
Native { git fetch origin main }
if ($LASTEXITCODE -ne 0) { Fail "git fetch de GitHub falló (¿hay red?)." }
$head = (git rev-parse HEAD).Trim()
$remote = (git rev-parse origin/main).Trim()
if ($head -ne $remote) { Fail "Esta copia ($($head.Substring(0,7))) no es la de GitHub ($($remote.Substring(0,7))): ejecuta tools\dev\sync.cmd primero." }
Native { gh release view $tag --repo $Repo }
if ($LASTEXITCODE -eq 0) { Fail "$tag ya está publicada. Sube la versión en package.json y Cargo.toml." }

# --- Build and sign ----------------------------------------------------------
Say "Publicando ASTRA $version en github.com/$Repo (Releases)." Cyan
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

# --- The release ---------------------------------------------------------------
$out = Join-Path $dev 'release'
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force $out | Out-Null
$url = "https://github.com/$Repo/releases/download/$tag/$([Uri]::EscapeDataString($setup.Name))"
$entry = [ordered]@{ url = $url; signature = (Get-Content "$($setup.FullName).sig" -Raw).Trim() }
$latest = [ordered]@{
  version = $version
  notes = $notes
  pub_date = $date
  platforms = [ordered]@{ 'windows-x86_64-nsis' = $entry; 'windows-x86_64' = $entry }
}
$latestFile = Join-Path $out 'latest.json'
[IO.File]::WriteAllText($latestFile, ($latest | ConvertTo-Json -Depth 5), $utf8)

$body = @"
## Novedades

$($es -join "`n")

## What's new

$($en -join "`n")

---

**Windows 10 / 11:** descarga **$($setup.Name)** y ábrelo (no pide administrador). El instalador aún no está firmado con un certificado: si Windows dice *Windows protegió tu PC*, pulsa *Más información* → *Ejecutar de todas formas*. Las copias ya instaladas se actualizan solas.

**Windows 10 / 11:** download **$($setup.Name)** and open it (no admin needed). The installer is not code-signed yet: if Windows says *Windows protected your PC*, choose *More info* → *Run anyway*. Installed copies update themselves.

Every update is signed: ASTRA only installs packages carrying JoseGR's update signature.
"@
$notesFile = Join-Path $out 'NOTES.md'
[IO.File]::WriteAllText($notesFile, $body.Replace("`r`n", "`n"), $utf8)

# The installer and its signature first, latest.json last: an installed
# ASTRA reads latest.json only once everything it points to is there.
Say "Creando la release $tag en github.com/$Repo..."
Native { gh release create $tag $setup.FullName "$($setup.FullName).sig" $latestFile --repo $Repo --target $head --title "ASTRA $version" --notes-file $notesFile --latest }
if ($LASTEXITCODE -ne 0) { Fail "gh release create falló (mira .astra-dev\publish.log)." }

Say ""
Say "Publicada: https://github.com/$Repo/releases/tag/$tag" Green
Say "Descarga directa: $url"
Say "Las copias instaladas la verán en Ajustes > Actualizaciones (y en unas horas, solas)."
"RESULT: OK" | Out-File $log -Append -Encoding utf8
