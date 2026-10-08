# ASTRA - shows Windows notifications to test the drop with: one now, two more
# a few seconds later (as Windows PowerShell, an app of the Start menu, so the
# drop can open it). Nothing else is touched.
[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null
[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null
$app = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'
$notifier = [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($app)

function Show-Toast([string]$title, [string]$text) {
  $xml = New-Object Windows.Data.Xml.Dom.XmlDocument
  $safeTitle = [System.Security.SecurityElement]::Escape($title)
  $safeText = [System.Security.SecurityElement]::Escape($text)
  $xml.LoadXml("<toast><visual><binding template='ToastGeneric'><text>$safeTitle</text><text>$safeText</text></binding></visual></toast>")
  $notifier.Show([Windows.UI.Notifications.ToastNotification]::new($xml))
}

$now = Get-Date -Format 'HH:mm:ss'
Show-Toast 'Prueba de ASTRA' "Una notificacion de prueba ($now)"
Start-Sleep -Seconds 12
Show-Toast 'Prueba de ASTRA (2)' 'Otra notificacion de prueba'
Show-Toast 'Prueba de ASTRA (3)' 'Y una tercera, para ver la lista agrupada'
