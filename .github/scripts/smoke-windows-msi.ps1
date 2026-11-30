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
Invoke-Installer 'i'
try {
    & "$PSScriptRoot/smoke-windows-portable.ps1" -Bin $bin
} finally {
    Invoke-Installer 'x'
}
if (Test-Path -LiteralPath (Join-Path $bin 'ih-ui.exe')) {
    throw 'El ejecutable sigue instalado.'
}
