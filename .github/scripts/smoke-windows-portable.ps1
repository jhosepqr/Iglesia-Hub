param(
    [Parameter(Mandatory, ParameterSetName = 'Archive')]
    [string] $Archive,
    [Parameter(Mandatory, ParameterSetName = 'Installed')]
    [string] $Bin
)

$ErrorActionPreference = 'Stop'
$root = Join-Path ([System.IO.Path]::GetTempPath()) ("ih-portable-" + [guid]::NewGuid())
$process = $null
try {
    if ($PSCmdlet.ParameterSetName -eq 'Archive') {
        Expand-Archive -LiteralPath $Archive -DestinationPath $root
        $Bin = Join-Path $root 'Iglesia-Hub'
    }
    $fixture = Join-Path $root 'FreeShow prueba'
    New-Item -ItemType Directory -Path (Join-Path $fixture 'Shows'), (Join-Path $fixture 'Config') | Out-Null
    Set-Content -Encoding utf8NoBOM -LiteralPath (Join-Path $fixture 'Shows\a.show') -Value '["a",{"slides":{"uno":{"items":[{"lines":[{"text":[{"value":"Primera"}]}]}]},"dos":{"items":[{"lines":[{"text":[{"value":"Segunda"}]}]}]}}}]'
    Set-Content -Encoding utf8NoBOM -LiteralPath (Join-Path $fixture 'Config\projects.json') -Value '{"projects":{"culto":{"shows":[{"id":"a"}]}}}'

    $result = & (Join-Path $bin 'ih-cli.exe') $fixture open culto next snapshot
    if ($LASTEXITCODE -ne 0 -or $result -notcontains 'Segunda') {
        throw "La CLI no abrió ni recorrió el proyecto. Salida: $result"
    }

    $process = Start-Process -FilePath (Join-Path $bin 'ih-ui.exe') -ArgumentList "--data `"$fixture`"" -PassThru
    $deadline = [datetime]::UtcNow.AddSeconds(30)
    do {
        Start-Sleep -Milliseconds 200
        $process.Refresh()
        if ($process.HasExited) {
            throw "La consola terminó al iniciar. Código: $($process.ExitCode)"
        }
        if ($process.MainWindowHandle -ne 0 -and $process.MainWindowTitle -eq 'Iglesia Hub') {
            Write-Host 'La CLI y la ventana principal arrancaron.'
            return
        }
    } while ([datetime]::UtcNow -lt $deadline)
    throw 'La consola no abrió su ventana principal.'
} finally {
    if ($null -ne $process) {
        $process.Refresh()
        if (-not $process.HasExited) {
            Stop-Process -Id $process.Id
            $process.WaitForExit()
        }
        $process.Dispose()
    }
    if (Test-Path -LiteralPath $root) {
        Remove-Item -LiteralPath $root -Recurse -Force
    }
}
