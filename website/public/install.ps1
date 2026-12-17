# SPDX-License-Identifier: AGPL-3.0-only
#
# Installs Vitral on Windows for the current user, without administrator rights:
#
#   irm https://vitral.sh/install.ps1 | iex
#
# What it does:
#   1. asks GitHub for the latest release of mirrolabs/vitral (while every
#      release is a pre-release, such as the beta, the newest one) and
#      downloads vitral-windows-x86_64.zip and its SHA-256 from it;
#   2. checks the SHA-256 and, if cosign.exe is on the PATH, the package's
#      Sigstore signature (that Vitral's release workflow signed it, for that
#      release), and stops, changing nothing, if either does not match;
#   3. closes Vitral if it is running and puts the new version in
#      %LOCALAPPDATA%\Programs\Vitral, in place of the previous one;
#   4. adds Vitral to the Start menu (and to the desktop, if you say so);
#   5. opens Vitral.
#
# It connects to GitHub only (api.github.com, github.com, and the host GitHub
# keeps release files on, objects.githubusercontent.com or
# release-assets.githubusercontent.com), and cosign, if installed, to
# Sigstore, and sends nothing about you or this computer.
#
# Files downloaded by a script carry no Mark-of-the-Web, so Windows
# SmartScreen does not ask before Vitral opens. That is why this script checks
# the SHA-256 itself. The fixed folder also keeps Windows' firewall from asking
# again for each new copy of Vitral.
#
# To uninstall (runs `vitral-windows.exe --uninstall`, as an administrator
# where what Vitral added takes one to remove, then deletes the folder and the
# shortcuts):
#
#   & ([scriptblock]::Create((irm https://vitral.sh/install.ps1))) -Uninstall

param([switch]$Uninstall)

& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'   # a progress bar slows downloads down
    [Net.ServicePointManager]::SecurityProtocol =
        [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $Asset = 'vitral-windows-x86_64.zip'
    $Dir = Join-Path $env:LOCALAPPDATA 'Programs\Vitral'
    $StartMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Vitral.lnk'
    $Desktop = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Vitral.lnk'
    $Uninstaller = '& ([scriptblock]::Create((irm https://vitral.sh/install.ps1))) -Uninstall'
    # GitHub, unless the tests point the script at a server of their own.
    $Server = $env:VITRAL_INSTALL_TEST_SERVER
    if ($Server) {
        $Api = "$Server/repos/mirrolabs/vitral/releases"
        $Downloads = "$Server/mirrolabs/vitral/releases/download/"
    } else {
        $Api = 'https://api.github.com/repos/mirrolabs/vitral/releases'
        $Downloads = 'https://github.com/mirrolabs/vitral/releases/download/'
    }
    # Who signs the packages: Vitral's release workflow, for the release's tag
    # (.github/workflows/release.yml), as GitHub Actions' OpenID Connect
    # issuer vouches to Sigstore.
    $Signer = 'https://github.com/mirrolabs/vitral/.github/workflows/release.yml@refs/tags/'
    $Issuer = 'https://token.actions.githubusercontent.com'

    # Closes the Vitral programs that run from the install folder: asks each
    # window to close, waits a little, then ends what is left.
    function Stop-Vitral {
        $running = Get-Process -Name vitral, vitral-windows, vitral-receiver -ErrorAction SilentlyContinue |
            Where-Object { $_.Path -and $_.Path.StartsWith($Dir, 'OrdinalIgnoreCase') }
        if (-not $running) { return }
        Write-Host 'Closing Vitral...'
        $running | ForEach-Object { [void]$_.CloseMainWindow() }
        $running | Wait-Process -Timeout 10 -ErrorAction SilentlyContinue
        $running | Where-Object { -not $_.HasExited } | Stop-Process -Force
    }

    function New-Shortcut([string]$Path) {
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut($Path)
        $link.TargetPath = Join-Path $Dir 'vitral.exe'
        $link.WorkingDirectory = $Dir
        $link.Description = 'Vitral: more screens'
        $link.Save()
    }

    function Get-File([string]$Url, [string]$OutFile) {
        if (-not $Url.StartsWith($Downloads)) { throw "Unexpected download address: $Url" }
        Invoke-WebRequest -Uri $Url -OutFile $OutFile -UseBasicParsing
    }

    # Runs `$Program --uninstall` and returns its exit code, or $null if
    # Windows' permission is refused. It runs as the user first, which is
    # enough where Vitral added nothing that takes an administrator to
    # remove, then, if that fails, as an administrator, whom Windows asks
    # for. Outside Windows (the installers' tests, under PowerShell 7) it
    # runs once, as it is.
    function Invoke-Removal([string]$Program) {
        if ([Environment]::OSVersion.Platform -ne 'Win32NT') {
            & $Program --uninstall | Out-Host
            return $LASTEXITCODE
        }
        $process = Start-Process -FilePath $Program -ArgumentList '--uninstall' -Wait -PassThru -WindowStyle Hidden
        if ($process.ExitCode -in 0, 3010) { return $process.ExitCode }
        Write-Host 'Removing the display driver and the firewall rules takes an administrator; Windows asks for permission...'
        try {
            $process = Start-Process -FilePath $Program -ArgumentList '--uninstall' -Verb RunAs -Wait -PassThru -WindowStyle Hidden
        } catch {
            return $null
        }
        $process.ExitCode
    }

    if ($Uninstall) {
        Stop-Vitral
        $windowsSender = Join-Path $Dir 'vitral-windows.exe'
        if (Test-Path $windowsSender) {
            # Removes what Vitral added to Windows: its display driver and its
            # firewall rules. The folder stays until that is done, so that
            # this can run again.
            Write-Host 'Removing what Vitral added to Windows...'
            $code = Invoke-Removal $windowsSender
            if ($null -eq $code) {
                throw "Windows' permission was not given, so the display driver and the firewall rules stay, and so does $Dir. Run this again and allow it, or delete $Dir to leave them."
            }
            if ($code -eq 3010) {
                Write-Host 'Windows finishes removing the display driver after a restart.'
            } elseif ($code -ne 0) {
                $log = "$env:ProgramData\Vitral\vitral-windows-admin.log"
                throw "Not everything Vitral added to Windows could be removed (code $code), so $Dir stays; $log says what is left. Run this again."
            }
        }
        Remove-Item $Dir, $StartMenu, $Desktop -Recurse -Force -ErrorAction SilentlyContinue
        if (Test-Path $Dir) { throw "Could not delete $Dir; close what runs from it and run this again." }
        Write-Host "Vitral is uninstalled: $Dir and its shortcuts are deleted."
        Write-Host "Your settings and paired devices stay in $env:APPDATA\Vitral and $env:LOCALAPPDATA\Vitral;"
        Write-Host 'delete those folders too to forget them.'
        return
    }

    Write-Host 'Looking for the latest Vitral...'
    # The latest release leaves pre-releases out; the list of releases, newest
    # first, has them.
    try {
        $release = Invoke-RestMethod -Uri "$Api/latest" -UseBasicParsing
    } catch {
        try {
            $release = @(Invoke-RestMethod -Uri "$Api`?per_page=1" -UseBasicParsing)[0]
        } catch {
            throw "Could not reach GitHub, or Vitral has no release there yet ($($_.Exception.Message))."
        }
    }
    if (-not $release -or -not $release.tag_name) { throw 'Vitral has no release on GitHub yet.' }
    $zipAsset = $release.assets | Where-Object name -EQ $Asset
    $sumAsset = $release.assets | Where-Object name -EQ "$Asset.sha256"
    if (-not $sumAsset) { $sumAsset = $release.assets | Where-Object name -EQ 'SHA256SUMS' }
    if (-not $zipAsset -or -not $sumAsset) {
        throw "Release $($release.tag_name) has no $Asset with its SHA-256."
    }

    $temp = Join-Path ([IO.Path]::GetTempPath()) "vitral-install-$PID"
    New-Item -ItemType Directory -Force $temp | Out-Null
    try {
        Write-Host "Downloading Vitral $($release.tag_name)..."
        $zip = Join-Path $temp $Asset
        Get-File $zipAsset.browser_download_url $zip
        Get-File $sumAsset.browser_download_url (Join-Path $temp 'sums')

        # The SHA-256 is the first word of the line that names the file, or of
        # the only line of a .sha256 file.
        $expected = Get-Content (Join-Path $temp 'sums') | ForEach-Object {
            $words = -split $_
            if ($words.Count -eq 1 -or ($words.Count -ge 2 -and $words[1].TrimStart('*') -eq $Asset)) { $words[0] }
        } | Select-Object -First 1
        $actual = (Get-FileHash $zip -Algorithm SHA256).Hash
        if ($expected -notmatch '^[0-9a-fA-F]{64}$' -or $actual -ne $expected) {
            throw "The download does not match its SHA-256 (expected $expected, got $actual). Nothing was installed; please try again later."
        }
        Write-Host "SHA-256 checked: $actual"

        # The Sigstore signature, where cosign is installed; without it the
        # SHA-256 alone is checked.
        $cosign = Get-Command cosign -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        if (-not $cosign) {
            Write-Host 'Note: cosign is not installed, so the Sigstore signature was not checked (the SHA-256 was).'
        } else {
            $bundleAsset = $release.assets | Where-Object name -EQ "$Asset.sigstore.json"
            if (-not $bundleAsset) {
                throw "Release $($release.tag_name) has no Sigstore signature ($Asset.sigstore.json) for cosign to check."
            }
            $bundle = Join-Path $temp "$Asset.sigstore.json"
            Get-File $bundleAsset.browser_download_url $bundle
            # cosign reports on stderr, which Windows PowerShell 5.1 would turn
            # into terminating errors under 'Stop'; its exit code decides.
            $ErrorActionPreference = 'Continue'
            try {
                $output = & $cosign.Source verify-blob --bundle $bundle `
                    --certificate-identity "$Signer$($release.tag_name)" --certificate-oidc-issuer $Issuer $zip 2>&1
                $verified = $LASTEXITCODE -eq 0
            } finally {
                $ErrorActionPreference = 'Stop'
            }
            if (-not $verified) {
                $output | ForEach-Object { Write-Host "  $_" }
                throw "The download's Sigstore signature does not check out. Nothing was installed; please try again later."
            }
            Write-Host "Sigstore signature checked: signed by Vitral's release workflow for $($release.tag_name)"
        }

        # Unpacks beside the install folder, then swaps the folders, so that a
        # failure leaves the previous version as it was.
        $new = "$Dir.new"
        $old = "$Dir.old"
        Remove-Item $new, $old -Recurse -Force -ErrorAction SilentlyContinue
        Expand-Archive -Path $zip -DestinationPath $new
        if (-not (Test-Path (Join-Path $new 'vitral\vitral.exe'))) { throw "$Asset does not hold vitral\vitral.exe." }
        Stop-Vitral
        if (Test-Path $Dir) {
            try { Rename-Item $Dir 'Vitral.old' } catch { throw "Could not replace $Dir; close Vitral and try again." }
        }
        try {
            Move-Item (Join-Path $new 'vitral') $Dir
        } catch {
            if (Test-Path $old) { Rename-Item $old 'Vitral' }
            throw
        }
        Remove-Item $new, $old -Recurse -Force -ErrorAction SilentlyContinue
    } finally {
        Remove-Item $temp -Recurse -Force -ErrorAction SilentlyContinue
    }

    New-Shortcut $StartMenu
    $interactive = [Environment]::UserInteractive -and -not [Console]::IsInputRedirected
    if (-not (Test-Path $Desktop) -and $interactive) {
        if ((Read-Host 'Add Vitral to the desktop too? [y/N]') -match '^(y|yes)$') { New-Shortcut $Desktop }
    }

    Write-Host ''
    Write-Host "Vitral $($release.tag_name) is installed in $Dir"
    Write-Host 'Open it from the Start menu: Vitral. Opening it now...'
    Write-Host "To uninstall: $Uninstaller"
    Start-Process -FilePath (Join-Path $Dir 'vitral.exe') -WorkingDirectory $Dir
}
