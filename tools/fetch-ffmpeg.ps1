<#
  Hämtar den minimala ffmpeg.exe som GitHub Actions byggt (grenen ffmpeg-bin)
  och lägger den i tools\ tillsammans med licensfiler och BUILDINFO.txt.

  Användning:  .\tools\fetch-ffmpeg.ps1
#>
Set-Location (Split-Path $PSScriptRoot -Parent)

git fetch -q origin ffmpeg-bin
if ($LASTEXITCODE -ne 0) { throw "Kunde inte hämta grenen ffmpeg-bin (har workflowen 'ffmpeg' körts?)" }

# git archive i stället för 'git show > fil': PowerShell 5.1 förstör binärdata vid omdirigering.
$zip = Join-Path $env:TEMP "smartpptx-ffmpeg-bin.zip"
git archive --format=zip -o $zip origin/ffmpeg-bin
if ($LASTEXITCODE -ne 0) { throw "git archive misslyckades" }
Expand-Archive -Path $zip -DestinationPath "tools" -Force
Remove-Item $zip

Get-Content "tools\BUILDINFO.txt" -TotalCount 6
