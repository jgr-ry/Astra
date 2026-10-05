# ASTRA - simulates a Claude Code session through the real relay (astra-hook.exe),
# exactly as Claude Code would call it. The permission request waits for Allow /
# Deny in the drop; what the relay answered is written to .astra-dev\sim.log.
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
$hook = Join-Path $env:LOCALAPPDATA 'ASTRA\bin\astra-hook.exe'
if (-not (Test-Path $hook)) { $hook = Join-Path $root 'target\release\astra-hook.exe' }
$log = Join-Path $root '.astra-dev\sim.log'
"== ASTRA sim $(Get-Date -Format s) ==`nrelay: $hook" | Out-File $log -Encoding utf8
$session = [guid]::NewGuid().ToString()
$cwd = $root.Path

function Send($event, $extra) {
  $payload = @{ hook_event_name = $event; session_id = $session; cwd = $cwd }
  foreach ($k in $extra.Keys) { $payload[$k] = $extra[$k] }
  $json = $payload | ConvertTo-Json -Compress -Depth 5
  $start = Get-Date
  $out = $json | & $hook $event
  $ms = [int]((Get-Date) - $start).TotalMilliseconds
  "$event -> exit $LASTEXITCODE in $ms ms; stdout: $out" | Out-File $log -Append -Encoding utf8
}

Send 'SessionStart' @{}
Start-Sleep -Milliseconds 400
Send 'UserPromptSubmit' @{ prompt = 'Simulacion: revisa el proyecto y ejecuta los tests' }
Start-Sleep -Milliseconds 900
Send 'PreToolUse' @{ tool_name = 'Read'; tool_input = @{ file_path = "$cwd\README.md" } }
Start-Sleep -Milliseconds 900
Send 'PreToolUse' @{ tool_name = 'Grep'; tool_input = @{ pattern = 'positionAt' } }
Start-Sleep -Milliseconds 900
Send 'PreToolUse' @{ tool_name = 'Edit'; tool_input = @{ file_path = "$cwd\ui\src\main.tsx" } }
Start-Sleep -Milliseconds 900
Send 'PermissionRequest' @{ tool_name = 'Bash'; tool_input = @{ command = 'npm test -- --run' } }
Send 'PreToolUse' @{ tool_name = 'Bash'; tool_input = @{ command = 'npm test -- --run' } }
Start-Sleep -Milliseconds 1500
Send 'Stop' @{}
Start-Sleep -Seconds 8
Send 'SessionEnd' @{}
"RESULT: done" | Out-File $log -Append -Encoding utf8
