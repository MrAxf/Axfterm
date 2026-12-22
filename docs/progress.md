# Progreso

Lo más reciente arriba.

- 2026-12-22: release 0.17.0: rediseño de la bienvenida.

- 2026-12-22: rediseño de la bienvenida (prototipo en `docs/design/welcome/`).
  Pasa a ser una vista propia con foco (`panes/welcome/`, `WelcomeView`): las
  flechas recorren las tarjetas, Inicio vuelve a la primera, Enter abre y el
  pie dice qué hará. Tarjeta del proyecto (host, ruta, rama y cambios) con
  «Nueva terminal» y su perfil por defecto; agentes (atajo o cuota), otros
  perfiles y SSH en una rejilla de 3, 2 o 1 columnas según el ancho; con más
  de 6 perfiles, «Ver todos» abre el lanzador; atajos en píldoras pulsables.
  Panel vacío junto a otros con cabecera corta y «Cerrar panel». Sin
  proyectos, la app ya no abre sola una terminal en la carpeta personal:
  ofrece añadir una carpeta (local, WSL o SSH) o abrir esa terminal. Se quita
  «Otros proyectos» (ya está la sidebar) y la versión pasa al pie. Un panel
  vacío solo lleva el anillo si tiene el teclado. Escenas de Studio
  `welcome-*`.

- 2026-12-22: release 0.16.0: rediseño del panel derecho (Archivos, Git,
  Contenedores y Puertos) y de Ajustes, y puertos de Docker en su proyecto.

- 2026-12-22: rediseño de Puertos y Contenedores (prototipo en
  `docs/design/ports-containers/`). Cabecera común, filtro de texto (se
  escribe con la lista enfocada) con alcance «Proyecto / Todos» y recuento,
  filas de dos líneas con acciones y `⋯` al pasar el ratón, confirmación en
  tarjeta roja y carga con esqueleto. Puertos: número en pastilla, aviso
  «Red» si no escucha solo en loopback, enlace a la terminal de origen y
  grupos plegables en «Todos». Contenedores: tarjeta de Compose con el estado
  de cada servicio y un solo botón, y «N caídos» en el stack.
  Arreglo: los puertos de Docker no salían en el proyecto, porque los abre un
  relé sin dueño. Ahora se leen también del CLI (`ports/published.rs`), con el
  proyecto de su contenedor, y sustituyen a los sockets del relé; cada engine
  se sondea aparte para no retrasar los demás. Las piezas comunes del panel
  están en `right_dock/{filter,parts}.rs`. Escenas de Studio `dock-ports-*` y
  `dock-containers-*`.
- 2026-12-22: rediseño y auditoría del panel Git (prototipo en
  `docs/design/git-panel/`). Cabecera común, tarjeta de rama con botón de
  sincronizar o «Publicar», selector de ramas flotante, total `+N −M`,
  «Preparar todo» si no hay nada preparado, nº de preparados en «Commit…»,
  filas como las de Archivos con `⋯`, descarte en tarjeta roja, fecha en el
  grafo y tarjeta del commit por bloques. Un solo estado vacío cuando no hay
  repo que enseñar. Asistente de commit en 3 pasos (Tipo › Mensaje ›
  Detalles) con vista previa viva; Ctrl+Enter va al campo que falla. Los
  borradores son de cada proyecto y un commit solo vacía el suyo.
  Arreglos: las carpetas sin seguimiento salen con sus archivos
  (`--untracked-files=all`) y los repos anidados y submódulos, con su
  nombre; descartar no los toca y borra las carpetas que deja vacías.
  Cambios del agente por turnos (`model/git/agent.rs`), con fotos del árbol
  (`axf_git::snapshot`): lo que edita el usuario entre turnos ya no se le
  atribuye; el filtro se actualiza solo y abre el proyecto del agente. Las
  líneas `+/−` se releen con cada lectura y cuentan los archivos nuevos; las
  órdenes con muchos archivos van por tandas; el cursor no se pierde al
  preparar. «Preparar todo» con filtro o conflictos solo toca lo visible de
  «Cambios». El asa de ancho del panel derecho desaparece si la ventana no
  deja cambiarlo. Escenas de Studio `dock-git-*` y `commit-*`.
- 2026-12-22: rediseño del panel de Ajustes (prototipo en
  `docs/design/settings/`). Cabecera con insignia, buscador global (`Ctrl+F`)
  y menú `⋯`; raíl agrupado con punto en las secciones con cambios; opciones
  en tarjetas a partir de una tabla (`settings/catalog.rs`), cada una con «↺»
  si ha cambiado; pie con la lista de cambios sin guardar. Terminal, con
  muestra viva y forma del cursor (`terminal.cursor_style`, mientras el
  programa no pida otra). Perfiles y reglas se editan en su propia tarjeta y
  se ordenan arrastrando o con Alt+↑/↓. Un atajo ocupado se puede reasignar.
  Los selectores de fuente conservan su buscador.
- 2026-12-22: con la sidebar plegada, cada proyecto del raíl muestra el estado
  más urgente de sus agentes, con el recuento en el tooltip.
- 2026-12-21: rediseño del panel derecho, parte global y Archivos
  (prototipo en `docs/design/right-dock/`). Raíl con la sección abierta como
  botón-tarjeta con borde y halo, tooltip con el atajo como tecla
  (`key_tooltip`) y avisos visibles con el panel cerrado: Git, número de
  cambios; Contenedores, punto si alguno del proyecto se ha caído
  (`Container::is_failing`, con la última lectura). Ancho del panel
  ajustable arrastrando el borde izquierdo de la tarjeta (doble clic: por
  defecto), guardado en la sesión (`DockState::width`). Cabecera común
  `right_dock/header.rs` (insignia, título, proyecto · Local/WSL/SSH · ruta,
  acciones); de momento solo la usa Archivos. `EmptyState::ring()` para los
  vacíos de los laterales. Explorador: filtro por nombre en todo el proyecto
  (`ProjectLocation::search`, local con `ignore` y WSL con `find`, tope de
  400) en un pozo con halo; escribir con el árbol enfocado empieza a
  filtrar; píldora «Cambios» que deja solo lo que git marca, sin tocar el
  disco (`Decorations::changed`). Filas nuevas (`explorer/row.rs`): guías de
  sangría con la de la carpeta del cursor en acento, selección en tarjeta
  con halo, letra git en píldora y, en carpetas, punto con tooltip «Contiene
  N cambios · …» (`Decorations::summary`), acciones al pasar el ratón (nueva
  terminal aquí, insertar ruta, menú). Menú con sección «Ruta». Pie con la
  ruta del cursor. Escenas de Studio `dock-explorer-filter` y
  `dock-explorer-changes`. Contenedores, Puertos y Git quedan para después.

- 2026-12-21: release 0.15.0: rediseño de las notificaciones, la paleta de
  comandos, el asistente de perfiles SSH y los diálogos de carpeta WSL/SSH.

- 2026-12-21: rediseño de las notificaciones (prototipo en
  `docs/design/notifications/`). Los avisos tienen tono (info, éxito,
  atención, error), origen («proyecto · pestaña»), icono propio o el del
  agente con su punto de estado y una acción («Ir» a la pestaña, «Abrir»
  `config.toml`). El historial agrupa los repetidos (×N, 10 min). Pila
  flotante propia (`toasts.rs`, `ToastStack`): en baraja con el más
  reciente delante; con el ratón encima se despliega («Ver todo»,
  «Descartar») y la cuenta atrás se pausa. Barra de vida de 5 s (info y
  éxito) o 12 s (error); los de atención no caducan y se van al visitar su
  pestaña, que también los marca leídos. Al sobrar sale el más antiguo que no
  espere al usuario. El popover (`notifications.rs`) pasa a cabecera con «sin
  leer», marcar leído y limpiar con confirmación, filtros Todas · Agentes ·
  Errores, grupos Sin leer · Últimas 24 h · Antes, filas con punto de no
  leído, «esperando» si el agente aún espera, ✕ y › al pasar el ratón, y
  teclado (↑↓, Enter, Supr, ←→, Esc). Se marca leído al cerrarlo y abrirlo
  recoge la pila. La campana toma el tono más grave sin leer. Acciones nuevas
  sin atajo por defecto: `notifications.open_latest` y
  `notifications.dismiss`. Escenas de Studio `toasts` y `toasts-expanded`.

- 2026-12-21: rediseño de la paleta de comandos (prototipo en
  `docs/design/palette/`). `palette.rs` pasa a `palette/` (`mod.rs` estado y
  filtrado, `items.rs` fuentes y tabla de tipos, `render.rs` pintado). Campo
  en un pozo redondeado con halo al enfocar; píldoras de ámbito con contador
  (Todo · Terminales `@` · Acciones `>` · Agentes `#` · Perfiles `+` · Temas
  `~`): Tab/Shift+Tab o el prefijo las activan, el ámbito activo va como
  píldora en el campo y Esc o Backspace con el campo vacío lo quitan. Sin
  consulta, en «Todo» cada sección enseña 5 (las terminales, todas) con «Ver
  todas». Fila elegida en tarjeta con borde y halo de acento y `enter`;
  icono en cuadrado con el estado del agente en la esquina y en píldora,
  «Actual» en la terminal enfocada y el tema en uso, muestras de color en los
  temas, que se previsualizan al seleccionarlos (al cerrar sin elegir se
  descarta, con la misma vista previa de los Ajustes). Pie sin franja con lo
  que hará `enter`.

- 2026-12-21: rediseño del asistente «Nuevo / Editar perfil SSH» (prototipo
  en `docs/design/ssh-wizard/`). Pasa de 7 pasos de un campo a 4: Origen →
  Conexión (host, usuario y puerto) → Identidad (clave y nombre) → Resumen;
  una edición son 3 y empieza en el resumen. Mismo marco que los diálogos de
  carpeta (`dialog_frame.rs`, que ahora también da las píldoras de paso, las
  tarjetas elegibles y las notas): pasos en píldora (los hechos vuelven al
  pulsarlos), origen en tarjetas, campos con etiqueta y ayuda fija que el
  error sustituye (borde y halo rojos en el campo que falla), Tab/Shift+Tab
  entre campos, resumen en tarjeta con cada fila llevando a su campo y el
  comando `ssh` en mono, «Guardando…» con spinner. La validación por paso
  devuelve el campo que falla (`steps::Invalid`). La píldora de paso y su
  insignia salen de `UiMetrics::step_pill`, en píxeles físicos enteros con el
  mismo hueco arriba y abajo: el número queda centrado a cualquier escala.
  Escenas de Studio `ssh-wizard-connection` (con error) y
  `ssh-wizard-font-12`/`-17`.

- 2026-12-21: rediseño de los diálogos «Añadir proyecto WSL» y «Añadir
  proyecto SSH» (prototipo en `docs/design/folder-dialogs/`). Marco común
  (`dialog_frame.rs`): cabecera con insignia, título, subtítulo y ✕;
  botonera sin franja con atajos a la izquierda. WSL: distros en píldora con
  su icono (Alt+←/→ cambia de distro); sin distros, aviso ámbar. SSH: pasos
  «1 Perfil › 2 Carpeta» en píldora (el paso hecho vuelve atrás), perfiles
  en tarjeta con destino en mono y halo en la elegida, «Nuevo perfil SSH…»
  con borde discontinuo; en el paso 2, tarjeta del host con el estado de la
  conexión y «Cambiar». Explorador en un pozo redondeado: campo de ruta en
  mono con halo al enfocar, migas en píldora con el home resumido en `~`,
  fila elegida como las pestañas con `tab`, estados centrados con icono y la
  línea «Se añadirá `~/x` como x». «Comprobando…» con spinner
  (`Button::spinning`). Escena de Studio `wsl-dialog`.

- 2026-12-20: release 0.14.0: rediseño de la barra de estado y de los menús,
  lanzador con filtro y opciones de cierre en el menú de pestaña.

- 2026-12-20: menús con el diseño nuevo. El desplegable de nueva terminal o
  agente (pie de la sidebar, tecla `A` y `⌄` de cada tira) es un lanzador
  propio con filtro (`LauncherPopover`, prototipo en `docs/design/tabs/`):
  grupos Terminal, Agente y Panel, icono por perfil, barra de cuota por
  agente, atajos y ↑↓ / Enter / Esc. Ya no ofrece perfiles SSH ni «Nuevo
  perfil SSH…»: eso va con los proyectos. Todos los menús desplegables y
  contextuales usan las mismas filas (`MenuEntry`): icono, etiqueta y atajo a
  la derecha, sin «(Enter)» en el texto; «añadir proyecto» lleva iconos de
  carpeta, WSL y SSH. El menú de una pestaña añade «Cerrar las demás» y
  «Cerrar todas» (del panel), con confirmación si hay procesos vivos.

- 2026-12-20: rediseño de la barra de estado en la línea de la sidebar y las
  pestañas (prototipo en `docs/design/footer/`). Los agentes pasan a la
  izquierda, en una zona del ancho de la sidebar (o de su raíl): una píldora
  tintada por estado con su punto y su número; plegada, solo el estado más
  urgente con el total. El clic va al siguiente agente que requiere
  atención y al pasar el ratón sube una ficha con los agentes activos
  agrupados por estado, con proyecto y tiempo; clic en uno va a su pestaña.
  El contexto de la terminal empieza donde empiezan los paneles. Sin
  separadores: elementos en píldora fantasma; `config.toml` con errores es
  una píldora ámbar. Sale el selector de tema (sigue en la paleta).
  El proyecto plegado de la sidebar y la paleta usan también los puntos
  nuevos de estado (sin spinner ni iconos).

- 2026-12-19: release 0.13.0: rediseño de la sidebar y de las pestañas, y
  arreglos del panel Git.

- 2026-12-19: rediseño de las pestañas en la línea de la sidebar (prototipo
  en `docs/design/tabs/`). La activa del panel con teclado es la tarjeta
  activa de la sidebar: fondo y borde de acento y título en negrita, sin
  subrayado; la de un panel sin foco queda como tarjeta neutra. Mismos
  puntos de estado que las tarjetas y chip `+N −M` con los cambios del
  agente. Al dejar el ratón sobre una pestaña cae debajo la misma ficha que
  la sidebar (extraída a `tab_sheet`). El `⌄` de la tira abre el menú del
  lanzador del pie, en ese panel, más las acciones del panel.

- 2026-12-19: rediseño de la sidebar (prototipo en `docs/design/sidebar/`).
  Cada proyecto es un bloque; el actual lleva borde de acento y halo. Sus
  terminales cuelgan de una guía en árbol con codo en acento para la activa
  y en advertencia para la que pide atención. La barra de agentes da paso a
  un pie que abre en el proyecto actual: icono de terminal con su menú de
  perfiles y agentes, y un botón por agente con su anillo de cuota. Con la
  lista enfocada, `T` abre una terminal en el proyecto de la fila, `A` el
  menú sobre el pie e `I` la ficha de la tarjeta. Las tarjetas pasan a dos
  líneas (título y cambios; punto bajo el icono, estado y tiempo) y el
  estado se marca con puntos (el de «trabajando» late). Al pasar el ratón,
  una ficha de ancho fijo a la derecha de la sidebar enseña agente, perfil,
  proyecto y rama, directorio, tiempos, cambios y cuota. El filtro pasa a
  píldoras con recuentos y el raíl plegado muestra un avatar por proyecto
  con su aviso.

- 2026-12-18: panel Git. El asistente de commit ya no pierde el footer
  escrito sin pulsar Enter: entra en la vista previa y en el commit, y
  «Siguiente» lo añade a la lista. «Sin seguimiento» se fusiona en
  «Cambios» (los archivos nuevos llevan `U`; diff y descarte según el tipo).

- 2026-12-17: release 0.12.0: control por CLI (`axf`) con skill para agentes y
  paneles por proyecto.

- 2026-12-17: M17, control por CLI. `axf` (crates `axf_cli`, `axf_control` y
  `axf_ipc`, este extraído de askpass) ve proyectos, terminales y agentes;
  abre, crea, lee y cierra terminales; ejecuta comandos, y lanza agentes con
  prompt. Solo dentro de Axfterm: cada pestaña local o WSL recibe
  `AXFTERM_ENV=1`, canal y token propios. Lo creado queda en segundo plano.
  Sección `[control]`; `axf.exe` en el zip y el MSI; skill pública en
  `skills/axfterm/`.

- 2026-12-17: paneles por proyecto. Cada proyecto tiene su layout de paneles
  y su foco; se ve el del actual y los demás quedan ocultos con sus
  terminales en marcha. Clic en un proyecto de la sidebar lo selecciona (y
  si ya lo está, lo pliega), `project.next`/`project.previous`
  (`ctrl-alt-pagedown`/`ctrl-alt-pageup`) lo recorren, y el actual va
  resaltado. Un proyecto sin terminales muestra la bienvenida. `session.json`
  pasa a la versión 2; la 1 se reparte al leerla conservando la disposición.
  Las pestañas restauradas de un proyecto oculto arrancan al visitarlo.
  Escenas `project-other` y `project-empty` en Studio.

- 2026-12-15: release 0.11.0: buscar en el scrollback, perfiles SSH con
  asistente, login en modal y explorador de carpetas remotas, y puertos
  dentro de WSL.

- 2026-12-15: M16, explorador de carpetas remotas. «Añadir proyecto SSH»
  va en dos pasos: perfil y carpeta. El paso de carpeta conecta (login en el
  modal de askpass, con etiquetas de exploración que no son pestañas) con
  una sola sesión `ssh -T … sh` y navega con el explorador de WSL, extraído a
  `FolderBrowser` (`folder_browser/`, `FolderSource` con `WslSource` y
  `SshSource`). El proyecto toma el nombre de la carpeta. El asistente de
  perfiles ya no se salta «Usuario»: Enter en un campo llegaba dos veces
  (propagado como `Advance` y como `PressEnter`). Citado POSIX en
  `posix.rs`. Escena `ssh-dialog-folders` en Studio.

- 2026-12-15: M16, perfiles SSH guardados. Los perfiles SSH pasan a
  `config.toml`: `[[profiles]]` con `[profiles.ssh]` (`host`, `user`,
  `port`, `identity`) y `command` derivado al cargar. Asistente paso a paso
  «Nuevo perfil SSH…» (`ssh.new_profile`, menú `+`, paleta, Ajustes ›
  Perfiles y «Añadir proyecto SSH…»): origen (a mano o un `Host` de
  `~/.ssh/config`), host, usuario, puerto, clave privada, nombre y resumen;
  «Editar» en Ajustes lo reabre. Los hosts de `~/.ssh/config` ya no son
  perfiles en memoria (se quitan `[ssh] discover` y la vigilancia de
  `~/.ssh`). Un proyecto SSH apunta a un perfil
  (`ProjectHost::Ssh { profile }`), así que varios proyectos comparten
  perfil; la sidebar muestra su nombre. Escenas `ssh-wizard-*` en Studio.

- 2026-12-15: M16, perfiles SSH. Cada `Host` sin comodines de
  `~/.ssh/config` (con `Include`) es un perfil `ssh -t <host>` en memoria:
  menú `+`, bienvenida, paleta y Ajustes › Perfiles (solo lectura, «Copiar a
  mis perfiles»); sección `[ssh]` (`discover`, `binary`, `exclude`) y
  relectura al cambiar `~/.ssh`. Proyectos SSH (`ProjectHost::Ssh`) desde
  «Añadir proyecto SSH…»: las pestañas entran con `cd <raíz> && exec $SHELL
  -l` y el dock muestra «No disponible en proyectos SSH». Login con modal:
  crate nuevo `axf_askpass` (named pipe con DACL de dueño y token por
  pestaña); `ssh` pide contraseña, passphrase o confirmación del host vía
  `SSH_ASKPASS` y Axfterm la muestra en un modal sin guardarla. Botón
  «Reconectar» en el aviso de fin de una pestaña SSH. Agentes remotos por
  OSC 7501 y título; la tarjeta indica el host. Escenas `ssh-dialog` y
  `askpass-*` en Studio.

- 2026-12-15: plan: se retira M16 (integración de shell OSC 133); cada
  shell gestiona su propio prompt e historial sin que Axfterm inyecte
  scripts. Los perfiles SSH pasan a ser M16.

- 2026-12-15: M15, buscar en el scrollback. `ctrl-shift-f` (acción
  `terminal.find`, también en el menú contextual) abre una barra flotante
  por terminal que busca en pantalla + historial con la regex de alacritty
  en el hilo parser: literal, mayúsculas, palabra completa o regex,
  coincidencias partidas por ajuste de línea, contador «3 de 27» (tope
  10 000), `Intro`/`F3` y sus variantes con `Mayús` para saltar, `Esc` para
  cerrar. Resaltado con los tokens nuevos `search_match` y
  `search_match_active` y marcas en la scrollbar. La enfocada sigue anclada
  aunque llegue salida. En pantalla alternativa solo se busca lo visible.
  Escena `find` en Studio.

- 2026-12-15: plan ampliado con M15 (buscar en el scrollback), M16
  (integración de shell OSC 133) y M17 (perfiles SSH).

- 2026-12-15: plan: se retira M15 (worktrees por agente); los propios
  agentes gestionan sus worktrees.

- 2026-12-15: release 0.10.0: grafo de commits con tarjeta al pasar el
  ratón, vista en árbol, secciones redimensionables en el panel Git y
  arreglo del paso de cambio incompatible del asistente de commit.

- 2026-12-15: grafo de commits y secciones redimensionables en el panel Git.
  El panel se divide en «Cambios» y «Grafo», con cabeceras plegables y un
  divisor arrastrable (doble clic restablece); pesos y plegado se guardan en
  la sesión (`DockState.git_sections`, `git_collapsed_sections`). El grafo
  (`axf_git::log` + `axf_git::graph`) pinta carriles de colores del tema,
  nodos (merge hueco, HEAD con anillo), refs, autor y fecha relativa; lee
  200 commits por página («Cargar más») en segundo plano, con alcance
  «Automático» (HEAD y su upstream) o «Todas» (`git.graph_scope`). Cada
  commit se despliega con sus archivos (diff en pestaña con `git show`),
  menú contextual y teclado propio (`git.focus_graph`). Arreglo: en el
  asistente de commit, «Sí» en cambio incompatible ya no bloquea el avance;
  la nota es un paso propio que solo aparece con «Sí». Los códigos gitmoji
  de los mensajes (`:bug:`) se ven como emoji en el grafo (`axf_git::emoji`).
  Cada fila muestra asunto y autor en un solo texto recortado con «…»; al
  pasar el ratón, una tarjeta (estilo GitLens, a la izquierda del panel y
  siempre del mismo ancho) con autor, fecha local,
  mensaje completo, archivos y líneas cambiadas (`git show --shortstat`),
  hash (clic copia) y «Abrir en GitHub/GitLab/Bitbucket»
  (`axf_git::remote_web`).

- 2026-12-14: vista en árbol en el panel Git. Botón en la cabecera y
  `git.toggle_tree_view` alternan lista/árbol (se guarda en la sesión,
  `DockState.git_tree`). En árbol cada grupo se agrupa por carpetas
  (carpetas primero, cadenas de una sola subcarpeta fusionadas como
  `src/app/git`), plegables con ratón o ←/→; ← en un archivo sube a su
  carpeta. Preparar, quitar, descartar, revelar y copiar ruta funcionan
  también sobre una carpeta entera.

- 2026-12-14: release 0.9.0: panel Git (M14) con selector de ramas,
  sincronización y commit guiado (Conventional Commits + gitmoji), raíl del
  dock reordenable, enlaces clicables (M12) y ligaduras de fuente (M13).

- 2026-12-13: raíl del dock reordenable, ramas, sincronización y commit
  guiado (Conventional Commits).
  - **Raíl**: las secciones (archivos, contenedores, puertos, Git) se
    arrastran para reordenarlas (línea de inserción como en la sidebar) o
    se mueven con `dock.move_panel_up/down` (sin atajo por defecto: no
    roba teclas al PTY). El orden se guarda en la sesión
    (`DockState.order`, por id; desconocidos fuera, nuevos al final).
  - **`axf_git`**: `branches` (`for-each-ref`, validación de nombres),
    `sync` (`fetch --prune`, `pull --no-edit` si va por detrás, `push` si
    va por delante, `push -u` sin upstream), `conventional` (composición y
    validación según Conventional Commits 1.0.0), `GitError::Auth` y
    `REMOTE_TIMEOUT` (120 s). Test de integración contra un remoto bare.
  - **Panel Git**: la rama de la cabecera abre un selector (filtro,
    locales, remotas sin rama local que crean la que las sigue con
    `switch --track`, y «Crear rama» con el texto). Botón «Sincronizar» en
    segundo plano con aviso del resultado; si el remoto pide credenciales
    sugiere Pull/Push en pestaña, que siguen en el menú «⋯».
  - **Commit guiado** en un modal (el panel solo tiene «Commit…», y
    «Continuar commit…» con la cabecera si hay borrador): tipo → icono
    (gitmoji, sugerido según el tipo, tras los dos puntos:
    `feat(api): ✨ …`) → ámbito → descripción → cuerpo (multilínea) →
    cambio incompatible → footers → vista previa con avisos. Enter avanza,
    Esc retrocede, Ctrl+Enter confirma; cerrar conserva el borrador. `[git] conventional_commits`
    (por defecto `true`; `false` vuelve al campo libre) y su interruptor en
    Ajustes › Git.
  - **Acciones**: `git.sync`, `git.switch_branch`, `git.create_branch`,
    `dock.move_panel_up`, `dock.move_panel_down`. Componente `TextArea` en
    `axf_ui`; iconos Lucide `refresh-cw` y `git-branch-plus`.

- 2026-12-12: M14, panel Git en el dock.
  - **`axf_git`** (crate nuevo, sin GPUI): `Repo` local o WSL
    (`wsl.exe -e git`), `status --porcelain=v2 -z --branch`, `numstat`,
    `worktree list`, `rev-parse` (raíz, prefijo y `.git`), órdenes con
    pathspec `:(top,literal)` y `GitWatcher` sobre `.git` y el árbol
    (respeta el `.gitignore` de la raíz). Todo con `--no-optional-locks`.
  - **Modelo** (`app/model/git/`): estado por proyecto compartido por el
    panel, el explorador y la sidebar. Watcher en local y sondeo en WSL,
    con espera creciente si git falla.
  - **Panel** (`app/git/`, `GitView`): rama, upstream y ↑↓; grupos
    Conflictos/Preparados/Cambios/Sin seguimiento plegables con `+/−` por
    archivo; preparar, quitar y descartar en segundo plano; diff, push,
    pull y fetch en pestaña (`[git] pager`); commit desde el campo.
  - **Fuera del panel**: color y letra en el explorador (tokens
    `git_added`/`git_modified`/`git_deleted`/`git_conflict`), rama en la
    fila del proyecto y «+N −M en K archivos» en la tarjeta del agente, que
    abre el panel filtrado (foto con `git stash create`).
  - **Config y acciones**: `[git]` (`enabled`, `binary`, `pager`,
    `explorer_decorations`, `sidebar_branch`, `refresh_ms`), Ajustes › Git y
    `git.focus` (`ctrl-alt-shift-g`), `git.refresh`, `git.stage_all`,
    `git.commit`, `git.open_diff`, `git.push`, `git.pull`, `git.fetch`.
  - **Studio**: escenas `dock-git` y `dock-explorer` sobre un repo de demo.
  - `axf_files::wsl::run_with_input` (stdin) y `ListRow::label_color`.

- 2026-12-12: M13, ligaduras de fuente.
  - **Spike**: DirectWrite (gpui-pre 0.3.12) activa `liga`/`clig`/`calt` por
    defecto, así que las ligaduras ya se veían. Studio lo confirma con las
    escenas `ligatures` y `ligatures-off`.
  - **Config**: `terminal.font_ligatures` (por defecto `true`) y
    `terminal.font_features` (`"ss01"`, `"cv05=2"`, `"-calt"`), validadas
    con `axf_config::parse_font_feature`. Interruptor en Ajustes › Terminal
    con vista previa.
  - **Estilo**: `TerminalStyle.font_features` desde
    `axf_term_view::terminal_font_features`. `Metrics::new` las aplica
    después del respaldo monoespaciado.
  - **Cursor**: con ligaduras, la celda bajo el cursor de bloque se shapea
    aparte (`GridRow` por segmentos, `text::slice_runs`). La caché de la fila
    guarda la columna aislada.

- 2026-12-12: M12, URLs y rutas clicables.
  - **Detección pura** en `term_view/src/links/`, que sustituye a `url.rs`.
    - Reconoce `http(s)`, `file://`, rutas Windows, UNC, WSL, Unix y relativas,
      además de palabras sueltas con extensión.
    - Lee la posición en los formatos `:42:7`, `(42,7)` y `File "x", line 42`.
    - El motor publica `RowUpdate.wrapped` y la línea lógica une las filas
      partidas por ajuste.
    - Tests en tabla con salidas de rustc, cargo, tsc, MSVC, pytest, git y
      Claude Code.
  - **Resolución** (`links/resolve`): una ruta relativa se prueba contra el cwd
    de OSC 7 y luego contra la raíz del proyecto. `a/`/`b/` de `git diff` y
    `/c/…` de MSYS cuentan, y en WSL se usa `axf_core::wsl_unc`. La existencia
    se comprueba en el executor de fondo, con caché de 5 s.
  - **Ratón**: con Ctrl el enlace se subraya, el cursor pasa a mano y el
    tooltip dice qué hará el clic. Ctrl+clic abre y Ctrl+Mayús+clic revela.
    Con `link_require_ctrl = false` basta un clic sin arrastre.
  - **Apertura** (`app/model/open_link`, evento
    `TerminalViewEvent::OpenLink`):
    - Las URLs van al navegador.
    - Una ruta va a `[files] editor` (`{path}` `{line}` `{column}`) o a la
      aplicación del sistema.
    - Carpetas, binarios y scripts sin editor se revelan, en el explorador
      del dock si son del proyecto. La tabla `axf_core::executable_kind`
      decide qué es ejecutable.
    - Las plantillas de reglas también aceptan `{line}`/`{column}`.
  - **Modo pistas** (`terminal.select_link`, `ctrl-shift-l`): etiquetas de una
    o dos letras. La letra abre el enlace y Mayús+letra lo copia.
  - **Config y Studio**: `terminal.link_paths` y `terminal.link_require_ctrl`,
    con interruptores en Ajustes › Terminal. Escena `link-hints` en Studio.

- 2026-12-12: plan ampliado con M12 (URLs y rutas clicables), M13
  (ligaduras), M14 (panel Git) y M15 (worktrees por agente).

- 2026-12-12: release 0.8.6: colocaciones virtuales kitty (`U=1`) con
  placeholders Unicode U+10EEEE (imágenes en tmux y TUIs que las usan).

- 2026-12-12: release 0.8.5: imágenes en línea con kitty graphics y Sixel
  (yazi, chafa, icat…), con la ConPTY de microsoft/terminal incluida.

- 2026-12-12: imágenes en línea con kitty graphics (principal) y Sixel
  (respaldo). `axf_core::graphics` separa las secuencias del flujo antes de
  vte (`splitter`, con estado entre lecturas), las decodifica a BGRA
  (`kitty`, `sixel`, `decode`: base64, zlib y PNG) y las ancla al grid con
  celdas de relleno que llevan un hipervínculo interno `axf-img:` y que el
  scroll, el historial, `ED`/`EL` y el texto mueven o borran como cualquier
  celda (`placement`). El frame publica `RowUpdate.images`. Los píxeles viajan
  una vez a la UI (`ImageAdded`) y el almacén los expulsa por memoria cuando
  ya no se ven (`store`, `ImagesEvicted`). kitty: `a=t/T/p/d/q`, `t=d/f/t`,
  `f=24/32/100`, `o=z`, `m=1`, `c`/`r`, recorte, `C=1` y colocaciones
  virtuales (`U=1`) con placeholders Unicode U+10EEEE (`kitty/placeholder`:
  id en el fg, fila/columna/byte alto en diacríticos; el frame los traduce a
  tramos y los quita del texto), sin animación. DA1 anuncia Sixel (`?62;4;22c`), y se responden
  `CSI 16 t` y XTSMGRAPHICS. La celda se envía en píxeles de dispositivo. La
  vista pinta cada tramo recortado (`element/images.rs`) sobre los fondos y
  bajo selección, texto y cursor. La ConPTY del sistema filtra DCS/APC, así
  que se distribuye la de microsoft/terminal 1.25
  (`crates/app/assets/conpty/`, `build.rs` la copia junto al exe; zip y MSI).
  Config: `terminal.inline_images` y `terminal.image_memory_mb`, también
  en Ajustes › Terminal (interruptor «Imágenes» y slider de memoria en pasos
  de 16 MiB; solo afectan a terminales nuevas).

- 2026-12-11: release 0.8.4: cajas y tablas de las TUIs sin hueco entre
  filas.

- 2026-12-11: cajas de TUI sin hueco entre filas. Los caracteres de dibujo
  de cajas (U+2500–U+257F) se pintan como quads (`element/box_glyph.rs`:
  tabla de brazos ligero/pesado/doble, discontinuas y esquinas redondeadas
  con arco), con centro y grosor ajustados al píxel del dispositivo y bordes
  calculados igual que en la celda vecina. Antes salían de la fuente y `│ ║`
  dejaban a veces una línea fina entre filas. Las diagonales siguen en la
  fuente. `element/drawn_glyph.rs` unifica bloques y cajas (texto, fila y
  glifo bajo el cursor).

- 2026-12-09: release 0.8.3: reordenar proyectos y tarjetas de la sidebar
  arrastrando (y con Alt+↑/↓).

- 2026-12-09: reordenar la sidebar. Los proyectos se arrastran entre sí y
  las tarjetas de shell/agente dentro de su proyecto (`sidebar/reorder.rs`:
  `resolve` decide el movimiento y el indicador de inserción; `step` hace lo
  mismo con Alt+↑/↓ en la sidebar). Las terminales tienen un orden de sidebar
  propio (`Workspace::sidebar_order`, `sidebar_tabs_of_project`,
  `move_sidebar_tab`), independiente de los paneles y guardado en la sesión
  (`sidebar_order`, opcional y saneado al restaurar). En el filtro Agentes
  las tarjetas no se arrastran: ahí manda la urgencia.

- 2026-12-09: release 0.8.2: bienvenida rediseñada con logotipo SVG,
  acceso rápido a agentes y scroll sin cortes.

- 2026-12-09: rediseño de la bienvenida (`panes/welcome/`: `hero`,
  `cards`). Ya no se corta: el contenido va en una columna dentro del
  contenedor con scroll (antes una fila estiraba el hijo al alto del panel y
  el scroll nunca veía el desborde); se centra si cabe. Cabecera con el
  logotipo SVG (`app/axfterm-wordmark` + `app/axfterm-cursor` con el mismo
  viewBox, cursor en acento), halo de acento por sombras difuminadas, banda
  de fondo en degradado y pastilla de versión. Nueva sección «Agentes»
  (también en la versión compacta) con una tarjeta por agente lanzable que
  lo abre en ese panel; atajo en el tooltip. Hover con color de marca y halo
  en agentes y perfiles; entrada escalonada (`motion_entrance`). Proyectos y
  atajos comparten fila. Studio: escena `welcome-font-20`.

- 2026-12-09: release 0.8.1: sidebar y panel derecho como tarjetas con el
  radio de los paneles; margen en los estados vacíos.

- 2026-12-09: laterales como tarjetas. La sidebar y el panel derecho son
  tarjetas (`SurfaceExt::side_surface`) con el radio, el borde y el hueco de
  los paneles; sus raíles de iconos van sobre el chrome. Filas y tarjetas de
  los laterales usan `UiMetrics::item_radius()` (= `radius_lg`, el de los
  paneles). `EmptyState` deja margen lateral para no tocar los bordes en
  regiones estrechas.

- 2026-12-08: release 0.8.0: rediseño del chrome (laterales con tono propio
  y raíles de iconos), notificaciones y tarjetas de alto fijo.

- 2026-12-08: rediseño del chrome. Los laterales (sidebar y panel derecho)
  tienen su propio tono (`ui.sidebar`, declarable en temas; por defecto, en
  oscuro un escalón sobre el lienzo y en claro entre chrome y lienzo). La
  barra de título ya no tiene botones de la app. La sidebar abre con su
  toggle y un «buscador» que abre la paleta; plegada queda un raíl con toggle
  y lupa. El panel derecho tiene un raíl de iconos siempre visible: toggle,
  secciones (pulsar la activa cierra el panel) y ajustes al pie (salen de la
  barra de estado). Nueva campana de notificaciones en la barra de estado con
  contador de no leídas y popover con el historial de avisos
  (`notifications.toggle`, sin atajo por defecto). Las tarjetas de shell y de
  agente comparten un alto fijo de tres líneas: identidad y estado; qué pasa
  (mensaje del agente, o «Con actividad»/«En espera»/código de salida);
  perfil · cwd con el tiempo a la derecha. El progreso es una barra fina al
  pie de la tarjeta.

- 2026-12-07: release 0.7.3: Claude Code siempre a pantalla completa y sin
  restos de su TUI al restaurar.

- 2026-12-07: Claude Code siempre a pantalla completa y sin restos al
  restaurar. Claude cae a su modo clásico (crece en la pantalla principal)
  cuando una sesión a pantalla completa muere en sus primeros 10 s, y Axfterm
  la mata con `taskkill` al cerrar la pestaña o salir. Ahora el registro de
  agentes declara variables por agente (`AgentSpec::env`; Claude:
  `CLAUDE_CODE_NO_FLICKER=1`, que ignora ese contador). Van al shell de cada
  pestaña, también a WSL vía `WSLENV`, salvo que el usuario ya las tenga en su
  entorno. La opción es `agents.fullscreen_tui` (Ajustes › Agentes). Al
  guardar el historial con un agente abierto, si no aparece la línea que lo
  lanzó (el modo clásico borra el historial con `CSI 3 J` y reimprime la
  conversación), se descarta todo en vez de solo la última pantalla.

- 2026-12-06: release 0.7.2: tarjeta de agente con alto estable y el eco del
  teclado ya no pone a Claude Code en «Trabajando».

- 2026-12-06: estados de agente más estables. La tarjeta de agente de la
  sidebar reserva siempre su línea de contexto (antes desaparecía al
  trabajar si no había perfil ni cwd y la tarjeta cambiaba de alto). El eco
  de lo que teclea el usuario ya no cuenta como actividad: la terminal anota
  la última entrada (teclado, IME, pegado, ratón, foco) y la salida dentro
  de `ECHO_WINDOW` (500 ms) no alimenta el fallback de actividad, así que
  escribir un prompt en Claude Code no lo pone en «Trabajando».

- 2026-12-06: release 0.7.1: pulido de UI/UX (paleta, sidebar, pestañas,
  estados de agente) y sistema de diseño (escala tipográfica, tokens con
  contraste garantizado), sin funciones nuevas.

- 2026-12-06: pulido de UI/UX tras revisar capturas de Studio (sin funciones
  nuevas). Paleta: sin consulta lista todas las secciones (antes cortaba a 40
  y nunca se veían Agentes, Perfiles ni Temas), la lista sigue a la
  selección, un icono por acción (`actions::icon`, tabla) en lugar del `⌘`
  de macOS, el ratón mueve la selección (una sola fila resaltada) y elegir
  un tema avisa como «Siguiente tema». Sidebar: el cursor de teclado hace
  scroll, proyectos vacíos sin «0» ni chevron («Sin terminales»), el perfil
  por defecto ya no se repite en cada tarjeta, pista en «Shells» vacío y
  tooltips con atajo. Pestañas: ancho mínimo 6u (el estado queda junto al
  nombre), tinte `warning_soft` si piden atención en segundo plano y
  anillo/subrayado solo con el foco real del teclado. Estado: «Terminado»,
  «Error» y «Detenido» con icono. `NextAttention` cae en un agente
  trabajando si no hay alertas; el chip de la barra de estado resume los
  agentes en su tooltip y el tamaño de la rejilla pasa al tooltip del perfil.
  Sistema de diseño: escala tipográfica (`metrics/type_scale.rs`), anchos de
  diálogo (`metrics/overlay.rs`), tokens `divider`, `ghost_*`,
  `warning_soft`, `danger_soft`, `subtle` con contraste ≥ 4,5:1 garantizado,
  `warning` propio en Cobalt2 y encabezados `SectionHeader` en tipo oración.
  Textos: «Activar en Ajustes» en Contenedores/Puertos desactivados, PID/ID,
  «motor», mensajes de config y perfiles orientados al usuario y glosario en
  `docs/plan.md`. Studio: escenas `palette-end`, `dock-containers` y
  `dock-ports`.

- 2026-12-06: release 0.7.0: secciones «Contenedores» y «Puertos» en el
  dock derecho, la ventana recuerda tamaño, posición y maximizado, y el
  cierre solo confirma si la shell ejecuta algo.

- 2026-12-06: la ventana recuerda tamaño, posición y maximizado. Al cerrar
  (botón, Alt+F4 o `app.quit`) se guarda en `session.json` (`window`, campo
  opcional: las sesiones antiguas siguen cargando) el tamaño restaurado, si
  estaba maximizada y el uuid del monitor. Al abrir se busca ese monitor (si
  no está, el que contiene el centro; si no, el principal) y
  `axf_workspace::fit_rect` encoge y desplaza la ventana lo justo para que
  quede entera dentro del área visible (sin barra de tareas), barra superior
  incluida. Maximizada reabre maximizada con su tamaño restaurado ajustado.
  Studio sigue abriendo a 1440×900 fijo.
- 2026-12-05: sección «Puertos» en el dock derecho (M10). Crate nuevo
  `axf_ports` (sin GPUI): `list` (Windows: `GetExtendedTcpTable` con
  `TCP_TABLE_OWNER_PID_LISTENER` para IPv4 e IPv6; resto de plataformas,
  `Unsupported` de momento), `group` (une IPv4/IPv6 por `(pid, puerto)`),
  `PortEntry::url` (`0.0.0.0`, `::` y loopback → `localhost`), `ownership`
  (sube por los padres hasta la shell de una pestaña), tablas `system`
  (procesos del sistema ocultos en «todos» salvo `show_system`; relés
  `wslrelay`, Docker y Podman, que no se cierran) y `kill_tree`
  (`taskkill /PID n /T /F` sin ventana; rechaza los pids 0/1/4 y el propio).
  En la app, `apply_scan` rellena un `ProcessDirectory` (nombre, padre y cwd
  de cada proceso + shells de las pestañas); un puerto es del proyecto por
  ascendencia o, si no, por cwd bajo su raíz (`ownership::owner_of_path` de
  `axf_containers`). `PortsView` sondea solo con la sección a la vista
  (`refresh_ms`, espera creciente si falla). Acciones: abrir en el navegador
  (Enter / doble clic), abrir con https, copiar URL (Ctrl+C) o PID, ir a la
  terminal (Ctrl+T) y cerrar el proceso (Supr, con confirmación en la
  sección). `[ports]` (`enabled`, `refresh_ms`, `show_system`), sección en
  Ajustes y `ports.focus` (`Ctrl+Alt+Shift+P`). Limitaciones: solo TCP en
  escucha (UDP no); los servidores dentro de WSL aparecen como `wslrelay.exe`
  sin proyecto y no se cierran desde aquí; el nombre del proceso llega con el
  siguiente escaneo de procesos (hasta entonces, `pid N`).

- 2026-12-04: sección «Contenedores» en el dock derecho (M9). Crate nuevo
  `axf_containers` (sin GPUI): `Engine` (local o `wsl.exe -d <distro> --`),
  `cli` (sin ventana, con timeout; `classify` distingue CLI ausente, daemon
  parado, timeout y fallos), `inspect` (`ps -a -q` + un `inspect` en JSON,
  Docker y Podman), `ownership` (rutas `C:\`, `/mnt/c`,
  `/run/desktop/mnt/host/c` y `\\wsl$` comparables; precedencia asignación
  guardada > `working_dir` de Compose > bind mount, gana la raíz más
  profunda), `correlate` (el CLI que crea contenedores visto bajo la shell de
  una pestaña: por `--name` o por la hora de creación) y `tree` (stacks de
  Compose plegables → servicios; sueltos después). En la app,
  `ContainersView` sondea solo con la sección a la vista (`refresh_ms`) y,
  con Docker caído, muestra el motivo, Reintentar y espera de 3 a 60 s.
  `apply_scan` alimenta `ContainerCliTracker`; las asignaciones y los stacks
  plegados se guardan en `DockState`. Acciones: logs, shell (`bash` si
  existe, si no `sh`), inspect y Compose up/down en pestañas; start/stop/
  restart/pause/rm en segundo plano con aviso; abrir puertos; copiar id;
  «Asignar a este proyecto». Eliminar y Compose down se confirman en la
  propia sección. `[containers]` (`enabled`, `cli`, `refresh_ms`,
  `show_stopped`, `logs_tail`) y sección en Ajustes; `containers.focus`
  (`Ctrl+Alt+Shift+C`). Limitaciones: en WSL los procesos Linux no se ven
  (solo Compose y montajes), y un `docker run -d` más breve que el escaneo
  puede escaparse (queda «Asignar a este proyecto»).

- 2026-12-04: el cierre solo pide confirmación si la shell ejecuta algo. Antes
  bastaba con que la shell siguiera viva, así que cerrar una pwsh ociosa abría
  el diálogo. Ahora cada escaneo de procesos (`apply_scan`, independiente de
  que la detección de agentes esté activa) marca en `busy_tabs` las pestañas
  cuya shell tiene hijos (`ProcessTree::has_children`, que ignora
  `conhost`/`openconsole`), y `active_terminals` solo cuenta esas o las que
  tienen un agente en marcha. Limitaciones: el dato es del último escaneo, y
  en WSL los procesos Linux no se ven (solo avisa con agente detectado).

- 2026-12-04: release 0.6.0: restaurar terminales y reanudar agentes al
  reabrir, y glifos encajados en la rejilla.

- 2026-12-04: glifos encajados en la rejilla. Con Claude Code la fila del
  spinner saltaba en horizontal y las filas con `⎿` se desplazaban: la fila se
  pintaba con `ShapedLine::paint`, que coloca cada glifo según el advance del
  shaper (los de fallback, como `✻`, no miden `cell_width`) y toma la baseline
  del máximo de todas las fuentes de la línea. Ahora `element/row_glyphs.rs`
  (`GridRow`) usa `layout_line` y pinta cada glifo con `paint_glyph` en el
  borde de su celda (mapa byte→columna de `row_text_runs`) sobre la baseline
  fija de la fuente primaria (`Metrics::baseline`); subrayado y tachado por
  tramos de columnas. El preedit del IME sigue con `ShapedLine`.

- 2026-12-03: restaurar terminales al reabrir. Al salir (`model/quit.rs`) la
  ventana no se cierra en el acto: se pide la instantánea de cada terminal,
  se limpia (`history/cleanup.rs`) y se guarda en `history/` antes de
  `save_now` y `cx.quit()`, con un tope de 2 s. Limpieza: sin agente, la fila
  del prompt sale del historial y lo escrito tras él (sin las predicciones
  atenuadas) se guarda como texto pendiente; con agente, el historial se
  corta en la línea que lo lanzó y el texto pendiente sale de la fila de
  entrada de su TUI (`input_markers` en la tabla de agentes). La sesión del
  agente se resuelve por OSC 7501, por sus ficheros locales
  (`axf_agents::session_files`: `~/.claude/projects`, `~/.codex/sessions`,
  también en WSL) o por su argv; el escáner lee ahora argv, cwd y hora de
  arranque de cada proceso. Al reabrir, la pestaña carga su historial en
  segundo plano (`TerminalSlot::Loading`), arranca en el cwd del agente y
  ejecuta los pasos `LaunchStep` (reanudar agente, escribir el texto sin
  Enter). Opciones nuevas: `terminal.restore_history`,
  `agents.resume_on_restore` y `resume_session_args` en agentes propios.

- 2026-12-03: release 0.5.0. Ya se había empaquetado e instalado un 0.4.0
  (sin explorador ni confirmación al cerrar) y la release con esas dos
  funciones salió por error con la misma versión; el MSI no actualiza sobre
  una versión igual, así que pasa a 0.5.0.

- 2026-12-03: confirmación al cerrar. Cerrar una pestaña, un panel o quitar
  un proyecto con terminales en ejecución abre un diálogo (`close_dialog.rs`)
  que lista las terminales afectadas y el agente detectado en cada una con su
  estado; Enter cierra y Esc cancela. Las vistas piden el cierre con
  `AppModel::request_close(CloseTarget)` (`model/close.rs`): sin nada vivo
  (pestaña restaurada sin arrancar o proceso terminado) cierra en el acto; si
  no, emite `ModelEvent::ConfirmClose` y `WorkspaceView` abre el diálogo.
- 2026-12-03: dock derecho con explorador de archivos. Panel derecho
  (`right_dock.rs`) solo abierto o cerrado, con el toggle en la barra de
  título alineado con su borde izquierdo y una fila de secciones arriba.
  Crate nuevo `axf_files` (sin GPUI): listado local con `ignore` y WSL con
  `find -printf` (fallback `ls`), patrones `*`/`?`, reglas de apertura
  (tabla `BUILTIN`: Docker, Compose, npm, cargo, go, dotnet, make, just, pip,
  PowerShell, sh, Python, Node, batch), plantillas `{path} {rel} {dir} {name}
  {stem} {root} {tag}` citadas para la shell destino, y watcher con debounce.
  Los helpers WSL de `wsl_dialog/fs.rs` se movieron ahí. Explorador
  (`explorer/`): árbol perezoso en `uniform_list`, iconos por tipo (Lucide,
  ISC), navegación con teclado (↑↓ ←→ Enter, `Shift+F10`/Menú, `Ctrl+Enter`
  inserta la ruta, `Ctrl+C`/`Ctrl+Shift+C` copian), menú contextual con las
  acciones de la regla, abrir con la app del sistema y mostrar en el
  Explorador. Arrastrar a una terminal reutiliza `ExternalPaths`. Acciones
  `dock.toggle` (`Ctrl+Alt+B`), `explorer.focus` (`Ctrl+Alt+Shift+E`; no
  `Ctrl+Alt+E`, que es AltGr+E = € en ES), `explorer.refresh` y
  `explorer.reveal`. Config `[files]` (`show_hidden`, `respect_gitignore`,
  `builtin_rules`, `exclude`, `[[files.rules]]` con `[[files.rules.actions]]`)
  con validación, plantilla y escritura `toml_edit`; sección «Archivos» en
  Ajustes. `DockState` persiste en la sesión. De paso, `apply_agents` ya
  escribe `show_quota` y el `command` de los agentes de usuario.

- 2026-12-03: la reescritura sustituye a la Axfterm original: `axf-term/` pasa
  a la raíz del repo y el original queda en la rama `legacy` y los tags `v0.x`.

- 2026-12-03: empaquetado 0.4.0. `crates/app/build.rs` embebe
  `assets/axfterm.ico` y los metadatos con `winresource`;
  `scripts/package.ps1` genera zip portable, MSI per-user (WiX 5,
  `installer/Axfterm.wxs`) y `SHA256SUMS.txt` en `dist/`, tras verificar el
  icono con `scripts/verify-exe-icon.ps1`. El MSI comparte `UpgradeCode` con la
  Axfterm original y la sustituye. Ver `docs/release.md`.

- 2026-12-03: tarjetas de la sidebar más ricas. Las shells pasan a tarjeta de
  dos líneas (`sidebar/shell_card.rs`): perfil · cwd relativo y la actividad
  («ahora», «hace 3 min») o el estado de salida («Terminado», «Salió con
  código 1» en rojo, «No arrancó»). Los agentes suman una línea de contexto con
  perfil · cwd · última actividad (sin el «hace» mientras trabajan). El perfil
  se omite si coincide con el título. Marco común en `sidebar/card.rs`, textos
  puros con tests en `sidebar/detail.rs`; la sidebar se repinta cada 10 s para
  que el tiempo relativo avance.

- 2026-12-03: renombrar terminales. Acciones `tab.rename` («Renombrar
  terminal…», `Ctrl+Shift+N`) y `tab.reset_title` (sin atajo), en paleta y
  `[keymap]`. Diálogo `rename_dialog.rs` con el título seleccionado: Enter
  guarda, Esc cancela, vacío o «Restaurar» vuelve al nombre del perfil. Se abre
  también con doble clic en la pestaña o en su fila de la sidebar y desde el
  menú contextual de la pestaña (Renombrar…, Restaurar nombre, Cerrar). El
  nombre manual se persiste en sesión y el título del shell (OSC 0/2) no lo
  pisa.

- 2026-12-03: Tira de pestañas con overflow. Flechas ‹ › a los lados cuando
  no caben (desactivadas en cada extremo) y la pestaña activa se revela al
  cambiar. Al arrastrar, una barra de inserción única flota entre pestañas
  (mitad izquierda/derecha del chip, también en huecos y al final) y el
  soltado cae justo ahí, compensando que `move_tab` quite antes de insertar.
  Mantener el puntero en un borde o sobre una flecha desplaza la tira de
  forma continua. Geometría pura y testeada en `panes/tab_geometry.rs`;
  vista en `panes/tab_scroll.rs`.

- 2026-12-03: el diálogo «Añadir proyecto WSL» pasa a ser un navegador de
  carpetas (`wsl_dialog/`): arranca en el home de la distro, lista subcarpetas
  con `find -printf` (fallback `ls`) en segundo plano y con caché, filtra
  mientras se escribe (prefijo antes que subcadena, ocultas solo con `.`), y
  tiene migas clicables. ↑/↓ eligen, Tab/Enter con filtro entran, Alt+↑ o
  Shift+Tab suben, Enter añade la carpeta y Ctrl+Enter lo escrito. La ruta se
  valida con `realpath -e` + `test -d` y se guarda canónica.

- 2026-12-03: Gemini deja de ofrecerse para abrir (`AgentSpec::launchable`;
  se sigue detectando) y Codex pasa a `Ctrl+Alt+Shift+5`. Antigravity usa su
  marca real (LobeHub Icons, MIT) en vez del cohete de Tabler.

- 2026-12-03: M7 lanzar agentes. `AppModel::launch_agent` abre una pestaña
  en el proyecto actual con el shell del perfil y escribe el comando del agente
  cuando el shell pinta su prompt (primera salida + 150 ms de silencio, tope
  4 s); al salir del agente se vuelve al shell. Accesos: `Ctrl+Alt+Shift+1…6`
  (OpenCode, Copilot, Claude Code, Antigravity, Gemini, Codex), paleta,
  sección «Agentes» del menú `+` del panel y botones al pie de la sidebar
  (`LaunchButton` de `axf_ui`) con anillo de cuota. Config:
  `[profiles.agent_commands]`, `[[agents.custom]] command` y
  `[agents] show_quota`. Cuota local de Codex en `axf_agents::quota`.

- 2026-12-03: El buscador de los selectores de fuente de Ajustes filtra. La
  lista era un `Vec<SharedString>`, cuyo `perform_search` en gpui-component no
  hace nada; ahora es un `SearchableVec` (filtro sin distinguir mayúsculas).

- 2026-12-03: Menos ruido de agentes. Se quitan los chips de resumen de la
  cabecera de la sidebar y la píldora de alertas de la barra de título: el
  estado sigue en las tarjetas y en el grupo de agentes de la barra de estado
  (que salta con `NextAttention`). El engranaje de ajustes pasa de la barra de
  título al primer elemento de la barra de estado; la derecha de la barra de
  título queda solo con los controles de ventana.

- 2026-12-03: Barra de título en tres zonas. Izquierda, con el ancho de la
  sidebar: semáforos de macOS o botones de Linux a la izquierda (según
  `button_layout`), logo y «Axfterm»; pegados al borde de la sidebar, la lupa
  que abre la paleta y el toggle de la sidebar. Centro: `{proyecto} / {terminal}` arrastrable.
  Derecha: alertas, ajustes y controles de ventana. Se quita la búsqueda de la
  sidebar (lupa, campo, `/` y `sidebar.filter`/`Ctrl+Shift+F`): la paleta ya
  busca terminales.

- 2026-12-03: Sidebar: `IconButton` detiene la propagación del clic, así que
  «+» (nueva terminal) ya no pliega el proyecto y cerrar/quitar no activa la
  fila. Un solo acceso de añadir proyecto en la cabecera: icono de carpeta que
  abre directamente una carpeta local y, pegado, un chevron estrecho con hover
  propio que despliega «Carpeta local…» y, en Windows, «Carpeta de WSL…»; se
  elimina el pie.
  Búsqueda y añadir pasan a tamaño `Sm`.

- 2026-12-03: Elementos de bloque (U+2580–U+259F) pintados como quads en
  `term_view/element/block_glyph.rs` en vez de por la fuente: los logos de
  opencode y Claude Code ya no muestran líneas verticales entre celdas
  (antialiasing en x fraccionaria). Incluye sombras `░▒▓` con alfa y el bloque
  invertido bajo el cursor.

- 2026-12-03: Panel de ajustes (`Ctrl+,`, engranaje en la barra de título):
  Apariencia, Terminal, Perfiles, Atajos y Agentes, con vista previa en vivo,
  guardado con `Ctrl+S` que conserva comentarios (`write_config_checked` en
  segundo plano) y banda de conflicto ante cambios externos. `config.open`
  queda sin atajo por defecto. Componente `SliderField`, `fonts::families` y
  rangos compartidos en `axf_config::ranges`. Escenas `settings*` en Studio.
  `check.ps1` verde.

- 2026-12-03: Fix de Enter en la paleta de comandos: `Keymap::install` hacía
  `clear_key_bindings` y borraba los atajos de `gpui-kit` (Enter, Backspace,
  flechas de los campos de texto). Ahora se capturan en la primera instalación
  y se reponen antes de los atajos de la app. `check.ps1` verde.

- 2026-12-03: Rediseño visual «capas con profundidad» (fases 0–5 del plan).
  Tokens de capa derivados del tema (`chrome`, `accent_soft`, `shadow`…),
  métricas de elevación y movimiento, paneles como tarjetas, tira de pestañas
  en píldora, titlebar con buscador, paleta con secciones y resaltado, sidebar
  con resumen de agentes, búsqueda y tarjetas ricas, barra de estado,
  bienvenida en paneles vacíos, cursor con parpadeo/hueco y scrollbar overlay
  arrastrable. Studio mínimo (`scripts/studio.ps1`) con capturas de 10
  escenas. `check.ps1` verde y build release OK.

- 2026-12-03: Fix del panic «this method can only be called during paint» al
  ejecutar opencode: el cursor de ratón de `OSC 22` se guarda en
  `RenderState` y se aplica en `paint` sobre el hitbox del grid. Fix de los
  overlays (paleta, diálogo WSL): el fondo ocluye el ratón y cierra con clic
  fuera, y la terminal ignora teclas y texto si no tiene el foco.

- 2026-12-02: M0–M6 implementados en código. `scripts/check.ps1` verde
  (fmt, clippy `-D warnings`, 366 tests). Verificado a mano: ventana con barra
  de título propia, sidebar con filtro, arranque que abre las carpetas de la
  línea de comandos o una terminal nueva, y pwsh funcionando en un panel.
  Pendiente de verificar a mano: splits y drag & drop, paleta, diálogo WSL,
  hot reload de tema, restaurar sesión y el spike de agentes con los CLIs
  reales (claude, opencode, copilot, gemini, codex, agy).
- 2026-12-02: M0 iniciado — workspace, toolchain, scripts y crates portados
  (aplanados desde Axfterm).
