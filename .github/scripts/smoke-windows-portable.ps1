param(
    [Parameter(Mandatory, ParameterSetName = 'Archive')]
    [string] $Archive,
    [Parameter(Mandatory, ParameterSetName = 'Installed')]
    [string] $Bin,
    [Parameter(ParameterSetName = 'Installed')]
    [string] $FixtureRoot
)

$ErrorActionPreference = 'Stop'
$root = Join-Path ([System.IO.Path]::GetTempPath()) ("ih-portable-" + [guid]::NewGuid())
$process = $null
try {
    if ($PSCmdlet.ParameterSetName -eq 'Archive') {
        Expand-Archive -LiteralPath $Archive -DestinationPath $root
        $Bin = Join-Path $root 'Iglesia-Hub'
    }
    $fixture = Join-Path ($FixtureRoot ? $FixtureRoot : $root) 'FreeShow prueba'
    New-Item -ItemType Directory -Path (Join-Path $fixture 'Shows'), (Join-Path $fixture 'Config') | Out-Null
    Set-Content -Encoding utf8NoBOM -LiteralPath (Join-Path $fixture 'Shows\a.show') -Value '["a",{"slides":{"uno":{"items":[{"lines":[{"text":[{"value":"Primera"}]}]}]},"dos":{"items":[{"lines":[{"text":[{"value":"Segunda"}]}]}]}}}]'
    Set-Content -Encoding utf8NoBOM -LiteralPath (Join-Path $fixture 'Config\projects.json') -Value '{"projects":{"culto":{"shows":[{"id":"a"}]}}}'

    $dataFiles = @((Join-Path $fixture 'Shows\a.show'), (Join-Path $fixture 'Config\projects.json'))
    $before = (Get-FileHash -LiteralPath $dataFiles).Hash
    $result = & (Join-Path $bin 'ih-cli.exe') $fixture open culto next snapshot
    if ($LASTEXITCODE -ne 0 -or $result -notcontains 'Segunda') {
        throw "La CLI no abrió ni recorrió el proyecto. Salida: $result"
    }

    $startup = [System.Diagnostics.Stopwatch]::StartNew()
    $process = Start-Process -FilePath (Join-Path $bin 'ih-ui.exe') -ArgumentList "--data `"$fixture`"" -PassThru
    do {
        Start-Sleep -Milliseconds 50
        $process.Refresh()
        if ($process.HasExited) {
            throw "La consola terminó al iniciar. Código: $($process.ExitCode)"
        }
        if ($process.MainWindowHandle -ne 0 -and $process.MainWindowTitle -eq 'Iglesia Hub') {
            $elapsed = $startup.ElapsedMilliseconds
            $workingSet = [math]::Round($process.WorkingSet64 / 1MB, 1).ToString(
                '0.0', [Globalization.CultureInfo]::InvariantCulture
            )
            $package = if ($PSCmdlet.ParameterSetName -eq 'Archive') { 'ZIP' } else { 'MSI' }
            Write-Host "$package · Ventana principal en $elapsed ms · Memoria residente $workingSet MiB"
            if ($env:GITHUB_STEP_SUMMARY) {
                @(
                    "### Arranque de Iglesia Hub ($package)"
                    ''
                    '| Métrica | Valor |'
                    '| --- | --- |'
                    "| Tiempo hasta detectar la ventana principal | $elapsed ms |"
                    "| Memoria residente en ese momento | $workingSet MiB |"
                    ''
                ) | Add-Content -Encoding utf8NoBOM -LiteralPath $env:GITHUB_STEP_SUMMARY
            }
            if (($before -join ',') -ne ((Get-FileHash -LiteralPath $dataFiles).Hash -join ',')) {
                throw 'Los datos de FreeShow cambiaron al abrirlos.'
            }
            return
        }
    } while ($startup.Elapsed.TotalSeconds -lt 30)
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
