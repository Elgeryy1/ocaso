# Compila el mod co-op (larp-gta6-coop) desde su código original y lo deja donde Ocaso lo busca.
#
# Ocaso no trae los binarios del mod: su repositorio no publica licencia, así que no se reparten.
# Este script descarga su código en el commit probado, le aplica los cambios de patches/ (teclas
# que no chocan con LarpCity y el arreglo del jugador invisible) y lo compila en tu PC.
#
# Necesitas: git, Rust (rustup, toolchain MSVC) y las Build Tools de Visual Studio (C++).
# Uso:  powershell -ExecutionPolicy Bypass -File scripts\build-coop-mod.ps1
param(
    [string] $Commit = '34ff2a8',
    [string] $Work = (Join-Path $env:TEMP 'ocaso-coop-build')
)
$ErrorActionPreference = 'Stop'
$repo = 'https://github.com/marcuslennander-svg/larp-gta6-coop.git'
$patch = Join-Path $PSScriptRoot '..\patches\larp-gta6-coop.patch' | Resolve-Path
$dest = Join-Path $env:LOCALAPPDATA 'es.ocaso.launcher\extras\coop'

if (-not (Test-Path (Join-Path $Work '.git'))) {
    Write-Host "Descargando $repo ..."
    git clone --quiet $repo $Work
}
git -C $Work fetch --quiet origin
git -C $Work checkout --quiet --force $Commit
git -C $Work clean -fdq
git -C $Work apply --whitespace=nowarn $patch
Write-Host 'Cambios de Ocaso aplicados.'

# Rutas cortas: el enlazador de MSVC falla con rutas largas.
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'ocaso-coop-target'
Push-Location (Join-Path $Work 'tools\coop-src')
try {
    cargo build --release -p coop-mod -p coop-bot
    if ($LASTEXITCODE -ne 0) { throw 'La compilación falló.' }
} finally { Pop-Location }

New-Item -ItemType Directory -Force $dest | Out-Null
Copy-Item (Join-Path $env:CARGO_TARGET_DIR 'release\coop_mod.dll') $dest -Force
Copy-Item (Join-Path $env:CARGO_TARGET_DIR 'release\coop-bot.exe') $dest -Force
Write-Host "Listo: mod co-op en $dest" -ForegroundColor Green
