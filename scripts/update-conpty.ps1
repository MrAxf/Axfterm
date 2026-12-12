#Requires -Version 7
<#
.SYNOPSIS
    Actualiza la ConPTY vendorizada (conpty.dll + OpenConsole.exe).

.DESCRIPTION
    La ConPTY del sistema filtra DCS/APC (Sixel, kitty graphics) y contesta DA1
    por su cuenta. Axfterm distribuye la ConPTY de microsoft/terminal (MIT,
    paquete NuGet `Microsoft.Windows.Console.ConPTY`), que deja pasar esas
    secuencias; portable-pty la prefiere si `conpty.dll` está junto al exe.

    El script descarga la versión pedida, comprueba la firma Authenticode de
    Microsoft y copia los binarios x64 a `crates/app/assets/conpty/x64/`.
    Actualiza a mano la versión y los SHA-256 de su README.

.EXAMPLE
    pwsh -File scripts/update-conpty.ps1 -Version 1.25.261109001
#>
param(
    [Parameter(Mandatory)]
    [string]$Version
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path $PSScriptRoot -Parent
$target = Join-Path $repoRoot 'crates/app/assets/conpty/x64'
$work = Join-Path ([System.IO.Path]::GetTempPath()) "axf-conpty-$Version"
$package = Join-Path $work 'package.zip'
$extracted = Join-Path $work 'x'

New-Item -ItemType Directory -Force $work | Out-Null
$url = "https://api.nuget.org/v3-flatcontainer/microsoft.windows.console.conpty/$Version/microsoft.windows.console.conpty.$Version.nupkg"
Invoke-WebRequest -Uri $url -OutFile $package
Expand-Archive -Path $package -DestinationPath $extracted -Force

$files = @(
    (Join-Path $extracted 'runtimes/win-x64/native/conpty.dll'),
    (Join-Path $extracted 'build/native/runtimes/x64/OpenConsole.exe')
)
foreach ($file in $files) {
    $signature = Get-AuthenticodeSignature $file
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') {
        throw "Firma no válida en ${file}: $($signature.Status)"
    }
}

New-Item -ItemType Directory -Force $target | Out-Null
foreach ($file in $files) {
    Copy-Item $file $target -Force
    $hash = (Get-FileHash (Join-Path $target (Split-Path $file -Leaf)) -Algorithm SHA256).Hash.ToLowerInvariant()
    Write-Host "$(Split-Path $file -Leaf)  $hash"
}
Write-Host "ConPTY $Version copiada a $target" -ForegroundColor Green
