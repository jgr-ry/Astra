# ASTRA - simulates a Claude Code session through the real relay (astra-hook.exe),
# exactly as Claude Code would call it: an edit with its diff, a question to
# answer from the drop (AskUserQuestion), and a permission request that waits
# for Allow / Deny. What the relay answered is written to .astra-dev\sim.log.
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
$hook = Join-Path $env:LOCALAPPDATA 'ASTRA\bin\astra-hook.exe'
if (-not (Test-Path $hook)) { $hook = Join-Path $root 'target\release\astra-hook.exe' }
$log = Join-Path $root '.astra-dev\sim.log'
"== ASTRA sim $(Get-Date -Format s) ==`nrelay: $hook" | Out-File $log -Encoding utf8
$session = [guid]::NewGuid().ToString()
$cwd = $root.Path

function Send($event, $extra, [string[]]$flags = @()) {
  $payload = @{ hook_event_name = $event; session_id = $session; cwd = $cwd }
  foreach ($k in $extra.Keys) { $payload[$k] = $extra[$k] }
  $json = $payload | ConvertTo-Json -Compress -Depth 8
  $start = Get-Date
  $out = $json | & $hook @flags $event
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
$edit = @{ file_path = "$cwd\ui\src\main.tsx"; old_string = "const a = 1;`nconst b = 2;`nconst c = 3;"; new_string = "const a = 1;`nconst b = 20;`nconst c = 3;`nconst d = 4;" }
Send 'PreToolUse' @{ tool_name = 'Edit'; tool_input = $edit }
Send 'PostToolUse' @{ tool_name = 'Edit'; tool_input = $edit; tool_response = @{ success = $true } }
Start-Sleep -Milliseconds 900
# A question, answered from the drop (the relay waits up to two minutes).
$question = @{ questions = @(@{ question = 'Que gestor de paquetes uso para los tests?'; header = 'Paquetes'; multiSelect = $false;
  options = @(@{ label = 'npm'; description = 'El que ya usa el proyecto' }, @{ label = 'pnpm'; description = 'Mas rapido, otro lockfile' }) }) }
Send 'PreToolUse' @{ tool_name = 'AskUserQuestion'; tool_input = $question } @('--ask')
Start-Sleep -Milliseconds 600
Send 'PermissionRequest' @{ tool_name = 'Bash'; tool_input = @{ command = 'npm test -- --run' } }
Send 'PreToolUse' @{ tool_name = 'Bash'; tool_input = @{ command = 'npm test -- --run' } }
Start-Sleep -Milliseconds 1500
Send 'Stop' @{}
# Time to look at the finished session and its diff before it ends.
Start-Sleep -Seconds 40
Send 'SessionEnd' @{}
"RESULT: done" | Out-File $log -Append -Encoding utf8
