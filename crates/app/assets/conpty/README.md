# ConPTY vendorizada

`x64/conpty.dll` y `x64/OpenConsole.exe` vienen del paquete NuGet
`Microsoft.Windows.Console.ConPTY` (microsoft/terminal, licencia MIT, firmados
por Microsoft Corporation).

- Versión: **1.25.261109001**
- SHA-256:
  - `conpty.dll`: `e971856f89748dc3b458125e9afdd79b5e9574a7c937676116d3cbbd3b71f492`
  - `OpenConsole.exe`: `b17e48b07ef153b420f0a6e178bacd31fb4c3390e21ae746586213fc0719a775`

## Por qué

La ConPTY del sistema descarta las secuencias DCS y APC: Sixel y kitty graphics
nunca llegan a Axfterm, y contesta DA1 por su cuenta, así que las aplicaciones
no ven que la terminal admite imágenes. Esta versión las deja pasar intactas.

`portable-pty` carga `conpty.dll` desde la carpeta del ejecutable si existe;
`conpty.dll` arranca a su vez el `OpenConsole.exe` que tiene al lado.
`crates/app/build.rs` copia ambos junto a `axfterm.exe` (y a `deps/` para los
tests); `scripts/package.ps1` y el MSI los distribuyen.

## Actualizar

```powershell
pwsh -File scripts/update-conpty.ps1 -Version <versión>
```

Después actualiza la versión y los hashes de este README.
