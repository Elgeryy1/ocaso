# Undoes Console Mode exactly as console-install.json recorded it. Your account, saves, cache and
# settings are not touched. It asks before deleting the Consola account.
param([switch] $Yes)
. (Join-Path $PSScriptRoot 'common.ps1')
$Host.UI.RawUI.WindowTitle = 'Ocaso: quitar modo consola'
try {
    Assert-Admin
    $state = Read-StateHash
    if (-not $state) { throw 'No hay nada que quitar: el modo consola no está instalado.' }
    $user = $state.user
    $sid = $state.sid
    if (-not $Yes) {
        Write-Host "Se quitará el modo consola y se borrará la cuenta $user con su carpeta de usuario."
        Write-Host 'Tus partidas, la caché de shaders y tu cuenta no se tocan.'
        if ((Read-Host '¿Seguir? (s/n)') -notmatch '^[sS]') { Write-Note 'Cancelado, no se ha cambiado nada.'; Read-Host 'Pulsa Intro para cerrar'; return }
    }

    Write-Step 'Inicio de sesión automático'
    $before = $state.winlogon_before
    $wl = Get-ItemProperty $G6eWinlogon
    if ($wl.DefaultUserName -eq $user -or $wl.AutoAdminLogon -eq '1') {
        foreach ($name in 'AutoAdminLogon', 'DefaultUserName', 'DefaultDomainName', 'AutoLogonCount') {
            $old = if ($before) { $before[$name] } else { $null }
            if ($null -eq $old -or $old -eq '') { Remove-ItemProperty $G6eWinlogon -Name $name -ErrorAction SilentlyContinue }
            elseif ($name -eq 'AutoLogonCount') { Set-ItemProperty $G6eWinlogon -Name $name -Value ([int]$old) -Type DWord }
            else { Set-ItemProperty $G6eWinlogon -Name $name -Value $old -Type String }
        }
        if ($wl.AutoAdminLogon -eq '1' -and -not ($before -and $before.AutoAdminLogon -eq '1')) { Set-ItemProperty $G6eWinlogon -Name AutoAdminLogon -Value '0' -Type String }
    }
    if (-not ($before -and $before.lsa_secret)) { [G6eLsa]::Store($null) }
    Remove-Item (Join-Path $G6eData 'console-secret.bin') -Force -ErrorAction SilentlyContinue
    Write-Ok 'Como estaba.'

    Write-Step 'Permisos de carpetas'
    foreach ($g in $state.acl) {
        if (Test-Path $g.path) { & icacls.exe $g.path /remove:g "*$sid" /C /Q | Out-Null; Write-Ok $g.path }
    }

    Write-Step 'Grupo Performance Log Users'
    foreach ($m in $state.groups) {
        Remove-LocalGroupMember -SID 'S-1-5-32-559' -Member $m -ErrorAction SilentlyContinue
        Write-Ok "$m quitado."
    }

    Write-Step "Cuenta $user"
    if ($sid) {
        $prof = Get-CimInstance Win32_UserProfile -Filter "SID='$sid'" -ErrorAction SilentlyContinue
        if ($prof -and $prof.Loaded) { throw "La cuenta $user tiene la sesión abierta. Ciérrala y vuelve a ejecutar esto." }
        if ($prof) { $prof | Remove-CimInstance; Write-Ok 'Carpeta de usuario borrada (con su shell personalizado).' }
    }
    if ($state.user_created -and (Get-LocalUser -Name $user -ErrorAction SilentlyContinue)) { Remove-LocalUser -Name $user; Write-Ok 'Cuenta borrada.' }

    $pol = Join-Path $G6eData 'password-policy-before.json'
    if (Test-Path $pol) {
        Write-Step 'Longitud mínima de contraseña'
        $old = (Get-Content $pol -Raw | ConvertFrom-Json).min_length
        & net.exe accounts /minpwlen:$old | Out-Null
        Remove-Item $pol, (Join-Path $G6eData 'password-policy-report.txt') -Force -ErrorAction SilentlyContinue
        Write-Ok "Vuelve a $old caracteres."
    }

    Write-Step 'Archivos del modo consola'
    if (Test-Path $G6eProgram) { Remove-Item $G6eProgram -Recurse -Force; Write-Ok $G6eProgram }
    Remove-Item (Join-Path $G6eData 'console.json') -Force -ErrorAction SilentlyContinue
    Remove-Item $G6eState -Force
    Write-Host ''
    Write-Host 'Modo consola quitado. Todo está como antes de instalarlo.' -ForegroundColor Green
} catch {
    Write-Host ''
    Write-Host "No se ha completado: $($_.Exception.Message)" -ForegroundColor Red
}
Write-Host ''
if (-not $Yes) { Read-Host 'Pulsa Intro para cerrar' }
