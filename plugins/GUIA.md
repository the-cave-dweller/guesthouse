# Tu primer plugin de Guesthouse

Necesitas la versión de Linux de este fork y una máquina virtual ya creada. Para el ejemplo basta con Python 3 en Linux.

## Instalar un ZIP

1. Selecciona tu máquina y abre **Plugins → Choose ZIP**.
2. Revisa el nombre, los permisos y los programas que se instalarán. Si confías en el paquete, pulsa **Install and Turn On**.
3. Busca el plugin en esa misma pestaña. Sus ajustes aparecen debajo de su nombre. **Log** abre el registro y **Turn Off** lo desactiva para esa máquina.

La parte de Linux puede empezar con la máquina en marcha. Si el plugin trae archivos para Windows, Guesthouse los instalará al siguiente arranque completo de la máquina mediante el agente de Windows. Revisa los avisos de arranque y del propio plugin. Tú decides cuándo reiniciar y qué solicitudes adicionales aceptar.

Si aparecen posibles archivos de controlador de Windows, comprueba el proveedor y la firma antes de aceptar. El aviso se basa en las extensiones de los archivos declarados. Un instalador también puede contener controladores. Quitar el plugin puede dejar cambios de ese instalador en Windows.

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

También puedes usar una lista de opciones, un número o texto. [CPU Sharing](Windows/shared-cpu) incluye una lista funcional.

## Si tu plugin necesita Windows

Usa el [ejemplo de dos componentes](example). Guarda los ejecutables ya compilados en `guest/windows/`, solicita `guest-install` y declara el SHA-256 de cada archivo en `[guest.windows.sha256]`. Un programa de sesión puede mostrar solicitudes al usuario. Un servicio debe funcionar sin ventanas. Muestra los pasos pendientes mediante el estado del plugin.

Mantén el mismo identificador al actualizar, aumenta la versión y vuelve a comprimir. Si el contenido cambia se pedirán permisos de nuevo. Instala solo paquetes de confianza. El programa de Linux tendrá tus permisos de usuario. Las comprobaciones de archivos no certifican la identidad del autor.

[Referencia de la API](../docs/plugins.md) · [Plugins para Windows](Windows/) · [Catálogo para macOS](MacOS/)

## Licencia y desinstalación

Pon las condiciones del plugin en un archivo de texto `LICENSE` en su carpeta principal. Agrega `NOTICE` si necesita avisos de terceros. El gestor puede mostrarlos al revisar el ZIP y en el botón de información del plugin. Los ejemplos del catálogo se ofrecen bajo GPL-2.0-or-later. Si distribuyes código de terceros, conserva sus condiciones y avisos.

**Turn Off** apaga el plugin en la máquina elegida. **Remove** pide confirmación y elimina la copia de usuario de todas las máquinas. Guesthouse retira de Windows los componentes que gestiona cuando puede comunicarse con el agente o al siguiente arranque. Las reglas de firewall se actualizan al arrancar. Un instalador externo puede necesitar su propio desinstalador. Los complementos incluidos dentro de una distribución solo se pueden desactivar.
