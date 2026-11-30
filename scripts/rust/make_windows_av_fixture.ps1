$ErrorActionPreference = 'Stop'
$root = Join-Path ([System.IO.Path]::GetTempPath()) ("iglesia-hub-av-" + [guid]::NewGuid())
$config = Join-Path $root 'Config'
New-Item -ItemType Directory -Path $config | Out-Null
try {
    $flash = "color=c=black:s=640x360:r=60:d=4,drawbox=c=white:t=fill:enable='gte(t,1)*lt(mod(t,1),0.15)'"
    $tone = "aevalsrc='0.25*sin(2*PI*880*t)*gte(t,1)*lt(mod(t,1),0.15)':s=48000:d=4"
    $clip = Join-Path $root 'sincronia.mp4'
    $ffmpeg = if ($env:IH_FFMPEG) { $env:IH_FFMPEG } else { 'ffmpeg' }
    & $ffmpeg -nostdin -v error -f lavfi -i $flash -f lavfi -i $tone -c:v mpeg4 -c:a aac $clip
    if ($LASTEXITCODE -ne 0) { throw "FFmpeg no pudo generar el clip (código $LASTEXITCODE)." }
    Set-Content -LiteralPath (Join-Path $config 'projects.json') -Encoding utf8NoBOM -Value '{"projects":{"sincronia":{"name":"Prueba audiovisual","shows":[{"id":"sincronia.mp4","type":"video"}]}}}'
} catch {
    Remove-Item -LiteralPath $root -Recurse -Force
    throw
}
$root
