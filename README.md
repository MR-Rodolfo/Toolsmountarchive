# Toolsmountarchive 2.0.0

Programa todo-en-uno para Windows (tipo PowerISO, hecho en Rust) por **xyvenqorix**.

- Abre ISO, RAR, ZIP y 7Z y muestra su contenido (con buscador). Arrastra y suelta.
- ISO: Descomprimir, Montar, Desmontar. RAR/ZIP/7Z: Descomprimir.
- Comprime a 7Z (menor tamano) o ZIP (nivel 9).
- Pestana Desarrollador con info y descargas de Utortment y Viking Download Manager.
- Icono generado automaticamente al compilar.

RAR e ISO (ver/extraer) usan 7-Zip si esta instalado. ZIP y 7Z son nativos.

## Compilar

```
powershell -ExecutionPolicy Bypass -File .\compilador\compilar.ps1
```

El .exe queda en `target\x86_64-pc-windows-gnu\release\toolsmountarchive.exe`.
