# Compila Toolsmountarchive (Windows GNU) con MSYS2 MinGW y deja UN SOLO .exe en la carpeta dist\
#
# Pasos:
#   1) compila la app (necesita libstdc++-6.dll y libwinpthread-1.dll por el codigo C++ de unrar)
#   2) detecta esas DLL (y las que ellas necesiten) en C:\msys64\mingw64\bin
#   3) compila el lanzador (launcher\) con la app y las DLL incrustadas
#      -> al abrir el .exe se extraen en la carpeta oculta ".config" y al cerrarlo se borran
#
# Uso (desde la raiz del proyecto, donde esta Cargo.toml):
#   powershell -ExecutionPolicy Bypass -File .\compilador\compilar.ps1

# Ir a la raiz del proyecto (carpeta padre de /compilador)
Set-Location (Split-Path $PSScriptRoot -Parent)
$root = (Get-Location).Path

# Rust y el compilador GCC nuevo (MSYS2). Si tu MSYS2 esta en otra ruta, cambiala aqui.
$mingw = "C:\msys64\mingw64\bin"
$env:PATH = "$env:USERPROFILE\.cargo\bin;$mingw;" + $env:PATH
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = "gcc"
$target = "x86_64-pc-windows-gnu"

function Fail($msg) {
    Write-Host ""
    Write-Host "ERROR: $msg" -ForegroundColor Red
    exit 1
}

# Lista de DLL que importa un .exe/.dll (usa objdump de MinGW)
function Get-Deps($file) {
    & objdump -p $file 2>$null | ForEach-Object {
        if ($_ -match 'DLL Name:\s*(\S+)') { $Matches[1] }
    }
}

Write-Host "--- Versiones ---" -ForegroundColor Cyan
gcc --version | Select-Object -First 1
g++ --version | Select-Object -First 1
windres --version | Select-Object -First 1
objdump --version | Select-Object -First 1
cargo --version

rustup target add $target

# ---------------------------------------------------------------- 1) la app
Write-Host "--- Compilando la app (puede tardar) ---" -ForegroundColor Cyan
cargo build --release --target $target
if ($LASTEXITCODE -ne 0) {
    Fail "no compilo la app. Copia el texto de arriba (desde el primer 'error')."
}
$app = Join-Path $root "target\$target\release\toolsmountarchive.exe"
if (-not (Test-Path $app)) { Fail "no se encontro $app" }

# ---------------------------------------------------------------- 2) DLL necesarias
Write-Host "--- Buscando DLL de MinGW que necesita la app ---" -ForegroundColor Cyan
$q = New-Object 'System.Collections.Generic.Queue[string]'
Get-Deps $app | ForEach-Object { $q.Enqueue($_) }
$seen = @{}
$dlls = @()
while ($q.Count -gt 0) {
    $n = $q.Dequeue()
    if ($seen.ContainsKey($n.ToLower())) { continue }
    $seen[$n.ToLower()] = $true
    $p = Join-Path $mingw $n
    if (Test-Path $p) {            # solo las de MinGW; las de Windows (KERNEL32...) no se incluyen
        $dlls += $p
        Get-Deps $p | ForEach-Object { $q.Enqueue($_) }
    }
}
if ($dlls.Count -eq 0) {
    Write-Host "La app no necesita DLL de MinGW (todo esta enlazado estaticamente)." -ForegroundColor Yellow
} else {
    $dlls | ForEach-Object { Write-Host ("  " + (Split-Path $_ -Leaf)) }
}

# ---------------------------------------------------------------- 3) lanzador con todo incrustado
Write-Host "--- Preparando el lanzador ---" -ForegroundColor Cyan
$pay = Join-Path $root "launcher\payload"
if (Test-Path $pay) { Remove-Item $pay -Recurse -Force }
New-Item -ItemType Directory $pay | Out-Null
Copy-Item $app (Join-Path $pay "toolsmountarchive-app.exe") -Force
foreach ($d in $dlls) { Copy-Item $d $pay -Force }

$rs = New-Object System.Text.StringBuilder
[void]$rs.AppendLine("// Generado por compilador/compilar.ps1 - no editar")
[void]$rs.AppendLine('pub static APP: &[u8] = include_bytes!("../payload/toolsmountarchive-app.exe");')
[void]$rs.AppendLine('pub static DLLS: &[(&str, &[u8])] = &[')
foreach ($d in $dlls) {
    $n = Split-Path $d -Leaf
    [void]$rs.AppendLine("    (""$n"", include_bytes!(""../payload/$n"")),")
}
[void]$rs.AppendLine('];')
[System.IO.File]::WriteAllText((Join-Path $root "launcher\src\payload.rs"), $rs.ToString(), (New-Object System.Text.UTF8Encoding $false))

Write-Host "--- Compilando el lanzador ---" -ForegroundColor Cyan
Push-Location (Join-Path $root "launcher")
cargo build --release --target $target
$code = $LASTEXITCODE
Pop-Location
if ($code -ne 0) {
    Fail "no compilo el lanzador. Copia el texto de arriba (desde el primer 'error')."
}
$launcher = Join-Path $root "launcher\target\$target\release\toolsmountarchive.exe"
if (-not (Test-Path $launcher)) { Fail "no se encontro $launcher" }

# El lanzador NO debe depender de ninguna DLL de MinGW (si no, no arrancaria sin ellas).
$malas = Get-Deps $launcher | Where-Object { Test-Path (Join-Path $mingw $_) }
if ($malas) {
    Write-Host ("AVISO: el lanzador importa DLL de MinGW: " + ($malas -join ", ")) -ForegroundColor Yellow
}

# ---------------------------------------------------------------- resultado
$dist = Join-Path $root "dist"
New-Item -ItemType Directory $dist -Force | Out-Null
$final = Join-Path $dist "Toolsmountarchive.exe"
Copy-Item $launcher $final -Force
Copy-Item (Join-Path $PSScriptRoot "LEEME.txt") $dist -Force

Write-Host ""
Write-Host "LISTO: $final" -ForegroundColor Green
Write-Host "Es un solo .exe: no hace falta llevar las DLL." -ForegroundColor Green
explorer.exe $dist
