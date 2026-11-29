# Compila IhShot.cs con el csc de .NET Framework y captura la ventana de ih-ui.
# Falla (exit 1) si no aparece la ventana o si el PNG es de un solo color.
# El workflow marca este paso con continue-on-error: el resto del CI sigue.

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
Set-Location $root
$png = Join-Path $root 'target\ih-ui-screenshot.png'
$exe = Join-Path $root 'target\debug\ih-ui.exe'
$shot = Join-Path $root 'target\IhShot.exe'
$csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
New-Item -ItemType Directory -Force -Path (Join-Path $root 'target') | Out-Null

if (-not (Test-Path $csc)) {
    Write-Host "No está el compilador de .NET Framework: $csc"
    exit 1
}

& $csc /nologo /t:exe /r:System.Drawing.dll /out:$shot (Join-Path $PSScriptRoot 'IhShot.cs')
if ($LASTEXITCODE -ne 0) {
    Write-Host "csc no pudo compilar IhShot.cs"
    exit 1
}

& $shot $exe $png
$code = $LASTEXITCODE
if ($null -eq $code) { $code = 1 }
if ($env:GITHUB_STEP_SUMMARY) {
    Add-Content -Path $env:GITHUB_STEP_SUMMARY -Value "IhShot exit $code"
}
exit $code
