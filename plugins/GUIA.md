# Tu primer plugin de Guesthouse

En **Plugins**, pulsa **Show Options** para abrir los ajustes de un complemento. Al abrir otro se pliega el anterior. Las confirmaciones de permisos y dispositivos siguen visibles.

Necesitas la versión de Linux de este fork y una máquina virtual ya creada. Para el ejemplo basta con Python 3 en Linux.

## Instalar un ZIP

1. Selecciona tu máquina y abre **Plugins → Choose ZIP**.
2. Revisa el nombre, los permisos y los programas que se instalarán. Si confías en el paquete, pulsa **Install and Turn On**.
3. Busca el plugin en esa misma pestaña. Sus ajustes aparecen debajo de su nombre. **Log** abre el registro y **Turn Off** lo desactiva para esa máquina.

La parte de Linux puede empezar con la máquina en marcha. Si el plugin trae archivos para Windows, Guesthouse los instalará al siguiente arranque completo de la máquina mediante el agente de Windows. Revisa los avisos de arranque y del propio plugin. Tú decides cuándo reiniciar y qué solicitudes adicionales aceptar.

Si aparecen posibles archivos de controlador de Windows, comprueba el proveedor y la firma antes de aceptar. El aviso se basa en las extensiones de los archivos declarados. Un instalador también puede contener controladores. Quitar el plugin puede dejar cambios de ese instalador en Windows.

## Complementos de trabajo

- **Startup Apps for Windows** necesita App Windows y una sesión de Windows iniciada. Abre **Choose Windows apps**, selecciona hasta 16 programas y acepta. Usa **Open selected apps now** para probar. Activa **Open selected apps at Windows sign-in** para abrirlos al iniciar sesión. La lista se comparte entre las cuentas de esa máquina. Usa **Clear selection** para borrarla antes de quitar el plugin. Reconectar el plugin a una sesión iniciada puede volver a abrir la selección.
- **PC Workspace for Windows** reúne los ajustes de recursos, la revisión de dispositivos y el préstamo manual de USB. **Balanced** usa núcleos físicos distintos cuando hay capacidad y adapta la afinidad ante presión en Linux. Añade los ejecutables de tus juegos de Windows separados por comas. Los alias de pantalla y GPU se muestran en Guesthouse. Conserva en Linux el teclado, el ratón y los dispositivos de seguimiento. Desmonta los discos antes de prestarlos y devuélvelos al terminar.

## Dynamic RAM Handler

La variante experimental de **PC Workspace** permite que Linux recupere páginas que Windows deja libres. El paquete normal conserva sus permisos. Para crear la variante desde la raíz del proyecto ejecuta `python3 -B plugins/Windows/pack-memory.py shared-cpu-memory.zip`.

> **Para trabajo ligero recomendamos al menos 16 GiB de RAM física en todo el equipo.** Los juegos pueden necesitar más. Con solo 8 GiB en el equipo, el margen de Linux y de la GPU impide iniciar Windows de forma segura. El controlador detiene el arranque incluso si hay espacio de intercambio.

1. Instala Windows normalmente. Una vez instalado, agrega el ZIP, revisa el permiso `adjust-memory` y activa **Dynamic RAM Handler (cold start)**. Viene apagado. La RAM de Hardware queda guardada para el modo manual.
2. En **Automatic**, el arranque solicita la mitad de la RAM física, entre 4 y 16 GiB. También puedes solicitar 8 o 16 GiB. La memoria libre de Linux y los límites del equipo pueden reducir el arranque.
3. El máximo automático es el menor entre la capacidad del equipo y 48 GiB. También puedes elegir 32 GiB, 48 GiB o **Host budget**. Apaga Windows por completo y vuelve a iniciarlo. En el arranque con crecimiento, el firmware de la VM omite la hibernación S4. El máximo es espacio para crecer y las aplicaciones ven la memoria que Windows haya aceptado.

Con **Host budget**, el espacio de crecimiento sigue la RAM que detecta Linux, redondeada hacia arriba a GiB enteros. El controlador recalcula cuánto puede prestar con la memoria disponible en cada momento. Descuenta el margen para el escritorio y la GPU, las solicitudes pendientes y los bloques aceptados que Windows todavía no ha usado. Una máquina con más RAM puede arrancar con menos memoria si Linux está ocupado.

Si una aplicación comprueba la RAM antes de abrir, espera a que Windows termine de iniciar y pulsa **Prepare up to 8 GiB more for launch**. El controlador pide bloques de 1 GiB y comprueba la respuesta antes de continuar. Puede detenerse antes si falta margen. Normalmente deja 90 segundos tras el último bloque para abrir el programa. La cifra de memoria instalada del firmware puede seguir mostrando la del arranque. La memoria física visible en Windows puede cambiar y la memoria comprometida también incluye el archivo de paginación.

Ejemplo con 16 GiB en todo el equipo, 4 GiB de margen conjunto para Linux y la GPU y ninguna solicitud de otra máquina.

| Disponible en Linux | Arranque de Windows |
|---|---|
| 12 GiB | 8 GiB |
| 10 GiB | 6 GiB |
| 8 GiB | 4 GiB |
| Menos de 8 GiB | El arranque espera a que liberes memoria y vuelvas a intentarlo |

Después del arranque puede bajar de 8 GiB si Windows tiene suficiente memoria libre. Antes de cada recorte se comprueba la paginación y la memoria comprometida. El mínimo de 4 GiB es una protección. No se intenta llegar a él a toda costa. Si hay varias máquinas con el permiso en la misma sesión, se descuentan los préstamos pendientes y se reparte el margen entre las que piden RAM. Cada una conserva el control de su propia memoria.

Si un juego de la lista está en primer plano, **Balanced** deja que Linux reparta el trabajo cuando las CPU virtuales no caben en núcleos físicos distintos del grupo con más caché. Durante la carga se da prioridad al juego. Con la memoria estable se pueden recuperar bloques de 256 MiB cada 30 segundos. También se vigilan la recuperación directa de páginas y la actividad de intercambio de Linux.

El estado muestra el presupuesto que confirmó el controlador y el máximo efectivo. Windows puede conservar el mismo total visible mientras devuelve páginas a Linux. Si el controlador rechaza añadir memoria nueva, el máximo se limita al tamaño confirmado. **Full ceiling** permite arrancar con más RAM en esos equipos, pero Windows podría usarla toda al iniciar. Comprueba primero que quepa.

Para revertirlo desactiva el interruptor. Guesthouse pide recuperar la cantidad confirmada a medida que Linux tiene espacio. Apaga e inicia Windows con la opción desactivada para recuperar el arranque habitual. La red y las carpetas conservan sus propios permisos.

## Integración con Plasma

Abre **Plasma Desktop Integration for Windows → Show Options** con App Windows habilitado. Incluye las ventanas Wayland y las siguientes funciones opcionales.

- **Capture hidden cursor on click (Wayland)** funciona en **Show Screen**. Cuando el juego oculte el puntero, haz clic dentro de la imagen con la ventana activa. El visor solicita la captura a Wayland y la suelta al cambiar de ventana, al reaparecer el cursor o al desactivar la opción. **Ctrl+Alt+M** permite capturarlo o soltarlo manualmente. Esta opción no afecta a las ventanas individuales ni a X11.
- **Show pinned apps only while signed in** oculta al cerrar sesión los accesos anclados de esa máquina y los repone al iniciar sesión cuando estén disponibles. Requiere Plasma 6 y `qdbus6`. Para dejarlos fijos, espera a que reaparezcan y desactiva la opción antes de quitar el complemento.
- **Share Plasma appearance with Windows** sincroniza el modo claro u oscuro y el acento. Desactívalo con la sesión iniciada para recuperar los valores anteriores. **Use the Plasma cursor** se controla por separado.
- **Open files from Dolphin in Windows** ofrece aplicaciones compatibles al hacer clic derecho. Dolphin conserva tu elección de programa. Mientras Windows está apagado se usa el programa disponible de Linux. Dentro del recurso compartido se edita el original. Fuera de él se pide permiso para enviar una copia temporal. Usa **Guardar como** para conservar los cambios.
- **Manage shared folders** empareja las carpetas configuradas de cada sistema por función, aunque tengan distintos nombres. Una sola confirmación permite a Windows leer, modificar y borrar archivos en las subcarpetas compartidas que elijas. Para compartir archivos existentes, elige expresamente una única carpeta completa. Deja el plugin activo al apagar y volver a iniciar Windows. El mismo control permite cancelar o desvincular. Antes de desinstalar, desvincula con la sesión abierta y deja el plugin activo hasta el apagado. Se conservan los documentos.
- **Windows apps in Plasma System Monitor** agrupa las ventanas por proceso en una página de Windows. Si el monitor estaba abierto, vuelve a abrirlo. El cierre normal permite guardar. El forzado puede perder cambios en todas las ventanas del proceso.
- **Ctrl+Meta+Esc ends the selected app** sustituye temporalmente la función habitual de KWin. Fuerza el cierre del programa marcado en Linux o dentro de Windows. Protege el visor y la máquina. Desactívalo para recuperar el atajo original.

Necesitas KDialog y Python 3. La página de procesos usa Python GObject y el módulo D-Bus de Plasma 6. El atajo también requiere Python D-Bus y para X11, Python Xlib. Las operaciones de Windows emplean comandos fijos de PowerShell con la cuenta de la sesión. Puede aparecer una terminal brevemente.

## Efectos de juegos con SpatialHub

El complemento opcional **SpatialHub game depth** necesita el visor compatible de SpatialHub 3.6.14. Escribe los nombres de los ejecutables de Windows separados por comas y vuelve a entrar en pantalla completa. En **Show Screen**, la opción independiente **Game effects for all of Show Screen** incluye toda la imagen de Windows, incluso el escritorio. Viene desactivada.

En el panel izquierdo, el perfil general de Juegos controla los efectos y cómo se reparte su procesamiento entre las GPU. El juego se sigue renderizando en la tarjeta configurada para la máquina. La profundidad se estima a partir de la imagen. Para retirar los efectos, borra la lista y desactiva la opción de pantalla completa o apaga el complemento. Vuelve a entrar en pantalla completa para actualizar la selección.

## Actualizaciones

Usa la misma biblioteca de máquinas y la misma carpeta de configuración al actualizar el anfitrión. Para actualizar un plugin conserva su identificador y las claves de sus ajustes. Al cambiar el paquete, revisa y confirma otra vez sus permisos. Si una nueva versión del anfitrión deja de aceptar el plugin, desactívalo y vuelve al visor habitual mientras se actualiza el complemento.

## Crear uno con dos archivos

1. Copia [este ejemplo](Windows/session-status) y llama a la carpeta `mi-estado`.
2. En [plugin.toml](Windows/session-status/plugin.toml), cambia `id` a `"mi-estado"` y `name` al nombre que quieras mostrar. Usa ese mismo identificador en [bin/host](Windows/session-status/bin/host). Prueba a cambiar los textos que aparecen al iniciar y cerrar sesión.
3. En Ark, 7-Zip o tu explorador, comprime **la carpeta** en un ZIP normal. Usa Deflate o sin compresión, sin contraseña. Guarda el ZIP fuera de la carpeta.
4. Instala el ZIP como se explica arriba. Al iniciar sesión en Windows verás el mensaje debajo del nombre de tu plugin.

```text
mi-estado/
  plugin.toml
  bin/host
```

El manifiesto describe el plugin. El programa de Linux recibe los eventos y responde. El ejemplo no necesita instalar nada dentro de Windows.

Si prefieres usar la terminal, desde la raíz del repositorio puedes generar el ZIP del ejemplo con Python 3.11 o posterior.

```bash
python3 plugins/pack.py plugins/Windows/session-status session-status.zip
```

## Añadir un ajuste

Añade este bloque al final de `plugin.toml`. Guesthouse dibujará el interruptor dentro de tu plugin. En tu programa lee `show_status` de los ajustes iniciales y de los mensajes `settings` para decidir cuándo mostrar el estado.

```toml
[[setting]]
key = "show_status"
label = "Mostrar estado"
kind = "toggle"
default = true
```

Usa `kind = "button"` con `default = false` para una acción manual. Guarda el valor inicial de `hello` y responde solo a cambios posteriores en `settings`. Con `kind = "usb"` y el mismo valor inicial, el interruptor despliega los controles manuales del anfitrión. No da acceso USB automático al plugin. Ambos controles son por máquina.

También puedes usar una lista de opciones, un número o texto. [PC Workspace](Windows/shared-cpu) incluye una lista funcional.

## Si tu plugin necesita Windows

Usa el [ejemplo de dos componentes](example). Guarda los ejecutables ya compilados en `guest/windows/`, solicita `guest-install` y declara el SHA-256 de cada archivo en `[guest.windows.sha256]`. Un programa de sesión puede mostrar solicitudes al usuario. Un servicio debe funcionar sin ventanas. Muestra los pasos pendientes mediante el estado del plugin.

Mantén el mismo identificador al actualizar, aumenta la versión y vuelve a comprimir. Si el contenido cambia se pedirán permisos de nuevo. Instala solo paquetes de confianza. El programa de Linux tendrá tus permisos de usuario. Las comprobaciones de archivos no certifican la identidad del autor.

[Referencia de la API](../docs/plugins.md) · [Plugins para Windows](Windows/) · [Catálogo para macOS](MacOS/)

## Licencia y desinstalación

Pon las condiciones del plugin en un archivo de texto `LICENSE` en su carpeta principal. Agrega `NOTICE` si necesita avisos de terceros. El gestor puede mostrarlos al revisar el ZIP y en el botón de información del plugin. Los ejemplos del catálogo se ofrecen bajo GPL-2.0-or-later. Si distribuyes código de terceros, conserva sus condiciones y avisos.

**Turn Off** apaga el plugin en la máquina elegida. **Remove** pide confirmación y elimina la copia de usuario de todas las máquinas. Guesthouse retira de Windows los componentes que gestiona cuando puede comunicarse con el agente o al siguiente arranque. Las reglas de firewall se actualizan al arrancar. Un instalador externo puede necesitar su propio desinstalador. Los complementos incluidos dentro de una distribución solo se pueden desactivar.


## Complementos para Windows

Cada ficha explica las dependencias, los permisos, la preparación del ZIP y cómo deshacer los cambios.

- [Integración con Plasma](Windows/app-fit/) gestiona ventanas, aspecto, carpetas y acciones de Dolphin. Funciona sin SpatialHub.
- [PC Workspace](Windows/shared-cpu/) gestiona CPU, diagnósticos, alias y la variante de memoria dinámica.
- [Aplicaciones de inicio](Windows/work-apps/) abre la selección al iniciar sesión.
- [Estado de la sesión](Windows/session-status/) muestra si hay una sesión activa.
- [SpatialHub game depth](Windows/spatial-game-depth/) permite elegir los juegos con profundidad estimada por el visor de Linux. Necesita una versión compatible de SpatialHub.
