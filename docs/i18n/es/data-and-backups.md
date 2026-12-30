# Datos y copias de seguridad

## Dónde guarda la aplicación sus archivos {#where-the-app-keeps-its-files}

| Sistema | Carpeta |
|---|---|
| Linux | `~/.local/share/fauste-keys` |
| Linux, Flatpak | `~/.var/app/com.sanchezfauste.FausteKeys/data/fauste-keys` |
| Windows | `%APPDATA%\fauste-keys\data` |
| macOS | `~/Library/Application Support/fauste-keys` |

La carpeta contiene `config.json` (todos los ajustes), `soundmap.json`
(las sustituciones de sonidos), `favourites.json` (los estilos
favoritos), `mixes.json` (los faders de cada estilo y cada canción),
`panel.json` (el panel tal como lo dejaste),
`registrations/` (un archivo por banco de registros) y
`setlists/` (un archivo por repertorio), cada uno con algunas copias de
seguridad, `library.sqlite` (el índice de la biblioteca, que se
reconstruye si se borra), `window.ron` (el tamaño y la posición de la
ventana), `Recordings/` (tus [grabaciones](recording.md)) y `logs/` (el
registro de la aplicación, y un informe de fallo si la interfaz falla
alguna vez). Si la variable de entorno `FAUSTE_KEYS_HOME` apunta a otra
carpeta, la aplicación arranca con un estado aparte allí.

## Copias de seguridad {#backups}

Todo se guarda solo. Los ajustes, las sustituciones de sonidos, los
favoritos, las mezclas, el panel y cada banco de registros y cada repertorio
conservan sus versiones anteriores al lado, como `.bak1` (la más
reciente), `.bak2`, etcétera. Si uno está dañado, la aplicación lo aparta
con `.corrupt` en el nombre, abre la copia buena más reciente y un aviso
lo dice.

Para tener una copia propia, o para llevar tu configuración a otro
ordenador, cierra la aplicación y copia la carpeta entera. Los estilos,
las canciones y las bibliotecas de sonidos no están en ella: se quedan en
las carpetas donde los tienes.
