# ASTRA - test files for the Files page: a picture with text saved where
# screenshots go (Pictures\Screenshots, created by Windows with the first
# screenshot anyway) and a small "download" in Downloads, a few seconds apart.
# tools\dev\files-clean.cmd removes exactly these two files afterwards.
param([switch]$Clean)
Add-Type -AssemblyName System.Drawing
$shots = Join-Path ([Environment]::GetFolderPath('MyPictures')) 'Screenshots'
$downloads = (New-Object -ComObject Shell.Application).Namespace('shell:Downloads').Self.Path
$shot = Join-Path $shots 'Prueba de ASTRA (captura).png'
$file = Join-Path $downloads 'prueba-de-astra.txt'
if ($Clean) {
  Remove-Item -LiteralPath $shot, $file -ErrorAction SilentlyContinue
  exit 0
}
if (-not (Test-Path $shots)) { New-Item -ItemType Directory -Path $shots | Out-Null }
$bmp = New-Object System.Drawing.Bitmap 900, 240
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.Clear([System.Drawing.Color]::White)
$font = New-Object System.Drawing.Font 'Segoe UI', 30
$g.DrawString('Prueba de ASTRA: texto en una captura', $font, [System.Drawing.Brushes]::Black, 30, 40)
$g.DrawString('Factura 2026-10 total 42,50 EUR', $font, [System.Drawing.Brushes]::Black, 30, 120)
$g.Dispose()
$bmp.Save($shot, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
Start-Sleep -Seconds 10
Set-Content -LiteralPath $file -Value 'Archivo de prueba de ASTRA (una descarga).' -Encoding UTF8
