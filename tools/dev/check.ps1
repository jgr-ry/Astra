# ASTRA - runs every check CI runs, plus a release build, and writes a log.
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
Set-Location $root
$log = Join-Path $root '.astra-dev\check.log'
"== ASTRA check $(Get-Date -Format s) ==" | Out-File $log -Encoding utf8
$failed = @()
function Step($name, [scriptblock]$cmd) {
  Write-Host "--> $name"
  "`n== $name ==" | Out-File $log -Append -Encoding utf8
  $start = Get-Date
  # A step whose program is missing (cargo on a fresh PC) only writes an
  # error and leaves LASTEXITCODE as it was: it must fail, not say "ok".
  $global:LASTEXITCODE = 0
  $out = & $cmd 2>&1
  $code = $LASTEXITCODE
  foreach ($o in $out) {
    if ($o -is [System.Management.Automation.ErrorRecord] -and $o.FullyQualifiedErrorId -like 'CommandNotFoundException*') { $code = 9009 }
  }
  $out | ForEach-Object { "$_" } | Out-File $log -Append -Encoding utf8
  $secs = [int]((Get-Date) - $start).TotalSeconds
  "== $name : exit $code ($secs s) ==" | Out-File $log -Append -Encoding utf8
  if ($code -ne 0) { $script:failed += $name; Write-Host "    FALLO ($code)" -ForegroundColor Red } else { Write-Host "    ok ($secs s)" -ForegroundColor Green }
}
$env:CARGO_TERM_COLOR = 'never'
# What the build needs, said plainly before anything runs.
$missing = @()
foreach ($tool in 'node', 'npm', 'cargo', 'rustc') { if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { $missing += $tool } }
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$cpp = (Test-Path $vswhere) -and (& $vswhere -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)
if (-not $cpp) { $missing += 'Visual Studio Build Tools (C++)' }
if ($missing.Count -gt 0) {
  $msg = "Falta en este PC: $($missing -join ', '). Instala Rust (https://rustup.rs) y Visual Studio Build Tools con 'Desarrollo para el escritorio con C++', cierra esta ventana y vuelve a abrir check.cmd."
  $msg | Out-File $log -Append -Encoding utf8
  Write-Host $msg -ForegroundColor Red
  "`nRESULT: FAILED: missing tools" | Out-File $log -Append -Encoding utf8
  exit 1
}
# A running ASTRA locks target\release\astra.exe: stop it before building.
Get-Process astra -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Step 'npm ci' { npm ci --no-audit --no-fund }
Step 'typecheck' { npm run typecheck }
Step 'ui tests' { npm test }
Step 'cargo fmt' { cargo fmt --all --check }
Step 'cargo clippy' { cargo clippy --workspace --all-targets -- -D warnings }
Step 'cargo test' { cargo test --workspace }
Step 'tauri build' { npx tauri build --no-bundle }
Step 'relay present' { if (Test-Path target\release\astra-hook.exe) { $global:LASTEXITCODE = 0 } else { 'astra-hook.exe missing'; $global:LASTEXITCODE = 1 } }
if ($failed.Count -eq 0) { "`nRESULT: OK" | Out-File $log -Append -Encoding utf8 }
else { "`nRESULT: FAILED: $($failed -join ', ')" | Out-File $log -Append -Encoding utf8 }
