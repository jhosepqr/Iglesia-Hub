# Compila IhVideoShot.cs con el csc de .NET Framework y captura la ventana
# de ih-video-spike. Lee el escritorio, abre la ventana en 0,0 y guarda
# solo ese rectángulo, más el JSON de métricas.
# Falla (exit 1) si no aparece la ventana, si el PNG es de un solo color
# o si el JSON no trae frames presentados.
# El workflow marca este paso con continue-on-error: fmt, clippy y test siguen.

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
Set-Location $root
$png = Join-Path $root 'target\ih-video-spike.png'
$json = Join-Path $root 'target\ih-video-spike.json'
$exe = Join-Path $root 'target\release\ih-video-spike.exe'
$shot = Join-Path $root 'target\IhVideoShot.exe'
$csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
New-Item -ItemType Directory -Force -Path (Join-Path $root 'target') | Out-Null

if (-not (Test-Path $csc)) {
    Write-Host "No está el compilador de .NET Framework: $csc"
    exit 1
}

& $csc /nologo /t:exe /r:System.Drawing.dll /out:$shot (Join-Path $PSScriptRoot 'IhVideoShot.cs')
if ($LASTEXITCODE -ne 0) {
    Write-Host "csc no pudo compilar IhVideoShot.cs"
    exit 1
}

& $shot $exe $png $json
$code = $LASTEXITCODE
if ($null -eq $code) { $code = 1 }
if ($env:GITHUB_STEP_SUMMARY) {
    Add-Content -Path $env:GITHUB_STEP_SUMMARY -Value "IhVideoShot exit $code"
}
exit $code
