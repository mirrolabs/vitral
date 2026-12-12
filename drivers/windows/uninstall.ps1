# SPDX-License-Identifier: AGPL-3.0-only
# Removes from this computer what Vitral installed on it, as an administrator
# (docs/windows.md, "Removing Vitral"); `vitral-windows --uninstall` runs it,
# and the application's "Remove Vitral from this computer" asks for that:
#   - the display adapter's devices (hardware ID Root\VitralDisplay);
#   - the driver package, from Windows' driver store;
#   - the certificate sign.ps1 made for this computer, from LocalMachine\Root,
#     TrustedPublisher and My: only one whose subject is exactly sign.ps1's,
#     and either whose thumbprint an earlier sign.ps1 recorded
#     (HKLM\SOFTWARE\Vitral, removed too), or that issued itself, as sign.ps1
#     makes them, with sign.ps1's friendly name or, where nothing was
#     recorded, with any;
#   - the firewall's rules for Vitral's programs, by name with netsh, whatever
#     folder they were made for: Vitral's own ("Vitral (vitral-windows)",
#     "Vitral (vitral-receiver)") and those Windows made when it asked the
#     user ("vitral-windows", "vitral-windows.exe", "vitral-receiver",
#     "vitral-receiver.exe"); then, by path, any other rule for the programs
#     of -Folder. The firewall's PowerShell cmdlets are not used: on some
#     computers they take minutes over a few hundred rules;
#   - the network policy that marks the sender's traffic for the Wi-Fi's
#     fast lane ("Vitral-vitral-windows").
# Each step goes on whatever the others did; each says what it removed.
# One removal runs at a time (the mutex Global\VitralUninstall); a second one
# ends at once with 1.
# Exit code: 0 when everything is gone, 3010 when Windows finishes after a
# restart, 1 when something could not be removed.
#
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File uninstall.ps1 [-Folder <Vitral's folder>]

param([string]$Folder = '')

$ErrorActionPreference = 'Continue'
$subject = 'CN=Vitral display driver (this computer only)'
$hardwareId = 'Root\VitralDisplay'
$record = 'HKLM:\SOFTWARE\Vitral'
$rules = @('Vitral (vitral-windows)', 'vitral-windows', 'vitral-windows.exe',
    'Vitral (vitral-receiver)', 'vitral-receiver', 'vitral-receiver.exe')
$programs = @('vitral-windows.exe', 'vitral-receiver.exe')
$marker = 'Vitral display driver'
$qos = 'Vitral-vitral-windows'
$pnputil = Join-Path $env:SystemRoot 'System32\pnputil.exe'
$netsh = Join-Path $env:SystemRoot 'System32\netsh.exe'

$script:failed = @()
$script:restart = $false

# One removal at a time; the mutex is released when this process ends.
$mutex = New-Object System.Threading.Mutex($false, 'Global\VitralUninstall')
try {
    $owned = $mutex.WaitOne(0)
} catch [System.Threading.AbandonedMutexException] {
    $owned = $true
}
if (-not $owned) {
    Write-Output 'another removal of Vitral is under way; try again once it ends'
    exit 1
}

function Invoke-Pnputil([string[]]$arguments, [string]$what) {
    $said = & $pnputil @arguments 2>&1 | Out-String
    switch ($LASTEXITCODE) {
        0 { Write-Output "removed $what" }
        3010 { Write-Output "removed $what (after a restart)"; $script:restart = $true }
        default {
            Write-Output "could not remove ${what}: $($said.Trim())"
            $script:failed += $what
        }
    }
}

# The driver packages, found before their devices go.
$packages = @()
$packages += @(Get-CimInstance Win32_PnPSignedDriver -ErrorAction SilentlyContinue |
    Where-Object { $_.HardWareID -eq $hardwareId } | ForEach-Object { $_.InfName })
try {
    $packages += @(Get-WindowsDriver -Online -ErrorAction Stop |
        Where-Object { (Split-Path -Leaf $_.OriginalFileName) -eq 'VitralDisplay.inf' } |
        ForEach-Object { $_.Driver })
} catch {
    Write-Output "the driver store could not be listed: $($_.Exception.Message)"
}
$packages = @($packages | Where-Object { $_ -match '^oem\d+\.inf$' } | Sort-Object -Unique)

# The devices.
$devices = @(Get-PnpDevice -ErrorAction SilentlyContinue |
    Where-Object { $_.HardwareID -contains $hardwareId })
foreach ($device in $devices) {
    Invoke-Pnputil @('/remove-device', $device.InstanceId) "the device $($device.InstanceId)"
}

# The driver packages.
foreach ($package in $packages) {
    Invoke-Pnputil @('/delete-driver', $package, '/uninstall', '/force') "the driver package $package"
}

# The certificate.
$recorded = @((Get-ItemProperty -Path $record -Name 'DriverCertificate' -ErrorAction SilentlyContinue).DriverCertificate |
    Where-Object { $_ })
foreach ($store in 'Root', 'TrustedPublisher', 'My') {
    try {
        $all = @(Get-ChildItem "Cert:\LocalMachine\$store" -ErrorAction Stop)
    } catch {
        Write-Output "could not list the certificates of LocalMachine\${store}: $($_.Exception.Message)"
        $script:failed += "certificates of $store"
        continue
    }
    $ours = @($all | Where-Object {
            $_.Subject -ceq $subject -and (
                $recorded -contains $_.Thumbprint -or (
                    $_.Issuer -ceq $subject -and
                    ($recorded.Count -eq 0 -or $_.FriendlyName -ceq $marker)))
        })
    foreach ($cert in @($all | Where-Object { $_.Subject -ceq $subject -and $ours -notcontains $_ })) {
        Write-Output ("left the certificate {0} in LocalMachine\{1}: issued by '{2}', named '{3}', not sign.ps1's" -f
            $cert.Thumbprint, $store, $cert.Issuer, $cert.FriendlyName)
    }
    foreach ($cert in $ours) {
        try {
            Remove-Item -Path $cert.PSPath -ErrorAction Stop
            Write-Output "removed the certificate $($cert.Thumbprint) from LocalMachine\$store"
        } catch {
            Write-Output "could not remove the certificate $($cert.Thumbprint): $($_.Exception.Message)"
            $script:failed += "certificate in $store"
        }
    }
}
if ($script:failed.Count -eq 0 -and (Test-Path $record)) {
    try {
        Remove-Item -Path $record -Recurse -ErrorAction Stop
        Write-Output "removed the record $record"
    } catch {
        # Only a thumbprint, of a certificate now gone: not a failure.
        Write-Output "left the record ${record}: $($_.Exception.Message)"
    }
}

# The firewall's rules, by name: one netsh call removes every rule of a
# name. netsh ends with 0 when it removed some and 1 when none matched; a
# name still shown afterwards is left.
foreach ($name in $rules) {
    $said = & $netsh advfirewall firewall delete rule "name=$name" 2>&1 | Out-String
    $removed = $LASTEXITCODE -eq 0
    & $netsh advfirewall firewall show rule "name=$name" 2>&1 | Out-Null
    if ($LASTEXITCODE -eq 0) {
        Write-Output "could not remove the firewall rules named ${name}: $($said.Trim())"
        $script:failed += "firewall rules named $name"
    } elseif ($removed) {
        Write-Output "removed the firewall rules named ${name}: $($said.Trim())"
    } else {
        Write-Output "no firewall rule named $name"
    }
}

# The firewall's other rules for the programs of this copy, by path.
if ($Folder) {
    foreach ($program in $programs) {
        $path = Join-Path $Folder $program
        $said = & $netsh advfirewall firewall delete rule name=all "program=$path" 2>&1 | Out-String
        if ($LASTEXITCODE -eq 0) {
            Write-Output "removed the firewall rules for ${path}: $($said.Trim())"
        } else {
            Write-Output "no other firewall rule for $path"
        }
    }
}

# The network policy.
$policy = $null
try {
    $policy = Get-NetQosPolicy -Name $qos -ErrorAction Stop
} catch {
    Write-Output "no network policy $qos"
}
if ($policy) {
    try {
        Remove-NetQosPolicy -Name $qos -Confirm:$false -ErrorAction Stop
        Write-Output "removed the network policy $qos"
    } catch {
        Write-Output "could not remove the network policy ${qos}: $($_.Exception.Message)"
        $script:failed += 'network policy'
    }
}

if ($script:failed.Count -gt 0) {
    Write-Output "left: $($script:failed -join ', ')"
    exit 1
}
if ($script:restart) { exit 3010 }
Write-Output 'Vitral is removed from this computer'
exit 0
