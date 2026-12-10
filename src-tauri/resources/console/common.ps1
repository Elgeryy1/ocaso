# Shared by the Console Mode scripts of Ocaso. Everything they change is written to
# C:\ProgramData\Ocaso\console-install.json so quitar-modo-consola.ps1 can undo exactly that.
# An install made before the launcher was renamed keeps its folders and shell name (they are in
# the registry of the Consola account): if its state file exists, those names are used.

$ErrorActionPreference = 'Stop'
$legacyData = Join-Path $env:ProgramData 'GTA VI Enhanced'
if (Test-Path (Join-Path $legacyData 'console-install.json')) {
    $Global:G6eData = $legacyData
    $Global:G6eProgram = Join-Path $env:ProgramFiles 'GTA VI Enhanced Console'
    $Global:G6eShellName = 'gta6-console-shell.exe'
} else {
    $Global:G6eData = Join-Path $env:ProgramData 'Ocaso'
    $Global:G6eProgram = Join-Path $env:ProgramFiles 'Ocaso Consola'
    $Global:G6eShellName = 'ocaso-consola.exe'
}
$Global:G6eState = Join-Path $G6eData 'console-install.json'
$Global:G6eConfigDir = 'AppData\Roaming\es.ocaso.launcher'
$Global:G6eWinlogon = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'

function Write-Step($text) { Write-Host ''; Write-Host "== $text" -ForegroundColor Cyan }
function Write-Ok($text) { Write-Host "   $text" -ForegroundColor Green }
function Write-Note($text) { Write-Host "   $text" -ForegroundColor Yellow }

function Assert-Admin {
    $id = [Security.Principal.WindowsIdentity]::GetCurrent()
    if (-not (New-Object Security.Principal.WindowsPrincipal $id).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'Este script necesita permisos de administrador: ábrelo desde el launcher.'
    }
}

function Read-State {
    if (Test-Path $G6eState) { return Get-Content $G6eState -Raw | ConvertFrom-Json }
    return $null
}

# The state as an ordered hashtable (Windows PowerShell 5.1 has no -AsHashtable).
function Read-StateHash {
    $o = Read-State
    if (-not $o) { return $null }
    $h = [ordered]@{}
    foreach ($p in $o.PSObject.Properties) {
        $v = $p.Value
        if ($v -is [Management.Automation.PSCustomObject]) {
            $n = [ordered]@{}; foreach ($q in $v.PSObject.Properties) { $n[$q.Name] = $q.Value }; $v = $n
        } elseif ($v -is [array]) {
            $v = @($v | ForEach-Object { if ($_ -is [Management.Automation.PSCustomObject]) { $n = [ordered]@{}; foreach ($q in $_.PSObject.Properties) { $n[$q.Name] = $q.Value }; $n } else { $_ } })
        }
        $h[$p.Name] = $v
    }
    if (-not $h.Contains('acl')) { $h.acl = @() }
    if (-not $h.Contains('groups')) { $h.groups = @() }
    return $h
}

function Save-State($state) {
    New-Item -ItemType Directory -Force $G6eData | Out-Null
    $state | ConvertTo-Json -Depth 5 | Set-Content -Encoding UTF8 $G6eState
}

# The autologon password lives as the LSA secret DefaultPassword, the way Sysinternals Autologon
# stores it (never in the registry as plain text). Only administrators and SYSTEM can read it.
Add-Type -Language CSharp -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class G6eLsa {
    [StructLayout(LayoutKind.Sequential)] struct LSA_UNICODE_STRING { public ushort Length; public ushort MaximumLength; public IntPtr Buffer; }
    [StructLayout(LayoutKind.Sequential)] struct LSA_OBJECT_ATTRIBUTES { public int Length; public IntPtr RootDirectory; public IntPtr ObjectName; public uint Attributes; public IntPtr SecurityDescriptor; public IntPtr SecurityQualityOfService; }
    [DllImport("advapi32.dll")] static extern uint LsaOpenPolicy(IntPtr system, ref LSA_OBJECT_ATTRIBUTES attrs, uint access, out IntPtr handle);
    [DllImport("advapi32.dll")] static extern uint LsaStorePrivateData(IntPtr policy, ref LSA_UNICODE_STRING key, IntPtr data);
    [DllImport("advapi32.dll")] static extern uint LsaRetrievePrivateData(IntPtr policy, ref LSA_UNICODE_STRING key, out IntPtr data);
    [DllImport("advapi32.dll")] static extern uint LsaFreeMemory(IntPtr buffer);
    [DllImport("advapi32.dll")] static extern uint LsaClose(IntPtr handle);
    [DllImport("advapi32.dll")] static extern uint LsaNtStatusToWinError(uint status);
    static LSA_UNICODE_STRING Str(string s) {
        var u = new LSA_UNICODE_STRING();
        u.Buffer = Marshal.StringToHGlobalUni(s);
        u.Length = (ushort)(s.Length * 2);
        u.MaximumLength = (ushort)(s.Length * 2 + 2);
        return u;
    }
    static IntPtr Open() {
        var a = new LSA_OBJECT_ATTRIBUTES(); a.Length = Marshal.SizeOf(a);
        IntPtr h; uint st = LsaOpenPolicy(IntPtr.Zero, ref a, 0x00000F0FFF, out h);
        if (st != 0) throw new System.ComponentModel.Win32Exception((int)LsaNtStatusToWinError(st));
        return h;
    }
    // value == null removes the secret.
    public static void Store(string value) {
        IntPtr h = Open();
        var key = Str("DefaultPassword");
        IntPtr data = IntPtr.Zero; LSA_UNICODE_STRING v = new LSA_UNICODE_STRING(); IntPtr pv = IntPtr.Zero;
        try {
            if (value != null) { v = Str(value); pv = Marshal.AllocHGlobal(Marshal.SizeOf(v)); Marshal.StructureToPtr(v, pv, false); }
            uint st = LsaStorePrivateData(h, ref key, pv);
            if (st != 0 && value != null) throw new System.ComponentModel.Win32Exception((int)LsaNtStatusToWinError(st));
        } finally {
            if (v.Buffer != IntPtr.Zero) { Marshal.FreeHGlobal(v.Buffer); }
            if (pv != IntPtr.Zero) Marshal.FreeHGlobal(pv);
            Marshal.FreeHGlobal(key.Buffer); LsaClose(h);
        }
    }
    public static bool Exists() {
        IntPtr h = Open(); var key = Str("DefaultPassword"); IntPtr data;
        try { uint st = LsaRetrievePrivateData(h, ref key, out data); if (st == 0 && data != IntPtr.Zero) { LsaFreeMemory(data); return true; } return false; }
        finally { Marshal.FreeHGlobal(key.Buffer); LsaClose(h); }
    }
}
'@

function Get-ProfileHivePath($sid) {
    $p = Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\$sid" -ErrorAction SilentlyContinue
    if ($p) { return Join-Path $p.ProfileImagePath 'NTUSER.DAT' }
    return $null
}

# Runs $action with the user's registry hive loaded under HKU\G6eConsola (or its live hive if signed in).
function Invoke-WithUserHive($sid, [scriptblock]$action) {
    if (Test-Path "Registry::HKEY_USERS\$sid") { & $action "Registry::HKEY_USERS\$sid"; return }
    $hive = Get-ProfileHivePath $sid
    if (-not $hive -or -not (Test-Path $hive)) { throw 'La cuenta Consola todavía no tiene perfil de usuario.' }
    & reg.exe load 'HKU\G6eConsola' "$hive" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'No se pudo abrir el registro de la cuenta Consola.' }
    try { & $action 'Registry::HKEY_USERS\G6eConsola' }
    finally {
        [GC]::Collect(); [GC]::WaitForPendingFinalizers(); Start-Sleep -Milliseconds 300
        & reg.exe unload 'HKU\G6eConsola' | Out-Null
    }
}
