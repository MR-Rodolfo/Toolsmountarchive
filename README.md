# Toolsmountarchive 2.1.0

Programa todo-en-uno para Windows (tipo PowerISO, hecho en Rust) por **xyvenqorix**.

- Abre y lista ISO, RAR, ZIP, 7Z, TAR y TAR.GZ **de forma nativa** (sin 7-Zip ni otras apps). Arrastrar y soltar.
- Extraer con **barra de progreso real**, velocidad y cancelar.
- ISO: montar y desmontar como unidad virtual.
- Comprimir a ZIP, 7Z, TAR, TAR.GZ y RAR (RAR requiere WinRAR instalado).
- Pestana Desarrollador con info y descargas de Utortment y Viking Download Manager.
- Icono generado al compilar, incrustado en el `.exe` y en la ventana.

## Compilar

```
powershell -ExecutionPolicy Bypass -File .\compilador\compilar.ps1
```

Necesita MSYS2 mingw64 con `gcc`, `g++` y `windres`. El `.exe` queda en `target\x86_64-pc-windows-gnu\release\toolsmountarchive.exe`.
