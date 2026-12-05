<div align="center">

# Toolsmountarchive


<a href="https://github.com/MR-Rodolfo/Toolsmountarchive/releases/tag/Toolsmountarchive">Releases</a>


<a href="https://toolsmountarchive.vercel.app/">Pagina Web</a>

**Visor, extractor, montador y compresor de archivos todo-en-uno para Windows.**

ISO · RAR · ZIP · 7Z · TAR · TAR.GZ

![Version](https://img.shields.io/badge/version-2.1.0-6268f0)
![Lenguaje](https://img.shields.io/badge/Rust-2021-orange)
![Plataforma](https://img.shields.io/badge/plataforma-Windows-blue)
![Licencia](https://img.shields.io/badge/licencia-MIT-green)

</div>

---

## Descripción

Toolsmountarchive es una aplicación de escritorio inspirada en herramientas como PowerISO. Permite abrir un archivo comprimido o una imagen de disco, ver su contenido sin extraerlo, descomprimirlo con una barra de progreso real, montar imágenes ISO como unidad virtual y crear archivos comprimidos en varios formatos.

La lectura y extracción de los formatos soportados es **nativa**: no depende de 7-Zip, WinRAR ni de ninguna otra aplicación.

## Características

| Función | Detalle |
|---|---|
| **Ver contenido** | Lista archivos, carpetas y tamaños sin extraer nada. Incluye buscador. |
| **Arrastrar y soltar** | Suelta un archivo en la ventana para abrirlo. |
| **Extraer todo** | Con barra de progreso, MB procesados, velocidad y botón Cancelar. |
| **ISO** | Extraer directamente (sin montar) o **Montar / Desmontar** como unidad virtual. |
| **Comprimir** | ZIP, 7Z, TAR, TAR.GZ y RAR (este último requiere WinRAR). |
| **Niveles** | Rápido, Normal o Máximo (ZIP, TAR.GZ y RAR). |
| **Desarrollador** | Información del autor y enlaces de descarga de otras apps. |
| **Icono propio** | Se genera al compilar y se incrusta en el `.exe` y en la ventana. |

## Formatos soportados

| Formato | Ver | Extraer | Crear |
|---|:---:|:---:|:---:|
| ZIP | Sí | Sí | Sí |
| 7Z | Sí | Sí | Sí |
| RAR | Sí | Sí | Con WinRAR instalado |
| ISO (ISO9660 / Joliet) | Sí | Sí | No |
| TAR | Sí | Sí | Sí |
| TAR.GZ / TGZ | Sí | Sí | Sí |

### Notas importantes

- **RAR:** es un formato propietario; solo WinRAR puede crear archivos `.rar`. Leer y extraer sí funciona sin ninguna otra aplicación.
- **ISO tipo UDF** (por ejemplo, las ISO de instalación de Windows): el lector nativo cubre ISO9660 y Joliet. Si una ISO es solo UDF, usa **Montar** para ver todo su contenido.
- **Montar** usa la función `Mount-DiskImage` de Windows (Windows 8 o superior).
- **Archivos con contraseña:** aún no está soportado introducir contraseñas.

## Compilación

### Requisitos

- [Rust](https://rustup.rs) con el target `x86_64-pc-windows-gnu`
- [MSYS2](https://www.msys2.org) con el toolchain `mingw64` (`gcc`, `g++` y `windres`)

### Pasos

Desde la raíz del proyecto (donde está `Cargo.toml`):

```powershell
powershell -ExecutionPolicy Bypass -File .\compilador\compilar.ps1
```

El script configura el entorno, compila en modo release, copia `LEEME.txt` junto al ejecutable y abre la carpeta de salida:

```
target\x86_64-pc-windows-gnu\release\toolsmountarchive.exe
```

Si tu MSYS2 está en otra ruta, edita la variable `PATH` al inicio de `compilador\compilar.ps1`.

## Compatibilidad

- **Windows 10 / 11:** objetivo principal.
- **Windows 7:** los programas compilados con Rust posterior a 1.77 no arrancan en Windows 7. Para usarlo allí habría que compilar con Rust 1.77 y sin la función Montar. No se ha probado todavía.

## Estructura del proyecto

```
Toolsmountarchive/
├── libwinpthread-1.dll
├── Cargo.toml
├── build.rs              # genera el icono e incrusta el recurso en el .exe
├── src/
│   ├── main.rs           # interfaz, lectura, extracción y compresión
│   └── icon.rs           # icono generado por código
├── compilador/
│   ├── compilar.ps1     # script de compilación (MSYS2 MinGW)
│   └── LEEME.txt
├── LICENSE
└── README.md
```

## Tecnologías

[`eframe` / `egui`](https://github.com/emilk/egui) (interfaz) · [`zip`](https://crates.io/crates/zip) · [`sevenz-rust`](https://crates.io/crates/sevenz-rust) · [`unrar`](https://crates.io/crates/unrar) · [`tar`](https://crates.io/crates/tar) · [`flate2`](https://crates.io/crates/flate2) · [`rfd`](https://crates.io/crates/rfd)

La lectura de imágenes ISO (ISO9660 y Joliet) está implementada en el propio proyecto.

## Autor

**xyvenqorix** — [github.com/MR-Rodolfo](https://github.com/MR-Rodolfo)

Otras apps del autor:

- [Utortment](https://github.com/MR-Rodolfo/utortment/releases/download/Utortment010/utortment.zip)
- [Viking Download Manager](https://github.com/MR-Rodolfo/vikingfileDownloadManager/releases/download/vikingfileDownloadManager3.0/viking-download-manager.exe)

## Licencia

Este proyecto se distribuye bajo la licencia **MIT**. Consulta el archivo [LICENSE](LICENSE).

La dependencia `unrar` incluye el código de descompresión de RAR de RARLAB, que tiene su propia licencia: permite descomprimir, pero no crear archivos RAR.
