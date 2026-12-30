<#
.SYNOPSIS
    Prepara las herramientas externas (yt-dlp.exe y guía de mpv.exe) en la carpeta de UltraStage.
.DESCRIPTION
    Descarga yt-dlp.exe desde su release oficial en GitHub y comprueba si mpv.exe ya está presente.
    Si falta mpv.exe, muestra los enlaces oficiales para Windows x64.
#>
param(
    [string]$TargetDir = (Split-Path -Parent $PSScriptRoot)
)

$ErrorActionPreference = "Stop"

Write-Host "=== UltraStage — Preparar herramientas externas ===" -ForegroundColor Cyan
Write-Host "Carpeta destino: $TargetDir`n"

# 1. yt-dlp.exe (opcional, para YouTube Karaoke)
$ytdlpPath = Join-Path $TargetDir "yt-dlp.exe"
if (Test-Path -LiteralPath $ytdlpPath) {
    Write-Host "[OK] yt-dlp.exe ya existe en $ytdlpPath" -ForegroundColor Green
} else {
    Write-Host "[...] Descargando yt-dlp.exe oficial desde GitHub..." -ForegroundColor Yellow
    $url = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
    Invoke-WebRequest -Uri $url -OutFile $ytdlpPath -UseBasicParsing
    Write-Host "[OK] yt-dlp.exe descargado." -ForegroundColor Green
}

# 2. mpv.exe (obligatorio para reproducir vídeo y audio)
$mpvPath = Join-Path $TargetDir "mpv.exe"
if (Test-Path -LiteralPath $mpvPath) {
    Write-Host "[OK] mpv.exe ya existe en $mpvPath" -ForegroundColor Green
} else {
    Write-Host "`n[FALTA] mpv.exe (obligatorio para reproducir canciones)" -ForegroundColor Yellow
    Write-Host "Descarga una compilación oficial de mpv para Windows x64 y copia mpv.exe junto a UltraStage.exe:"
    Write-Host "  - https://mpv.io/installation/"
    Write-Host "  - https://github.com/shinchiro/mpv-winbuild-cmake/releases"
    Write-Host "  - https://github.com/zhongfly/mpv-winbuild/releases`n"
}

Write-Host "Listo." -ForegroundColor Cyan
