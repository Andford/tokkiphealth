# Tokkip Healthy PC, la nueva: plan

Tokkip Healthy PC se reescribe de cero, 100% nuestra: Tauri 2 (Rust para el
sistema, Preact + TypeScript para la interfaz) y el diseño de Tokkip PC
(Material 3 Expressive, claro u oscuro, Tokkip vivo). Vive en
Andford/tokkiphealth. La versión basada en Kudu (Andford/tokkiphealthypc) sigue
siendo la que se instala hasta que esta haga todo lo que aquella hace.

## Principios

1. **Primero mirar, luego tocar.** Toda herramienta que borra o cambia algo
   trabaja en tres pasos: *revisar* (qué encontró, cuánto pesa, por qué),
   *elegir* (tú marcas) y *aplicar*. Nada se borra al revisar.
2. **Todo se puede deshacer, o se avisa que no.** Lo que se borra va a la
   papelera o a la carpeta de recuperación; el registro se respalda antes de
   tocarlo; los cambios de sistema crean un punto de restauración cuando
   Windows lo permite. Lo que no tiene vuelta atrás (destructor de archivos)
   lo dice antes, con claridad.
3. **Nada sale de la PC.** Sin nube, sin telemetría. Red solo para lo que tú
   pides: buscar actualizaciones de programas y controladores, y las de la
   propia app (releases de este repo).
4. **Archivos en uso se respetan.** Lo que está abierto se salta y se cuenta,
   no se fuerza.
5. **Tokkip dice cómo se siente tu PC** y por qué, y te lleva al siguiente
   paso. Celebra cuando liberas espacio.
6. **Español (de tú) e inglés.**

## Arquitectura

- `src-tauri/` — Rust. Un módulo por herramienta en `src/tools/`, cada uno con
  sus pruebas. Lo de Windows (registro, servicios, WMI, Defender, firewall,
  punto de restauración) detrás de `platform/`, para poder probar la lógica
  en Linux.
- `src/` — Preact + TypeScript. `core/theme.ts`, `core/tokens.css`, los
  íconos Material Symbols y el motor de Tokkip (`tokkip/`) vienen de Tokkip PC
  (`scripts/sync-tokkip.mjs` los vuelve a copiar).
- Las reglas de limpieza son nuestras: JSON en `rules/`, con rutas, patrones,
  antigüedad mínima y si piden permisos de administrador.
- Crates principales: `windows` (Win32), `winreg`, `sysinfo`, `wmi`,
  `walkdir`/`jwalk`, `trash`, `yara-x` (YARA en Rust puro), `serde`.

## De dónde sale cada herramienta

Kudu (MIT, Advent Development) es la referencia de *qué* hace cada
herramienta y de los cuidados que necesita en Windows: antes de escribir una,
se lee la suya, sus listas y sus pruebas, y se rehace en Rust con nuestra
interfaz. Lo que se toma de Kudu se dice en el archivo y en
THIRD-PARTY-NOTICES.md. De Kudu no se toma nada de su nube.

## Las herramientas, por fases

Cada fase termina con una versión instalable.

### Fase 1 — Base y limpieza (0.5)
- [x] Base: ventana, barra lateral por secciones, tema claro/oscuro con color
      semilla, Tokkip, español e inglés, CI con instalador.
- [x] Inicio: la salud de tu PC con Tokkip (espacio libre, última limpieza,
      última revisión de malware) y qué hacer.
- [x] Limpiador del sistema: temporales de Windows y del usuario, miniaturas,
      volcados de errores, informes de errores, registros viejos, papelera.
- [x] Navegadores: caché de Chrome, Edge, Brave, Opera, Vivaldi y Firefox.
- [x] Apps y juegos: cachés de Discord, Spotify, Teams, Steam, launchers…

### Fase 2 — Almacenamiento (0.6)
- [x] Análisis de disco (mapa de carpetas), espacio por app.
- [x] Archivos grandes, duplicados (por tamaño y luego hash), carpetas vacías.
- [x] Revisión de Descargas (lo viejo y lo repetido).
- [x] Historial de almacenamiento (cómo cambia tu espacio con el tiempo).
- [x] Destructor de archivos (sobrescritura; avisa que no se recupera).

### Fase 3 — Software (0.7)
- [x] Programas de inicio (registro, carpeta Inicio, tareas programadas).
- [x] Desinstalador (con el desinstalador de cada programa).
- [x] Búsqueda de restos después de desinstalar (carpetas y claves que quedan).
- [x] Quitar bloatware (apps preinstaladas de Windows, con lista curada).
- [x] Actualizaciones de programas (winget).
- [x] Actualizaciones de controladores (Windows Update, con prioridad y punto de restauración).
- [x] Menú contextual: entradas viejas o rotas (apagar y prender como Windows; quitar las rotas con respaldo).

### Fase 4 — Rendimiento (0.8)
- [x] Monitor: CPU, memoria, disco, red, temperaturas, procesos.
- [x] Servicios de Windows con recomendaciones seguras, a la medida de lo que tiene tu PC.
- [x] Modo juego (pausa lo que estorba mientras juegas).
- [x] Red: caché DNS, reinicio de la pila de red.

### Fase 5 — Protección (0.9)
- [x] Antivirus con Windows Defender: estado, escaneo rápido, definiciones y lo que encontró.
- [x] Heurísticas propias y reglas YARA (Revisión de Tokkip: `rules/yara/tokkip.yar` con boreal, cuarentena que se regresa, archivo hosts).
- [x] Privacidad: rastros (recientes, historial de ejecución), telemetría de
      Windows con interruptores explicados, con nivel y qué pierdes.
- [x] Firewall: perfiles apagados y reglas de programas que ya no están.
- [x] Endurecimiento del sistema (opciones de seguridad recomendadas).

### Fase 6 — Mantenimiento y paridad (1.0)
- [x] Registro: entradas huérfanas (accesos, desinstalación, inicio), con respaldo y restauración.
- [x] Reparación de Windows (SFC, DISM) y mantenimiento de disco (TRIM,
      desfragmentación en discos duros, CHKDSK programado).
- [x] Puntos de restauración y actividad (qué se hizo y cuándo).
- [x] Limpieza semanal (Programador de tareas de Windows).
- [x] Aviso a Tokkip PC (`%APPDATA%\Tokkip\shared\healthy-pc.json`).
- [x] Pasar los ajustes de la versión anterior y reemplazarla (un botón en Inicio y Ajustes: trae tema, idioma, limpieza programada, modo juego y lo liberado; desinstala la anterior, su tarea y su entrada de inicio).

### Fase 7 — Para las PCs de los clientes (1.1)
- [x] Optimizar: revisa programas de inicio, plan de energía, efectos visuales,
      servicios seguros, limpieza y disco; tú eliges, y todo (menos la limpieza)
      se deshace con un botón (`src/core/optimize.ts`, `tools/optimize.rs`).
- [x] Modo técnico (Preferencias o Ctrl+Shift+T): mantenimiento paso a paso,
      foto antes y después, notas y reporte HTML en Documentos\Tokkip para
      imprimir o guardar como PDF. La sesión se guarda si se reabre como
      administrador.
- [x] Entregar a la clienta: Tokkip se presenta la próxima vez que prenda la
      PC (RunOnce): qué hace, la limpieza semanal y si abre al prender.
      "Mantenimiento: LoperStack", discreto.
- [x] Animaciones: entradas escalonadas con resorte, tarjetas que se levantan,
      pasos con su estado animado; respeta "reducir movimiento" de Windows.

### Fase 8 — Windows al día (1.2)
- [x] Hasta cuándo recibe seguridad este Windows (`src/core/winver.ts`, con las
      fechas de Microsoft revisadas en diciembre de 2026): aviso en Inicio y en
      el modo técnico, y una línea en el reporte. Windows 11 24H2 Home/Pro ya
      no recibe; Windows 10 solo con ESU hasta el 12 de octubre de 2027.
- [x] Paso "Windows Update" en el modo técnico: instala las actualizaciones
      de Windows (no drivers), donde Microsoft manda sus mejoras de velocidad
      (`tools/winupdate.rs`, por el mismo agente que los drivers).
- [ ] Revisar en una PC real si "Alto rendimiento" y los efectos ligeros
      siguen ayudando en 26H2 (Low Latency Profile, menos RAM).
- Cada 3 meses: revisar la tabla de winver.ts, la lista de programas pesados
  de optimize.ts y las reglas de limpieza.

### Fase 9 — Temperaturas (1.3)
- [x] Rendimiento muestra las temperaturas que Windows da sin un controlador
      nuestro (`tools/temps.rs`): discos (SMART, como administrador), tarjetas
      de video (lo que el driver le dice a Windows, como el Administrador de
      tareas) y la zona térmica ACPI como aproximación del procesador.
- [x] Inicio avisa solo cuando algo está caliente; el reporte del modo técnico
      trae las temperaturas del antes y después.
- La temperatura real del procesador pide un controlador del kernel: no se
  instala en PCs de clientes.


### Fase 10 — Mantenimiento a distancia (1.4)
- [x] Con el permiso del cliente, la PC se reporta cada 30 minutos (tarea
      programada `--reportar`, `tools/monitor.rs`) al panel de LoperStack
      (`server/`, PHP + SQLite en el hosting): salud, espacio, antivirus,
      temperaturas, Windows y sus actualizaciones pendientes (una vez al día).
      Nunca archivos ni lo que la persona hace.
- [x] Se inscribe desde el modo técnico con el código del cliente; el token de
      la PC va al Administrador de credenciales de Windows.
- [x] La bienvenida le dice al cliente qué se comparte y lo deja decir que no;
      en Preferencias lo puede apagar cuando quiera.
- [x] Panel: semáforo por PC, historial de 30 días, alertas, los reportes de
      mantenimiento; correo cuando algo se pone rojo y cuando una PC lleva 2 días
      sin reportarse (cron cada 15 min). El soporte de Windows se calcula en el
      servidor, con la misma tabla que `winver.ts`: cambia las dos juntas.
- [ ] Siguiente: acciones a distancia (limpiar, actualizar) solo si el cliente
      las acepta; un VPS cuando haya muchas PCs.

### Fase 11 — Se actualiza sola (1.5)
- [x] Cada versión nueva (tauri.conf.json) se publica en GitHub como `pc-v<versión>` desde el CI.
- [x] La app pregunta a GitHub una vez al día (si lo dejas prendido), avisa en Inicio con lo que trae,
      descarga el instalador, revisa su tamaño y su SHA-256, lo instala en silencio y se vuelve a abrir
      (`src-tauri/src/updater.rs`, el mismo módulo que Tokkip PC y Tokkip Notas).
