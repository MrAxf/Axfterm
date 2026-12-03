#Requires -Version 5.1
<#
.SYNOPSIS
    Axfterm Studio: compila con la feature `studio`, abre la demo y guarda un
    PNG por escena en `target/studio/shots/`.

.DESCRIPTION
    La app usa un directorio de config aislado (`target/studio/home`) a través
    de `AXFTERM_CONFIG_DIR`, así que nunca toca la config ni la sesión reales.
    Las escenas están definidas en `crates/app/src/studio/mod.rs`; la app sale
    sola al terminar.

.PARAMETER Only
    Escenas a capturar, separadas por comas (por defecto, todas).

.PARAMETER NoBuild
    Reutiliza el binario ya compilado.

.EXAMPLE
    pwsh -File scripts/studio.ps1
.EXAMPLE
    pwsh -File scripts/studio.ps1 -Only one-dark,palette -NoBuild
#>
[CmdletBinding()]
param(
    [string]$Only = '',
    [switch]$NoBuild
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    if (-not $NoBuild) {
        & pwsh -NoProfile -File (Join-Path $PSScriptRoot 'cargo-low.ps1') build -p axfterm --features studio
        if ($LASTEXITCODE -ne 0) { throw "cargo build --features studio falló ($LASTEXITCODE)" }
    }
    $exe = Join-Path $root 'target/debug/axfterm.exe'
    if (-not (Test-Path $exe)) { $exe = Join-Path $root 'target/debug/axfterm' }
    $studio = Join-Path $root 'target/studio'
    $home_dir = Join-Path $studio 'home'
    $shots = Join-Path $studio 'shots'
    New-Item -ItemType Directory -Force $home_dir, $shots | Out-Null
    Get-ChildItem $shots -Filter '*.png' -ErrorAction SilentlyContinue | Remove-Item -Force

    $arguments = @('--studio-shots', $shots)
    if ($Only) { $arguments += @('--studio-only', $Only) }

    $env:AXFTERM_CONFIG_DIR = $home_dir
    $process = Start-Process -FilePath $exe -ArgumentList $arguments -PassThru
    if (-not $process.WaitForExit(180000)) {
        Stop-Process -Id $process.Id -Force
        throw 'Studio no terminó en 3 minutos'
    }
    Get-ChildItem $shots -Filter '*.png' | ForEach-Object { $_.FullName }
}
finally {
    Remove-Item Env:AXFTERM_CONFIG_DIR -ErrorAction SilentlyContinue
    Pop-Location
}
