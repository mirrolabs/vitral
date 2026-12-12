# SPDX-License-Identifier: AGPL-3.0-only
# Installs Vitral's display driver from -Package and checks it, as an
# administrator on a computer where it may be installed and removed, such as
# a continuous-integration runner (.github/workflows/driver.yml):
#   - it is signed for this computer (sign.ps1) and installed, while the
#     record of its certificate (HKLM\SOFTWARE\Vitral) is refused, as some
#     security software refuses it;
#   - its device works, and its interface answers the protocol (control.h);
#   - displays are added, found again by their identifier, and removed;
#   - with one display still connected and 212 firewall rules made as copies
#     of Vitral in many folders leave them, the driver is removed as
#     `vitral-windows --uninstall` does (uninstall.ps1), within 2 minutes, and
#     its device, package, certificate, record and the firewall's rules for
#     Vitral's programs are gone, while a rule for another program stays.
#
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File test.ps1 -Package <folder>

param([Parameter(Mandatory = $true)][string]$Package)

$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path

$system = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$subject = 'CN=Vitral display driver (this computer only)'

# The record of the certificate refused even to administrators, as some
# security software does: signing goes on, and the certificate is named.
$record = 'HKLM:\SOFTWARE\Vitral'
$key = New-Item -Path $record -Force
$acl = Get-Acl -Path $key.PSPath
$administrators = New-Object System.Security.Principal.SecurityIdentifier('S-1-5-32-544')
$acl.AddAccessRule((New-Object System.Security.AccessControl.RegistryAccessRule(
    $administrators, 'SetValue, CreateSubKey', 'Deny')))
Set-Acl -Path $key.PSPath -AclObject $acl

$work = Join-Path $env:TEMP ("vitral-display-test-{0}" -f [guid]::NewGuid())
Copy-Item -Recurse $Package $work
# Signed as `vitral-windows --install-driver` does, by the system's PowerShell.
& $system -NoProfile -NonInteractive -ExecutionPolicy Bypass -File (Join-Path $here 'sign.ps1') -Package $work
if ($LASTEXITCODE -ne 0) { throw "sign.ps1 failed ($LASTEXITCODE)" }
if ((Get-ItemProperty -Path $record).DriverCertificate) { throw 'the refused record was written' }
$named = @(Get-ChildItem 'Cert:\LocalMachine\Root' |
    Where-Object { $_.Subject -ceq $subject -and $_.FriendlyName -ceq 'Vitral display driver' })
if ($named.Count -ne 1) { throw "$($named.Count) certificates named as sign.ps1 names them" }
Write-Output 'signed with the record refused; the certificate is named'
# Security software refuses to create the key at all: none is left for
# uninstall.ps1, which finds the certificate by its name.
# The deny rule goes first, through a handle that only changes permissions
# (the registry drive opens keys to write values, which the rule denies).
$handle = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey('SOFTWARE\Vitral',
    [Microsoft.Win32.RegistryKeyPermissionCheck]::ReadWriteSubTree,
    [System.Security.AccessControl.RegistryRights]'ReadPermissions, ChangePermissions')
$granted = $handle.GetAccessControl()
$granted.RemoveAccessRule((New-Object System.Security.AccessControl.RegistryAccessRule(
    $administrators, 'SetValue, CreateSubKey', 'Deny'))) | Out-Null
$handle.SetAccessControl($granted)
$handle.Dispose()
Remove-Item -Path $record -Recurse

$devcon = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\Tools" -Recurse -Filter devcon.exe |
    Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -First 1
if (-not $devcon) { throw 'devcon.exe not found in the Windows Driver Kit' }
& $devcon.FullName install (Join-Path $work 'VitralDisplay.inf') 'Root\VitralDisplay'
if ($LASTEXITCODE -gt 1) { throw "devcon install failed ($LASTEXITCODE)" }

$device = $null
foreach ($try in 1..30) {
    $device = Get-PnpDevice -Class Display -ErrorAction SilentlyContinue |
        Where-Object { $_.FriendlyName -eq 'Vitral display adapter' } | Select-Object -First 1
    if ($device -and $device.Status -eq 'OK') { break }
    Start-Sleep -Seconds 1
}
if (-not $device -or $device.Status -ne 'OK') {
    Get-PnpDevice -Class Display | Format-Table -AutoSize | Out-String | Write-Output
    throw 'the Vitral display adapter is not working'
}
Write-Output "device: $($device.InstanceId) $($device.Status)"

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

public static class VitralDisplay {
    static readonly Guid Interface = new Guid("3a9d1c4e-6b2f-4e07-9d58-1f6c2a7b8e41");

    static uint Ioctl(uint n) { return (0x22u << 16) | ((0x900u + n) << 2); }

    [DllImport("cfgmgr32.dll", CharSet = CharSet.Unicode)]
    static extern int CM_Get_Device_Interface_List_SizeW(out int length, ref Guid guid, string device, int flags);
    [DllImport("cfgmgr32.dll", CharSet = CharSet.Unicode)]
    static extern int CM_Get_Device_Interface_ListW(ref Guid guid, string device, char[] buffer, int length, int flags);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern SafeFileHandle CreateFileW(string name, uint access, uint share, IntPtr security, uint creation, uint flags, IntPtr template);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool DeviceIoControl(SafeFileHandle device, uint code, byte[] input, int inputLength, byte[] output, int outputLength, out int returned, IntPtr overlapped);

    public static SafeFileHandle Open() {
        Guid guid = Interface;
        int length;
        if (CM_Get_Device_Interface_List_SizeW(out length, ref guid, null, 0) != 0 || length <= 1)
            throw new Exception("no Vitral display interface");
        char[] list = new char[length];
        if (CM_Get_Device_Interface_ListW(ref guid, null, list, length, 0) != 0)
            throw new Exception("cannot list the Vitral display interface");
        string path = new string(list).Split('\0')[0];
        SafeFileHandle handle = CreateFileW(path, 0xC0000000, 3, IntPtr.Zero, 3, 0, IntPtr.Zero);
        if (handle.IsInvalid) throw new Exception("cannot open " + path + ": " + Marshal.GetLastWin32Error());
        return handle;
    }

    // The Windows error of a failed call, or 0.
    static int Call(SafeFileHandle device, uint n, byte[] input, byte[] output) {
        int returned;
        bool ok = DeviceIoControl(device, Ioctl(n), input, input == null ? 0 : input.Length,
            output, output == null ? 0 : output.Length, out returned, IntPtr.Zero);
        return ok ? 0 : Marshal.GetLastWin32Error();
    }

    public static uint Protocol(SafeFileHandle device) {
        byte[] output = new byte[4];
        int error = Call(device, 0, null, output);
        if (error != 0) throw new Exception("protocol: error " + error);
        return BitConverter.ToUInt32(output, 0);
    }

    // Adds a display; returns its target and whether it existed.
    public static uint[] Add(SafeFileHandle device, Guid id, uint width, uint height, uint refresh, string name) {
        byte[] input = new byte[44];
        Array.Copy(id.ToByteArray(), 0, input, 0, 16);
        Array.Copy(BitConverter.GetBytes(width), 0, input, 16, 4);
        Array.Copy(BitConverter.GetBytes(height), 0, input, 20, 4);
        Array.Copy(BitConverter.GetBytes(refresh), 0, input, 24, 4);
        byte[] text = System.Text.Encoding.ASCII.GetBytes(name);
        Array.Copy(text, 0, input, 28, Math.Min(text.Length, 15));
        byte[] output = new byte[16];
        int error = Call(device, 1, input, output);
        if (error != 0) throw new Exception("add: error " + error);
        return new uint[] { BitConverter.ToUInt32(output, 8), BitConverter.ToUInt32(output, 12) };
    }

    public static int Remove(SafeFileHandle device, Guid id) {
        return Call(device, 2, id.ToByteArray(), null);
    }

    public static int RemoveAll(SafeFileHandle device) {
        return Call(device, 3, null, null);
    }
}
'@

$handle = [VitralDisplay]::Open()
try {
    $protocol = [VitralDisplay]::Protocol($handle)
    if ($protocol -ne 2) { throw "protocol $protocol, not 2" }
    $first = [guid]::NewGuid()
    $second = [guid]::NewGuid()
    $added = [VitralDisplay]::Add($handle, $first, 2400, 1080, 60, 'Phone')
    Write-Output "first display: target $($added[0]), existed $($added[1])"
    if ($added[1] -ne 0) { throw 'a new display was said to exist' }
    $again = [VitralDisplay]::Add($handle, $first, 2400, 1080, 60, 'Phone')
    if ($again[1] -ne 1 -or $again[0] -ne $added[0]) { throw 'the same display was not found again' }
    $other = [VitralDisplay]::Add($handle, $second, 2560, 1600, 120, 'Tablet')
    Write-Output "second display: target $($other[0])"
    if ($other[0] -eq $added[0]) { throw 'two displays share a target' }
    try {
        [VitralDisplay]::Add($handle, [guid]::NewGuid(), 100, 100, 60, 'Too small') | Out-Null
        throw 'a display too small was added'
    } catch [System.Management.Automation.MethodInvocationException] {
        Write-Output 'a display too small is refused'
    }
    Start-Sleep -Seconds 2
    if ([VitralDisplay]::Remove($handle, $first) -ne 0) { throw 'the first display was not removed' }
    if ([VitralDisplay]::Remove($handle, $first) -eq 0) { throw 'a display was removed twice' }
    if ([VitralDisplay]::RemoveAll($handle) -ne 0) { throw 'the displays were not all removed' }
    # One display added, removed and added again: no connector is held up.
    foreach ($round in 1..5) {
        [VitralDisplay]::Add($handle, $first, 1920, 1080, 60, 'Again') | Out-Null
        if ([VitralDisplay]::Remove($handle, $first) -ne 0) { throw "round ${round}: not removed" }
    }
    Write-Output 'displays added and removed'
    # Left connected while the driver is removed, as when Vitral is removed
    # while it shares a screen: the system then gives no unassign for it, and
    # its swapchain worker is stopped as the device goes (driver.cpp).
    [VitralDisplay]::Add($handle, $second, 2560, 1600, 60, 'Left') | Out-Null
    Start-Sleep -Seconds 2
    Write-Output 'a display is connected'
} finally {
    $handle.Dispose()
}

$device = Get-PnpDevice -InstanceId $device.InstanceId
if ($device.Status -ne 'OK') { throw "the adapter stopped: $($device.Status)" }
Write-Output 'the display driver works'

# Firewall rules as copies of Vitral unzipped in many folders leave them:
# Vitral's own and those Windows' prompts make, under each of their names,
# for a different program path each; one more for this copy's sender under
# another name, removed by path; and one rule that is not Vitral's, kept.
$netsh = Join-Path $env:SystemRoot 'System32\netsh.exe'
$ruleNames = @('Vitral (vitral-windows)', 'vitral-windows', 'vitral-windows.exe',
    'Vitral (vitral-receiver)', 'vitral-receiver', 'vitral-receiver.exe')
$copies = 35
$made = [Diagnostics.Stopwatch]::StartNew()
foreach ($name in $ruleNames) {
    $exe = if ($name -match 'receiver') { 'vitral-receiver.exe' } else { 'vitral-windows.exe' }
    foreach ($copy in 1..$copies) {
        & $netsh advfirewall firewall add rule "name=$name" dir=in action=allow `
            "program=C:\Vitral copies\$copy\$exe" enable=yes profile=private | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "netsh could not add a rule named $name ($LASTEXITCODE)" }
    }
}
$folder = 'C:\Vitral this copy'
$byPath = 'Vitral sender (test)'
$other = 'Not Vitral (test)'
foreach ($rule in @(@($byPath, 'block', "$folder\vitral-windows.exe"),
        @($other, 'allow', 'C:\Elsewhere\vitral-like.exe'))) {
    & $netsh advfirewall firewall add rule "name=$($rule[0])" dir=in "action=$($rule[1])" `
        "program=$($rule[2])" enable=yes | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "netsh could not add the rule $($rule[0]) ($LASTEXITCODE)" }
    & $netsh advfirewall firewall show rule "name=$($rule[0])" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "the rule $($rule[0]) was not made" }
}
Write-Output ("{0} firewall rules made in {1:N1} s" -f ($ruleNames.Count * $copies + 2), $made.Elapsed.TotalSeconds)

# Removed as `vitral-windows --uninstall` does, by the system's PowerShell
# with the folder of the copy, within the time it allows (uninstall.rs),
# and nothing of it is left.
$limit = 120
$start = New-Object System.Diagnostics.ProcessStartInfo $system
$start.Arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "{0}" -Folder "{1}"' -f
    (Join-Path $here 'uninstall.ps1'), $folder
$start.UseShellExecute = $false
$start.RedirectStandardOutput = $true
$start.RedirectStandardError = $true
# Windows PowerShell finds its own modules, as when vitral-windows starts it;
# PowerShell 7's module path would hide its certificate drive.
$start.EnvironmentVariables.Remove('PSModulePath')
$took = [Diagnostics.Stopwatch]::StartNew()
$process = [Diagnostics.Process]::Start($start)
$said = $process.StandardOutput.ReadToEndAsync()
$errors = $process.StandardError.ReadToEndAsync()
if (-not $process.WaitForExit($limit * 1000)) {
    $process.Kill()
    $process.WaitForExit()
    Write-Output ($said.Result + $errors.Result)
    throw "uninstall.ps1 did not end within $limit s"
}
$process.WaitForExit()
Write-Output $said.Result
if ($errors.Result.Trim()) { Write-Output "errors: $($errors.Result)" }
$code = $process.ExitCode
Write-Output ("uninstall.ps1 exit code: {0}, in {1:N1} s" -f $code, $took.Elapsed.TotalSeconds)
foreach ($name in $ruleNames + $byPath) {
    & $netsh advfirewall firewall show rule "name=$name" | Out-Null
    if ($LASTEXITCODE -eq 0) { throw "firewall rules named $name are left" }
}
& $netsh advfirewall firewall show rule "name=$other" | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'a firewall rule that is not Vitral''s was removed' }
& $netsh advfirewall firewall delete rule "name=$other" | Out-Null
Write-Output 'the firewall rules for Vitral''s programs are removed, and no other'
$left = @(Get-PnpDevice -ErrorAction SilentlyContinue | Where-Object { $_.HardwareID -contains 'Root\VitralDisplay' })
foreach ($each in $left) {
    $problem = (Get-PnpDeviceProperty -InstanceId $each.InstanceId -KeyName DEVPKEY_Device_ProblemCode -ErrorAction SilentlyContinue).Data
    Write-Output "left: $($each.InstanceId) $($each.Status), problem code $problem"
}
if ($code -ne 0 -and $code -ne 3010) { throw "uninstall.ps1 failed ($code)" }
if ($left.Count -gt 0) { throw 'the adapter is still there' }
$stored = Get-WindowsDriver -Online | Where-Object { (Split-Path -Leaf $_.OriginalFileName) -eq 'VitralDisplay.inf' }
if ($stored) { throw "the driver package is still there: $($stored.Driver)" }
foreach ($store in 'Root', 'TrustedPublisher', 'My') {
    if (Get-ChildItem "Cert:\LocalMachine\$store" | Where-Object { $_.Subject -ceq $subject }) {
        throw "the certificate is still in $store"
    }
}
if (Test-Path 'HKLM:\SOFTWARE\Vitral') { throw 'the record of the certificate is still there' }
Write-Output 'the display driver is removed'
