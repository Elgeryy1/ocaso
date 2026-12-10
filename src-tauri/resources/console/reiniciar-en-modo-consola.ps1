# Restarts the PC straight into the Consola account, once. Run it from the launcher.
# It refreshes the copy of the launcher, sets a one-shot autologon (AutoLogonCount=1: Windows turns it
# off by itself after that sign-in) and restarts. The next normal start is your usual sign-in screen.
param(
    [string] $SourceDir = '',
    [string] $SourceConfig = '',
    [string] $Performance = '',
    [switch] $NoRestart
)
. (Join-Path $PSScriptRoot 'common.ps1')
$Host.UI.RawUI.WindowTitle = 'Ocaso: reiniciar en modo consola'
try {
    Assert-Admin
    $state = Read-StateHash
    if (-not $state -or -not $state.installed) { throw 'El modo consola no está instalado.' }
    $user = $state.user
    if (-not (Get-LocalUser -Name $user -ErrorAction SilentlyContinue)) { throw "La cuenta $user ya no existe: vuelve a instalar el modo consola." }

    Write-Step 'Actualizar la copia del launcher'
    if ($SourceDir -and (Test-Path (Join-Path $SourceDir 'ocaso.exe'))) {
        robocopy $SourceDir $G6eProgram /MIR /XF uninstall.exe $G6eShellName /NFL /NDL /NJH /NJS /NP | Out-Null
        if ($LASTEXITCODE -ge 8) { throw 'No se pudo actualizar la copia del launcher.' }
        Copy-Item (Join-Path $SourceDir 'console\ocaso-consola.exe') (Join-Path $G6eProgram $G6eShellName) -Force
        Write-Ok 'Al día.'
    }
    if ($SourceConfig -and (Test-Path $SourceConfig)) {
        $dest = Join-Path (Split-Path (Get-ProfileHivePath $state.sid)) $G6eConfigDir
        New-Item -ItemType Directory -Force $dest | Out-Null
        Copy-Item $SourceConfig (Join-Path $dest (Split-Path $SourceConfig -Leaf)) -Force
        Write-Ok 'Tus ajustes del launcher, copiados.'
    }

    if ($Performance) {
        # G-Helper runs as administrator, so only an elevated process can press its shortcuts
        # (Ctrl+Shift+Alt+F16 silent, F17 balanced, F18 turbo). The firmware keeps the mode after the restart.
        Write-Step "Modo de G-Helper: $Performance"
        $want = @{ silencioso = 2; equilibrado = 0; turbo = 1 }[$Performance]
        $vk = @{ silencioso = 0x7F; equilibrado = 0x80; turbo = 0x81 }[$Performance]
        $cfgPath = Join-Path $env:APPDATA 'GHelper\config.json'
        $now = if (Test-Path $cfgPath) { (Get-Content $cfgPath -Raw | ConvertFrom-Json).performance_mode } else { $null }
        if ($null -eq $now) { Write-Note 'No encuentro G-Helper: se queda el modo que tenga el portátil.' }
        elseif ($now -eq $want) { Write-Ok 'Ya estaba puesto.' }
        elseif (-not (Get-Process GHelper -ErrorAction SilentlyContinue)) { Write-Note 'G-Helper no está abierto: se queda el modo actual.' }
        else {
            Add-Type -TypeDefinition 'using System.Runtime.InteropServices; public static class G6eKeys { [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, System.UIntPtr extra); }'
            foreach ($k in 0x11, 0x10, 0x12, $vk) { [G6eKeys]::keybd_event([byte]$k, 0, 0, [UIntPtr]::Zero) }
            foreach ($k in $vk, 0x12, 0x10, 0x11) { [G6eKeys]::keybd_event([byte]$k, 0, 2, [UIntPtr]::Zero) }
            $ok = $false
            foreach ($i in 1..20) { Start-Sleep -Milliseconds 250; if ((Get-Content $cfgPath -Raw | ConvertFrom-Json).performance_mode -eq $want) { $ok = $true; break } }
            if ($ok) { Write-Ok 'Aplicado.' } else { Write-Note 'G-Helper no lo cambió; se queda el modo actual.' }
        }
    }

    Write-Step 'Inicio de sesión automático, una sola vez'
    Add-Type -AssemblyName System.Security
    $blob = [IO.File]::ReadAllBytes((Join-Path $G6eData 'console-secret.bin'))
    $pw = [Text.Encoding]::Unicode.GetString([Security.Cryptography.ProtectedData]::Unprotect($blob, [Text.Encoding]::UTF8.GetBytes('gta6e-console'), 'LocalMachine'))
    [G6eLsa]::Store($pw)
    $pw = $null
    Set-ItemProperty $G6eWinlogon -Name AutoAdminLogon -Value '1' -Type String
    Set-ItemProperty $G6eWinlogon -Name DefaultUserName -Value $user -Type String
    Set-ItemProperty $G6eWinlogon -Name DefaultDomainName -Value $env:COMPUTERNAME -Type String
    Set-ItemProperty $G6eWinlogon -Name AutoLogonCount -Value 1 -Type DWord
    Write-Ok 'Listo. Después de esta vez, Windows vuelve a pedirte tu PIN como siempre.'

    if ($NoRestart) { Write-Note 'Sin reiniciar (modo de prueba).' }
    else {
        Write-Step 'Reiniciando en 5 segundos'
        & shutdown.exe /r /t 5 /c 'Ocaso: reiniciando en modo consola' /d p:0:0
    }
} catch {
    Write-Host ''
    Write-Host "No se ha podido: $($_.Exception.Message)" -ForegroundColor Red
    Read-Host 'Pulsa Intro para cerrar'
}
