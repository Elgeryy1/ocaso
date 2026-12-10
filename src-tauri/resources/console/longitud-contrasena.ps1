# Lowers the minimum password length of this PC's local accounts (asked by the owner for the
# Consola account) and keeps the previous value so quitar-modo-consola.ps1 puts it back.
param([int] $MinLength = 4)
. (Join-Path $PSScriptRoot 'common.ps1')
$Host.UI.RawUI.WindowTitle = 'Ocaso: longitud mínima de contraseña'
try {
    Assert-Admin
    $before = Join-Path $G6eData 'password-policy-before.json'
    $tmp = Join-Path $env:TEMP 'g6e-secpol.inf'
    & secedit.exe /export /cfg $tmp /areas SECURITYPOLICY /quiet | Out-Null
    $text = Get-Content $tmp -Raw
    Remove-Item $tmp -Force -ErrorAction SilentlyContinue
    $oldLen = if ($text -match 'MinimumPasswordLength\s*=\s*(\d+)') { [int]$Matches[1] } else { 0 }
    $complex = if ($text -match 'PasswordComplexity\s*=\s*(\d+)') { [int]$Matches[1] } else { 0 }
    if (-not (Test-Path $before)) {
        New-Item -ItemType Directory -Force $G6eData | Out-Null
        [ordered]@{ min_length = $oldLen; complexity = $complex } | ConvertTo-Json | Set-Content -Encoding UTF8 $before
    }
    Write-Step "Longitud mínima: de $oldLen a $MinLength"
    & net.exe accounts /minpwlen:$MinLength | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Windows no aceptó el cambio.' }
    Write-Ok 'Hecho. Se deshace con «quitar modo consola».'
    Set-Content -Encoding UTF8 (Join-Path $G6eData 'password-policy-report.txt') "min_length=$MinLength`r`nbefore=$oldLen`r`ncomplexity=$complex"
    if ($complex -eq 1) { Write-Note 'Ojo: además está activada la complejidad (mayúsculas, minúsculas y números). Eso no lo he tocado.' }
} catch {
    Write-Host "No se ha podido: $($_.Exception.Message)" -ForegroundColor Red
}
Write-Host ''
Read-Host 'Pulsa Intro para cerrar'
