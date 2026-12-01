param(
    [Parameter(Mandatory)]
    [string] $Installer
)

$ErrorActionPreference = 'Stop'
$Installer = (Resolve-Path -LiteralPath $Installer).Path
$bin = Join-Path $env:LOCALAPPDATA 'Iglesia Hub'

function Invoke-Installer([string] $Operation) {
    $log = Join-Path $env:RUNNER_TEMP "iglesia-hub-${Operation}.msi.log"
    $process = Start-Process -FilePath msiexec.exe -ArgumentList "/$Operation `"$Installer`" /quiet /norestart /log `"$log`"" -Wait -PassThru
    if ($process.ExitCode -ne 0) {
        Get-Content -LiteralPath $log -Tail 60
        throw "msiexec /$Operation salió con código $($process.ExitCode)."
    }
}

if (Test-Path -LiteralPath $bin) {
    throw 'La prueba MSI requiere una cuenta sin Iglesia Hub instalado.'
}
$fixtureRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("ih-msi-data-" + [guid]::NewGuid())
try {
    Invoke-Installer 'i'
    try {
        & "$PSScriptRoot/smoke-windows-portable.ps1" -Bin $bin -FixtureRoot $fixtureRoot
        $files = Get-ChildItem -LiteralPath $fixtureRoot -Recurse -File
        $before = Get-FileHash -LiteralPath $files.FullName
    } finally {
        Invoke-Installer 'x'
    }
    if (Test-Path -LiteralPath (Join-Path $bin 'ih-ui.exe')) {
        throw 'El ejecutable sigue instalado.'
    }
    $after = Get-FileHash -LiteralPath $files.FullName
    if (Compare-Object $before $after -Property Path, Hash) {
        throw 'La desinstalación modificó los archivos de FreeShow.'
    }
    Write-Host 'La desinstalación conservó los datos de FreeShow.'
} finally {
    if (Test-Path -LiteralPath $fixtureRoot) {
        Remove-Item -LiteralPath $fixtureRoot -Recurse -Force
    }
}
