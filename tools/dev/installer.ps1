# ASTRA - builds the Windows installer on THIS PC as a test build (no update
# signature: tools\release\publish.cmd makes the real one) and leaves in
# .astra-dev\installer\ the setup, the NSIS script Tauri generated for it and a
# copy of the programs it carries (to check what they need from Windows).
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
Set-Location $root
$dev = Join-Path $root '.astra-dev'
$log = Join-Path $dev 'installer.log'
$out = Join-Path $dev 'installer'
"== ASTRA installer $(Get-Date -Format s) ==" | Out-File $log -Encoding utf8
$env:CARGO_TERM_COLOR = 'never'
# A running ASTRA locks target\release\astra.exe.
Get-Process astra -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
$start = Get-Date
& npx tauri build --config crates/astra-app/bundle/windows.json 2>&1 | ForEach-Object { "$_" } | Out-File $log -Append -Encoding utf8
$code = $LASTEXITCODE
"== tauri build: exit $code ($([int]((Get-Date) - $start).TotalSeconds) s) ==" | Out-File $log -Append -Encoding utf8

Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $out | Out-Null
# The script NSIS compiled (and its includes), as Tauri wrote it.
Get-ChildItem target\release\nsis -Recurse -Include *.nsi, *.nsh -ErrorAction SilentlyContinue | ForEach-Object {
  Copy-Item $_.FullName (Join-Path $out $_.Name) -Force
  "script: $($_.FullName)" | Out-File $log -Append -Encoding utf8
}
# Copies, not the build's own files (cargo hard-links those).
foreach ($exe in 'astra.exe', 'astra-hook.exe') {
  if (Test-Path "target\release\$exe") { Copy-Item "target\release\$exe" (Join-Path $out $exe) -Force }
}
$setup = Get-ChildItem target\release\bundle\nsis\*-setup.exe -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if ($setup) {
  Copy-Item $setup.FullName (Join-Path $out $setup.Name) -Force
  "setup: $($setup.Name) $([math]::Round($setup.Length / 1MB, 1)) MB" | Out-File $log -Append -Encoding utf8
}
if ($code -eq 0 -and $setup) { "`nRESULT: OK" | Out-File $log -Append -Encoding utf8 }
else { "`nRESULT: FAILED" | Out-File $log -Append -Encoding utf8 }
