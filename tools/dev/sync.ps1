# ASTRA - brings in the commits prepared in .astra-dev\astra.bundle and pushes
# them to GitHub. Refuses to run over uncommitted local changes.
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
Set-Location $root
$log = Join-Path $root '.astra-dev\sync.log'
# The newest prepared bundle (each transfer gets a unique name).
$bundle = Get-ChildItem (Join-Path $root '.astra-dev') -Filter 'astra*.bundle' -ErrorAction SilentlyContinue |
  Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
$remoteUrl = 'https://github.com/jgr-ry/Astra.git'
"== ASTRA sync $(Get-Date -Format s) ==" | Out-File $log -Encoding utf8
function Run([string]$what, [scriptblock]$cmd) {
  "`n> $what" | Out-File $log -Append -Encoding utf8
  $out = & $cmd 2>&1 | ForEach-Object { "$_" }
  $code = $LASTEXITCODE
  $out | Out-File $log -Append -Encoding utf8
  "(exit $code)" | Out-File $log -Append -Encoding utf8
  Write-Host "$what -> $code"
  return $code
}
function Fail($msg) { "`nRESULT: FAILED: $msg" | Out-File $log -Append -Encoding utf8; Write-Host $msg -ForegroundColor Red; exit 1 }

if (-not $bundle) { Fail 'no bundle' }
"bundle: $bundle" | Out-File $log -Append -Encoding utf8
if (-not (Test-Path (Join-Path $root '.git'))) {
  if ((Run 'git init' { git init -b main }) -ne 0) { Fail 'git init' }
  Run 'remote add' { git remote add origin $remoteUrl } | Out-Null
}
if ((Run 'bundle verify' { git bundle verify $bundle }) -ne 0) { Fail 'bad bundle' }
# Fetching only adds the bundle's commits; the working files are untouched.
if ((Run 'fetch bundle' { git fetch $bundle '+main:refs/astra/incoming' }) -ne 0) { Fail 'fetch bundle' }
if (git rev-parse -q --verify HEAD) {
  # An earlier sync stopped half-way through a merge: start that merge over.
  git rev-parse -q --verify MERGE_HEAD *> $null
  if ($LASTEXITCODE -eq 0) { Run 'merge abort' { git merge --abort } | Out-Null }
  # tools\dev is refreshed from outside the repo before a sync; anything else
  # modified locally must never be thrown away - unless the bundle already
  # has it exactly as it is here (then resetting to the bundle loses nothing).
  $dirty = git status --porcelain --untracked-files=no | Where-Object { $_ -notmatch 'tools/dev/' } | Where-Object {
    $file = $_.Substring(3).Trim('"')
    git diff --quiet refs/astra/incoming -- $file
    $LASTEXITCODE -ne 0
  }
  if ($dirty) { Fail "local changes present: $dirty" }
}
if ((Run 'reset to bundle' { git reset --hard refs/astra/incoming }) -ne 0) { Fail 'reset' }

if ((Run 'fetch origin' { git fetch origin }) -ne 0) { Fail 'cannot reach GitHub (sign-in needed?) - commits are applied locally, nothing pushed' }
$remoteMain = git ls-remote --heads origin main
if ($remoteMain) {
  git merge-base --is-ancestor origin/main HEAD
  if ($LASTEXITCODE -ne 0) {
    if ((Run 'merge remote main' { git merge origin/main --allow-unrelated-histories -X ours --no-edit -m 'Merge origin/main' }) -ne 0) { Fail 'merge' }
  }
}
if ((Run 'push' { git push -u origin main }) -ne 0) { Fail 'push' }
Run 'log' { git log --oneline -n 30 } | Out-Null
# Hand the published history back, so the next changes start from exactly it.
Run 'export' { git bundle create (Join-Path $root '.astra-dev\from-pc.bundle') main } | Out-Null
"`nRESULT: OK" | Out-File $log -Append -Encoding utf8
