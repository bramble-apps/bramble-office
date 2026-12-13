<#
.SYNOPSIS
    Configura y verifica el entorno reproducible de Keydeck Desktop en Windows 11.
.DESCRIPTION
    Comprueba la presencia de FFmpeg (ffmpeg.exe, ffprobe.exe, ffplay.exe) siguiendo el orden
    determinista de Keydeck:
      1. $env:KEYDECK_FFMPEG_DIR
      2. keynote-linux\bin\
      3. PATH del sistema
    Con -Install descarga la build oficial GPL de BtbN/FFmpeg-Builds (con NVENC, NVDEC, D3D11VA y AV1)
    en keynote-linux\bin\ y verifica las capacidades de aceleración por hardware.
#>
param(
    [switch]$Install
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$binDir = Join-Path $root 'keynote-linux\bin'
$tools = @('ffmpeg.exe', 'ffprobe.exe', 'ffplay.exe')

function Find-KeydeckFfmpeg {
    $candidates = @()
    if ($env:KEYDECK_FFMPEG_DIR) { $candidates += $env:KEYDECK_FFMPEG_DIR }
    $candidates += $binDir
    foreach ($dir in $candidates) {
        if ($dir -and (Test-Path (Join-Path $dir 'ffmpeg.exe'))) {
            return (Join-Path $dir 'ffmpeg.exe')
        }
    }
    $cmd = Get-Command ffmpeg.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    return $null
}

if ($Install) {
    $url = 'https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip'
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("keydeck-ffmpeg-" + [Guid]::NewGuid())
    New-Item -ItemType Directory -Force $tmp, $binDir | Out-Null
    try {
        Write-Host "Descargando FFmpeg (GPL + NVENC/NVDEC/D3D11VA/AV1)..."
        $zip = Join-Path $tmp 'ffmpeg.zip'
        $ProgressPreference = 'SilentlyContinue'
        Invoke-WebRequest -Uri $url -OutFile $zip -UseBasicParsing
        Expand-Archive -Path $zip -DestinationPath $tmp -Force
        $extractedBin = Get-ChildItem -Path $tmp -Directory | ForEach-Object { Join-Path $_.FullName 'bin' } | Where-Object { Test-Path $_ } | Select-Object -First 1
        if (-not $extractedBin) { throw "No se encontró la carpeta bin/ dentro del archivo de FFmpeg." }
        foreach ($t in $tools) {
            $src = Join-Path $extractedBin $t
            if (-not (Test-Path $src)) { throw "Falta $t en la descarga de FFmpeg." }
            Copy-Item -Path $src -Destination (Join-Path $binDir $t) -Force
        }
        Write-Host "FFmpeg instalado en $binDir"
    } finally {
        Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $tmp
    }
}

$ffmpeg = Find-KeydeckFfmpeg
if (-not $ffmpeg) {
    Write-Warning "FFmpeg no encontrado en KEYDECK_FFMPEG_DIR, keynote-linux\bin ni PATH."
    Write-Host "Ejecuta: .\scripts\setup-dev.ps1 -Install"
    exit 1
}

Write-Host "FFmpeg activo: $ffmpeg"
$hw = & $ffmpeg -hide_banner -hwaccels 2>$null
$enc = & $ffmpeg -hide_banner -encoders 2>$null
Write-Host "HW Accels: $((($hw | Where-Object { $_ -and $_ -notmatch 'Hardware acceleration' }) -join ', ').Trim())"
$av1 = ($enc | Select-String -Pattern 'av1_nvenc|h264_nvenc|av1_amf|h264_amf|libsvtav1' | ForEach-Object { $_.ToString().Trim() })
Write-Host "Encoders clave detectados: $($av1.Count)"
