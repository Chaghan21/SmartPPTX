<#
  Bygger SmartPPTX och lägger en färdig mapp i dist\:
    dist\SmartPPTX\SmartPPTX-x64.exe   (64-bitars Windows 10/11)
    dist\SmartPPTX\ffmpeg.exe          (kopieras från tools\ om den finns)

  Användning:
    .\build.ps1            # release-bygge + dist
    .\build.ps1 -Test      # kör även testerna först
    .\build.ps1 -Run       # debug-bygge och starta appen

  Rust med GNU-toolchain behöver dlltool/as från MinGW. Skriptet lägger
  %USERPROFILE%\mingw64\bin i PATH om mappen finns (se README).
#>
param([switch]$Test, [switch]$Run)
# Inte 'Stop': Windows PowerShell 5.1 behandlar cargos stderr-utdata som fel.
# Felkoder kontrolleras i stället med $LASTEXITCODE.
Set-Location $PSScriptRoot

foreach ($dir in "$env:USERPROFILE\.cargo\bin", "$env:USERPROFILE\mingw64\bin") {
    if ((Test-Path $dir) -and ($env:PATH -notlike "*$dir*")) { $env:PATH = "$dir;$env:PATH" }
}

if ($Run) { cargo run; exit $LASTEXITCODE }

if ($Test) {
    cargo test
    if ($LASTEXITCODE -ne 0) { throw "Testerna misslyckades" }
}

cargo build --release
if ($LASTEXITCODE -ne 0) { throw "Bygget misslyckades" }

# Bygg dist-mappen från början så att inga gamla filer ligger kvar.
$out = Join-Path $PSScriptRoot "dist\SmartPPTX"
if (Test-Path $out) { Remove-Item -LiteralPath $out -Recurse -Force }
New-Item -ItemType Directory -Force $out | Out-Null

# Arkitekturen syns i filnamnet: programmet kräver 64-bitars Windows.
Copy-Item "target\release\smartpptx.exe" "$out\SmartPPTX-x64.exe"
Copy-Item "LICENSE" "$out\LICENSE.txt"
if (Test-Path "tools\ffmpeg.exe") {
    Copy-Item "tools\ffmpeg.exe" "$out\ffmpeg.exe"
    # GPL: licenser och bygginfo följer med ffmpeg.exe.
    $lic = New-Item -ItemType Directory -Force "$out\ffmpeg-licens"
    Get-ChildItem "tools" -Include "LICENSE-*.txt", "BUILDINFO.txt" -File -Recurse | Copy-Item -Destination $lic
} else {
    Write-Warning "tools\ffmpeg.exe saknas - dist\SmartPPTX blir utan ffmpeg."
}

Get-ChildItem $out | Select-Object Name, @{ n = 'MB'; e = { [math]::Round($_.Length / 1MB, 1) } } | Format-Table -AutoSize
Write-Host "Klart: $out"
