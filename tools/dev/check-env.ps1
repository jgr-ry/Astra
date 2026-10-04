# ASTRA - informe del entorno de desarrollo (solo lectura, no cambia nada).
$ErrorActionPreference = 'Continue'
function Try-Run($label, [scriptblock]$block) {
  try { $out = & $block 2>&1 | Out-String; "[$label] $($out.Trim())" } catch { "[$label] NO DISPONIBLE: $($_.Exception.Message)" }
}
"== ASTRA env check $(Get-Date -Format s) =="
Try-Run 'windows' { (Get-CimInstance Win32_OperatingSystem | Select-Object Caption, Version, BuildNumber | Format-List | Out-String) }
Try-Run 'git' { git --version }
Try-Run 'git user.name' { git config --global user.name }
Try-Run 'git user.email' { git config --global user.email }
Try-Run 'git credential.helper' { git config --global credential.helper }
Try-Run 'node' { node -v }
Try-Run 'npm' { npm -v }
Try-Run 'rustup' { rustup show }
Try-Run 'cargo' { cargo -V }
Try-Run 'winget' { winget --version }
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if (Test-Path $vswhere) {
  Try-Run 'vs (all)' { & $vswhere -all -products * -format text -property displayName }
  Try-Run 'vs C++ x64 tools' { & $vswhere -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath }
  Try-Run 'vs Windows SDK' { & $vswhere -products * -requires Microsoft.VisualStudio.Component.Windows11SDK.22621 Microsoft.VisualStudio.Component.Windows10SDK -requiresAny -property installationPath }
} else { "[vswhere] no encontrado" }
Try-Run 'webview2' { (Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' -ErrorAction Stop).pv }
Add-Type -AssemblyName System.Windows.Forms
Try-Run 'monitors' { [System.Windows.Forms.Screen]::AllScreens | ForEach-Object { "$($_.DeviceName) primary=$($_.Primary) bounds=$($_.Bounds) work=$($_.WorkingArea)" } }
Try-Run 'dpi' { Get-ItemProperty 'HKCU:\Control Panel\Desktop\WindowMetrics' -Name AppliedDPI -ErrorAction Stop | Select-Object -ExpandProperty AppliedDPI }
Try-Run 'ui languages' { (Get-WinUserLanguageList | ForEach-Object LanguageTag) -join ', ' }
Try-Run 'ui culture' { (Get-UICulture).Name }
"== fin =="
