# Release y empaquetado

## Versión

- Versión actual: **0.7.1**, en `Cargo.toml` (`[workspace.package].version`).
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
| `Axfterm-<versión>-win-x64.zip` | `axfterm.exe`, `axfterm.ico`, README, NOTICE y licencias |
| `Axfterm-<versión>-win-x64.msi` | Instalación per-user, menú Inicio, `App Paths` y «Abrir con Axfterm» |
| `SHA256SUMS.txt` | SHA-256 de cada artefacto |

## Requisitos

- **Windows SDK** (`rc.exe`): `crates/app/build.rs` embebe
  `crates/app/assets/axfterm.ico` y los metadatos con `winresource`. En release
  falla si no puede; en debug solo avisa.
- **dotnet**: WiX 5.0.2 como herramienta local (`.config/dotnet-tools.json`).
  Sin dotnet se genera solo el zip, con aviso.

`scripts/verify-exe-icon.ps1` comprueba que cada imagen del `.ico` está
íntegra dentro del `.exe`; `package.ps1` aborta si no coincide.

## Limitaciones conocidas

- Sin instancia única: «Abrir con Axfterm» lanza otro proceso que comparte
  `session.json` con la ventana ya abierta, y sus guardados pueden pisarse.
- El binario no está firmado.
