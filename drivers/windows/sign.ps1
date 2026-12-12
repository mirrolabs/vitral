# SPDX-License-Identifier: AGPL-3.0-only
# Signs Vitral's display driver for this computer only, as an administrator,
# before it is installed (docs/windows.md, "The display driver").
#
# A code-signing certificate is made here, signs the driver's files in
# -Package (a copy the caller made), and its public half is trusted by this
# computer. Its private key is then deleted: nothing else can ever be signed
# with it, here or anywhere. A display driver runs in user mode, so Windows
# installs it with a signature this computer trusts; it needs no signature
# from elsewhere.
#
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File sign.ps1 -Package <folder>

param([Parameter(Mandatory = $true)][string]$Package)

$ErrorActionPreference = 'Stop'
$subject = 'CN=Vitral display driver (this computer only)'
$marker = 'Vitral display driver'
$record = 'HKLM:\SOFTWARE\Vitral'

$files = @('VitralDisplay.dll', 'VitralDisplay.cat') | ForEach-Object { Join-Path $Package $_ }
foreach ($file in $files) {
    if (-not (Test-Path $file)) { throw "missing $file" }
}

# Certificates of earlier installs: only their public halves are left.
foreach ($store in 'Root', 'TrustedPublisher') {
    Get-ChildItem "Cert:\LocalMachine\$store" |
        Where-Object { $_.Subject -eq $subject } |
        Remove-Item
}

$cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $subject `
    -CertStoreLocation 'Cert:\LocalMachine\My' -KeyExportPolicy NonExportable `
    -KeyUsage DigitalSignature -HashAlgorithm SHA256 -NotAfter (Get-Date).AddYears(30)
try {
    foreach ($file in $files) {
        $signed = Set-AuthenticodeSignature -FilePath $file -Certificate $cert -HashAlgorithm SHA256
        # Not yet trusted, so not 'Valid': any other status is a failure.
        if ($signed.Status -ne 'Valid' -and $signed.Status -ne 'UnknownError') {
            throw "could not sign ${file}: $($signed.StatusMessage)"
        }
    }
    # Keep the exported certificate inside the administrator-only staging folder
    # ($Package) so an unprivileged process cannot race-swap it before import.
    $public = Join-Path $Package ("vitral-display-{0}.cer" -f [guid]::NewGuid())
    try {
        Export-Certificate -Cert $cert -FilePath $public -Type CERT | Out-Null
        foreach ($store in 'Root', 'TrustedPublisher') {
            $trusted = Import-Certificate -FilePath $public -CertStoreLocation "Cert:\LocalMachine\$store"
            # Named in the store, which only administrators change, so that
            # removing Vitral (uninstall.ps1) removes this certificate and no
            # other. Without the name, uninstall.ps1 still finds it by its
            # exact subject and issuer.
            try {
                $trusted.FriendlyName = $marker
            } catch {
                Write-Output "the certificate in $store could not be named: $($_.Exception.Message)"
            }
        }
        # Recorded too for uninstall.ps1, where security software allows it.
        # Some refuse the key even to an administrator; the name above is enough.
        try {
            if (-not (Test-Path $record)) { New-Item -Path $record | Out-Null }
            Set-ItemProperty -Path $record -Name 'DriverCertificate' -Value $cert.Thumbprint
        } catch {
            Write-Output "the certificate could not be recorded in ${record}: $($_.Exception.Message)"
        }
    } finally {
        Remove-Item -Force -ErrorAction SilentlyContinue $public
    }
} finally {
    # The private key goes, whatever happened.
    Remove-Item -Path $cert.PSPath -DeleteKey
}

foreach ($file in $files) {
    $check = Get-AuthenticodeSignature -FilePath $file
    if ($check.Status -ne 'Valid') {
        throw "the signature of $file is not trusted: $($check.StatusMessage)"
    }
}
Write-Output 'signed'
