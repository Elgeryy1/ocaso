# Prepares Console Mode. Run it from the launcher (it asks Windows for administrator permission).
# What it does, all of it undone by quitar-modo-consola.ps1:
#  1. creates the standard local account "Consola" (no administrator), with the password you type here;
#  2. makes the launcher's console shell that account's shell (a per-user policy: your account keeps explorer);
#  3. lets that account read and write the LarpCity folder (and read the game folder), nothing else of yours;
#  4. copies the launcher to Program Files so that account can run it;
#  5. keeps the password encrypted for this PC only (readable by administrators), for the one-shot autologon;
#  6. adds you and Consola to "Performance Log Users" so PresentMon can measure frames.
# It does not touch Defender, the firewall, UAC, Windows Update, services, the boot menu or your account.
param(
    [Parameter(Mandatory)] [string] $LarpRoot,
    [Parameter(Mandatory)] [string] $SourceDir,
    [string] $SourceConfig = '',
    [string] $GameDir = ''
)
. (Join-Path $PSScriptRoot 'common.ps1')
$Host.UI.RawUI.WindowTitle = 'Ocaso: instalar modo consola'

try {
    Assert-Admin
    $user = 'Consola'
    $state = Read-StateHash
    if (-not $state) { $state = [ordered]@{ version = 1; created = (Get-Date).ToString('s'); user = $user; acl = @(); groups = @(); program = $G6eProgram } }

    Write-Step 'Comprobaciones'
    if (-not (Test-Path (Join-Path $LarpRoot 'bin\larp.exe'))) { throw "No encuentro bin\larp.exe en $LarpRoot." }
    if (-not (Test-Path (Join-Path $SourceDir 'ocaso.exe'))) { throw "No encuentro el launcher en $SourceDir." }
    if (-not (Test-Path (Join-Path $SourceDir 'console\ocaso-consola.exe'))) { throw 'Falta ocaso-consola.exe junto al launcher.' }
    $wl = Get-ItemProperty $G6eWinlogon
    if ($wl.AutoAdminLogon -eq '1' -and $wl.DefaultUserName -ne $user) { throw 'Este PC ya tiene configurado otro inicio de sesión automático. No lo toco.' }
    if (-not $state.Contains('winlogon_before')) {
        $state.winlogon_before = [ordered]@{
            AutoAdminLogon = $wl.AutoAdminLogon; DefaultUserName = $wl.DefaultUserName
            DefaultDomainName = $wl.DefaultDomainName; AutoLogonCount = $wl.AutoLogonCount
            lsa_secret = [G6eLsa]::Exists()
        }
        if ($state.winlogon_before.lsa_secret) { throw 'Este PC ya guarda una contraseña de inicio automático. No la sobrescribo.' }
    }
    Write-Ok 'Todo en orden.'

    Write-Step "Cuenta local «$user»"
    Write-Host '   Escribe una contraseña nueva para la cuenta Consola (no la tuya). Solo la escribes hoy:'
    Write-Host '   después el modo consola entra solo.'
    while ($true) {
        $p1 = Read-Host '   Contraseña' -AsSecureString
        $p2 = Read-Host '   Repítela' -AsSecureString
        $a = [Runtime.InteropServices.Marshal]::PtrToStringBSTR([Runtime.InteropServices.Marshal]::SecureStringToBSTR($p1))
        $b = [Runtime.InteropServices.Marshal]::PtrToStringBSTR([Runtime.InteropServices.Marshal]::SecureStringToBSTR($p2))
        if ($a -ne $b) { Write-Note 'No coinciden. Otra vez.'; continue }
        try {
            $existing = Get-LocalUser -Name $user -ErrorAction SilentlyContinue
            if ($existing) {
                Set-LocalUser -Name $user -Password $p1 -PasswordNeverExpires $true
                Enable-LocalUser -Name $user
                Write-Ok 'La cuenta ya existía: contraseña actualizada.'
            } else {
                New-LocalUser -Name $user -Password $p1 -FullName 'Ocaso consola' -Description 'Modo consola de Ocaso' -PasswordNeverExpires -AccountNeverExpires -UserMayNotChangePassword | Out-Null
                Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $user   # Usuarios: cuenta estándar, sin administrador
                $state.user_created = $true
                Write-Ok 'Creada como usuario estándar.'
            }
            break
        } catch [Microsoft.PowerShell.Commands.InvalidPasswordException] {
            Write-Note 'Windows no acepta esa contraseña (demasiado corta o sencilla para las normas de este PC). Otra vez.'
        }
    }
    $sid = (Get-LocalUser -Name $user).SID.Value
    $state.sid = $sid

    # Its profile, so its registry exists before its first sign-in.
    if (-not (Get-ProfileHivePath $sid)) {
        Add-Type -TypeDefinition @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class G6eProfile { [DllImport("userenv.dll", CharSet = CharSet.Unicode)] public static extern int CreateProfile(string sid, string name, StringBuilder path, uint size); }
'@
        $sb = New-Object System.Text.StringBuilder 260
        $hr = [G6eProfile]::CreateProfile($sid, $user, $sb, 260)
        if ($hr -ne 0 -and $hr -ne -2147024713) { throw ('No se pudo crear el perfil de la cuenta (0x{0:X8}).' -f $hr) }
        Write-Ok "Perfil creado en $($sb.ToString())."
    }

    Write-Step 'Copiar el launcher a Program Files'
    New-Item -ItemType Directory -Force $G6eProgram | Out-Null
    robocopy $SourceDir $G6eProgram /MIR /XF uninstall.exe /NFL /NDL /NJH /NJS /NP | Out-Null
    if ($LASTEXITCODE -ge 8) { throw 'No se pudo copiar el launcher.' }
    Copy-Item (Join-Path $SourceDir 'console\ocaso-consola.exe') (Join-Path $G6eProgram $G6eShellName) -Force
    Write-Ok $G6eProgram

    Write-Step 'Shell de la cuenta Consola'
    $shell = Join-Path $G6eProgram $G6eShellName
    Invoke-WithUserHive $sid {
        param($root)
        $pol = "$root\Software\Microsoft\Windows\CurrentVersion\Policies\System"
        New-Item -Path $pol -Force | Out-Null
        New-ItemProperty -Path $pol -Name 'Shell' -Value $shell -PropertyType String -Force | Out-Null
    }
    $state.shell = $shell
    Write-Ok 'Al entrar en Consola se abre el launcher en lugar del escritorio. Tu cuenta no cambia.'

    Write-Step 'Permisos de carpetas'
    $grants = @(@{ path = $LarpRoot; right = '(OI)(CI)M' })
    if ($GameDir -and (Test-Path $GameDir)) { $grants += @{ path = $GameDir; right = '(OI)(CI)RX' } }
    elseif ($GameDir) { Write-Note "No encuentro la carpeta del juego ($GameDir). Conecta su disco y vuelve a instalar si el juego no arranca en Consola." }
    foreach ($g in $grants) {
        & icacls.exe $g.path /grant "*${sid}:$($g.right)" /C /Q | Out-Null
        if ($LASTEXITCODE -ne 0) { Write-Note "Algún archivo de $($g.path) no aceptó el permiso." }
        if (-not ($state.acl | Where-Object { $_.path -eq $g.path })) { $state.acl += [ordered]@{ path = $g.path; right = $g.right } }
        Write-Ok "$($g.path): $($g.right)"
    }

    Write-Step 'Grupo para medir fotogramas (Performance Log Users)'
    $me = [Security.Principal.WindowsIdentity]::GetCurrent().Name
    foreach ($m in @($me, $user)) {
        $in = Get-LocalGroupMember -SID 'S-1-5-32-559' -ErrorAction SilentlyContinue | Where-Object { $_.Name -like "*\$($m.Split('\')[-1])" }
        if (-not $in) {
            Add-LocalGroupMember -SID 'S-1-5-32-559' -Member $m
            if ($state.groups -notcontains $m) { $state.groups += $m }
            Write-Ok "$m añadido (en tu cuenta cuenta desde el próximo inicio de sesión)."
        } else { Write-Ok "$m ya estaba." }
    }

    Write-Step 'Configuración compartida'
    New-Item -ItemType Directory -Force $G6eData | Out-Null
    [ordered]@{ larp_root = $LarpRoot; console_user = $user } | ConvertTo-Json | Set-Content -Encoding UTF8 (Join-Path $G6eData 'console.json')
    # The password, encrypted with this machine's key, in a file only administrators and SYSTEM can open.
    Add-Type -AssemblyName System.Security
    $blob = [Security.Cryptography.ProtectedData]::Protect([Text.Encoding]::Unicode.GetBytes($a), [Text.Encoding]::UTF8.GetBytes('gta6e-console'), 'LocalMachine')
    $secret = Join-Path $G6eData 'console-secret.bin'
    [IO.File]::WriteAllBytes($secret, $blob)
    & icacls.exe $secret /inheritance:r /grant:r '*S-1-5-18:F' '*S-1-5-32-544:F' /Q | Out-Null
    $a = $null; $b = $null
    if ($SourceConfig -and (Test-Path $SourceConfig)) {
        $dest = Join-Path (Split-Path (Get-ProfileHivePath $sid)) $G6eConfigDir
        New-Item -ItemType Directory -Force $dest | Out-Null
        Copy-Item $SourceConfig (Join-Path $dest (Split-Path $SourceConfig -Leaf)) -Force
        & icacls.exe $dest /grant "*${sid}:(OI)(CI)F" /Q | Out-Null
        Write-Ok 'Tus ajustes del launcher copiados a la cuenta Consola.'
    }
    $state.installed = (Get-Date).ToString('s')
    Save-State $state
    Write-Ok 'Guardado lo que se ha cambiado, para poder deshacerlo.'

    Write-Host ''
    Write-Host 'Modo consola instalado.' -ForegroundColor Green
    Write-Host 'Para entrar: «reiniciar en modo consola» en el launcher, o elige la cuenta Consola en la pantalla de inicio de Windows.'
    Write-Host 'Para salir: «volver a Windows» en el menú de apagado (botón Start del mando).'
} catch {
    Write-Host ''
    Write-Host "No se ha completado: $($_.Exception.Message)" -ForegroundColor Red
    Write-Host 'Lo que se haya hecho hasta aquí se deshace con «quitar modo consola».'
    if ($state) { try { Save-State $state } catch {} }
}
Write-Host ''
Read-Host 'Pulsa Intro para cerrar'
