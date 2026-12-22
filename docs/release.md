# Release y empaquetado

## Versión

- Versión actual: **0.17.0**, en `Cargo.toml` (`[workspace.package].version`).
  Se propaga al MSI, al zip, a `FileVersion`/`ProductVersion` del `.exe` y a
  `TERM_PROGRAM_VERSION`.
- La reescritura continúa la numeración de la Axfterm original (0.3.0): el MSI
  usa el mismo `UpgradeCode`, así que instalarlo desinstala la versión anterior
  (`MajorUpgrade`). Cada release debe subir la versión; una menor se rechaza.
- Una build release (sin `debug_assertions`) usa siempre el canal estable:
  `%APPDATA%\axfterm-next`. No hereda la config ni la sesión de la original
  (`%APPDATA%\axfterm`), que quedan intactas en disco.

## Artefactos

```powershell
pwsh -File scripts/package.ps1            # build + zip + MSI + hashes
pwsh -File scripts/package.ps1 -SkipBuild # reutiliza target/release
pwsh -File scripts/package.ps1 -SkipMsi
```

Genera en `dist/`:

| Artefacto | Contenido |
| --- | --- |
| `Axfterm-<versión>-win-x64.zip` | `axfterm.exe`, `axf.exe`, `axfterm.ico`, `conpty.dll`, `OpenConsole.exe`, README, NOTICE y licencias |
| `Axfterm-<versión>-win-x64.msi` | Instalación per-user, menú Inicio, `App Paths` y «Abrir con Axfterm» |
| `SHA256SUMS.txt` | SHA-256 de cada artefacto |

## Requisitos

- **Windows SDK** (`rc.exe`): `crates/app/build.rs` embebe
  `crates/app/assets/axfterm.ico` y los metadatos con `winresource`. En release
  falla si no puede; en debug solo avisa.
- **dotnet**: WiX 5.0.2 como herramienta local (`.config/dotnet-tools.json`).
  Sin dotnet se genera solo el zip, con aviso.

`conpty.dll` y `OpenConsole.exe` son la ConPTY de microsoft/terminal
(vendorizada en `crates/app/assets/conpty/`, ver su README). Van junto al
`.exe` porque la del sistema filtra Sixel y kitty graphics. `crates/app/build.rs`
los copia a `target/<perfil>/` y el zip y el MSI los incluyen. Se actualizan
con `scripts/update-conpty.ps1`.

`axf.exe` (`crates/cli`) es el CLI de control. Va junto a `axfterm.exe`, que lo
busca ahí y lo añade al `PATH` de sus terminales; el instalador no toca el
`PATH` del usuario. Sin él, la app arranca con el control desactivado.

`scripts/verify-exe-icon.ps1` comprueba que cada imagen del `.ico` está
íntegra dentro del `.exe`; `package.ps1` aborta si no coincide.

## Limitaciones conocidas

- Sin instancia única: «Abrir con Axfterm» lanza otro proceso que comparte
  `session.json` con la ventana ya abierta, y sus guardados pueden pisarse.
- El binario no está firmado.
- Imágenes en línea en Windows: la ConPTY lleva su propio modelo de pantalla
  y no sabe que una imagen kitty ocupa celdas. Si redibuja por su cuenta (al
  redimensionar, o con programas que usan la API de consola en vez de VT), el
  texto posterior puede quedar sobre la imagen. No está comprobado si con
  Sixel pasa lo mismo.
