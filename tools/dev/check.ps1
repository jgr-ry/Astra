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
  & $cmd 2>&1 | ForEach-Object { "$_" } | Out-File $log -Append -Encoding utf8
  $code = $LASTEXITCODE
  $secs = [int]((Get-Date) - $start).TotalSeconds
  "== $name : exit $code ($secs s) ==" | Out-File $log -Append -Encoding utf8
  if ($code -ne 0) { $script:failed += $name; Write-Host "    FALLO ($code)" -ForegroundColor Red } else { Write-Host "    ok ($secs s)" -ForegroundColor Green }
}
$env:CARGO_TERM_COLOR = 'never'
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
