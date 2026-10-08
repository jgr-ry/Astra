# ASTRA - how much it costs at rest: CPU and memory of astra.exe and its
# WebView2 processes, sampled for a while. Result in .astra-dev\perf.log.
#   perf.cmd            30 s
#   perf.cmd 60 "con música"
#
# Saved with a UTF-8 BOM: Windows PowerShell 5 reads files without one as ANSI.
param(
  [int]$Seconds = 30,
  [string]$Label = 'reposo'
)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
$log = Join-Path $root '.astra-dev\perf.log'
New-Item -ItemType Directory -Force (Split-Path $log) | Out-Null

function Tree {
  $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name
  $astra = $all | Where-Object { $_.Name -eq 'astra.exe' }
  if (-not $astra) { return @() }
  $ids = New-Object System.Collections.Generic.HashSet[int]
  foreach ($a in $astra) { [void]$ids.Add([int]$a.ProcessId) }
  # Children of children (WebView2's browser, renderer, GPU… processes).
  do {
    $before = $ids.Count
    foreach ($p in $all) { if ($ids.Contains([int]$p.ParentProcessId)) { [void]$ids.Add([int]$p.ProcessId) } }
  } while ($ids.Count -ne $before)
  return @($ids)
}

$ids = Tree
if ($ids.Count -eq 0) { "ASTRA no está abierto." | Tee-Object -FilePath $log; exit 1 }
$cores = [Environment]::ProcessorCount
$first = @{}
foreach ($id in $ids) { $p = Get-Process -Id $id -ErrorAction SilentlyContinue; if ($p) { $first[$id] = $p.TotalProcessorTime } }
$t0 = Get-Date
$peak = 0
$samples = @()
for ($i = 0; $i -lt $Seconds; $i++) {
  Start-Sleep -Seconds 1
  $ws = 0; $priv = 0
  foreach ($id in $ids) { $p = Get-Process -Id $id -ErrorAction SilentlyContinue; if ($p) { $ws += $p.WorkingSet64; $priv += $p.PrivateMemorySize64 } }
  $samples += [pscustomobject]@{ ws = $ws; priv = $priv }
  if ($ws -gt $peak) { $peak = $ws }
}
$elapsed = ((Get-Date) - $t0).TotalSeconds
$cpu = 0
foreach ($id in $ids) {
  $p = Get-Process -Id $id -ErrorAction SilentlyContinue
  if ($p -and $first.ContainsKey($id)) { $cpu += ($p.TotalProcessorTime - $first[$id]).TotalSeconds }
}
$cpuPct = [math]::Round(100 * $cpu / $elapsed / $cores, 2)
$wsAvg = [math]::Round(($samples | Measure-Object ws -Average).Average / 1MB, 1)
$privAvg = [math]::Round(($samples | Measure-Object priv -Average).Average / 1MB, 1)
$names = ($ids | ForEach-Object { (Get-Process -Id $_ -ErrorAction SilentlyContinue).ProcessName } | Group-Object | ForEach-Object { "$($_.Name)×$($_.Count)" }) -join ', '
$line = "{0:yyyy-MM-dd HH:mm} | {1} | {2} s | CPU {3} % (de todo el PC, {4} núcleos) | memoria (working set) {5} MB, pico {6} MB | privada {7} MB | {8}" -f (Get-Date), $Label, [math]::Round($elapsed), $cpuPct, $cores, $wsAvg, [math]::Round($peak / 1MB, 1), $privAvg, $names
Add-Content -Path $log -Value $line -Encoding UTF8
$line
"RESULT: OK" | Add-Content -Path $log -Encoding UTF8
