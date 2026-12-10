# Publica una versión de Ocaso en GitHub para que las instalaciones se actualicen solas.
#
# 1. Sube la versión en src-tauri/tauri.conf.json, src-tauri/Cargo.toml y package.json.
# 2. Ejecuta:  powershell -ExecutionPolicy Bypass -File scripts\release.ps1 -Notes "qué cambia"
#
# Firma el instalador con la clave privada de actualizaciones (por defecto
# %USERPROFILE%\.ocaso\ocaso-updater.key, que NUNCA va al repositorio) y crea la release con
# el instalador, su firma y latest.json, que es lo que leen las instalaciones para actualizarse.
param(
    [Parameter(Mandatory = $true)] [string] $Notes,
    [string] $Key = (Join-Path $env:USERPROFILE '.ocaso\ocaso-updater.key'),
    [string] $Repo = 'Elgeryy1/ocaso'
)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..')
$conf = Get-Content (Join-Path $root 'src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json
$version = $conf.version
$tag = "v$version"
if (-not (Test-Path $Key)) { throw "No encuentro la clave de firma en $Key" }

# Rutas cortas para el enlazador.
$target = Join-Path $env:TEMP 'ocaso-target'
$env:CARGO_TARGET_DIR = $target

Write-Host '== Shell del modo consola'
Push-Location (Join-Path $root 'console-shell')
try { cargo build --release; if ($LASTEXITCODE -ne 0) { throw 'falló el shell de consola' } } finally { Pop-Location }
Copy-Item (Join-Path $target 'release\ocaso-consola.exe') (Join-Path $root 'src-tauri\resources\console\ocaso-consola.exe') -Force

Write-Host "== Ocaso $version"
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content $Key -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ''
Push-Location $root
try { npx tauri build --bundles nsis; if ($LASTEXITCODE -ne 0) { throw 'falló la compilación' } } finally { Pop-Location }

$bundle = Join-Path $target 'release\bundle\nsis'
$exe = Join-Path $bundle "Ocaso_${version}_x64-setup.exe"
$sig = "$exe.sig"
if (-not (Test-Path $sig)) { throw "No se generó la firma ($sig)" }
$url = "https://github.com/$Repo/releases/download/$tag/Ocaso_${version}_x64-setup.exe"
$latest = [ordered]@{
    version   = $version
    notes     = $Notes
    pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
    platforms = [ordered]@{ 'windows-x86_64' = [ordered]@{ signature = (Get-Content $sig -Raw).Trim(); url = $url } }
}
$latestPath = Join-Path $bundle 'latest.json'
[IO.File]::WriteAllText($latestPath, ($latest | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding $false))

Write-Host "== Release $tag"
gh release create $tag $exe $sig $latestPath --repo $Repo --title "Ocaso $version" --notes $Notes
Write-Host "Publicado: https://github.com/$Repo/releases/tag/$tag" -ForegroundColor Green
