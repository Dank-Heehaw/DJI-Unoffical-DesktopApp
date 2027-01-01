# Bind inbox winusb.sys to USB\VID_2CA3&PID_4011&MI_06. Run elevated.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$log = Join-Path $root 'install-log.txt'
function Say($msg) {
    $line = "$(Get-Date -Format 'HH:mm:ss') $msg"
    Add-Content -LiteralPath $log -Value $line
    Write-Host $line
}
Set-Content -LiteralPath $log -Value "install started"

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Say "ERROR not administrator"
    exit 1
}

$subject = 'CN=DJI Mic Desktop WinUSB'
$cert = Get-ChildItem Cert:\LocalMachine\My |
    Where-Object { $_.Subject -eq $subject -and $_.HasPrivateKey } |
    Sort-Object NotAfter -Descending |
    Select-Object -First 1
if (-not $cert) {
    $cert = New-SelfSignedCertificate -Type Custom -Subject $subject `
        -KeyUsage DigitalSignature -KeyAlgorithm RSA -KeyLength 2048 `
        -CertStoreLocation 'Cert:\LocalMachine\My' `
        -NotAfter (Get-Date).AddYears(5) `
        -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3')
    Say "created cert $($cert.Thumbprint)"
} else {
    Say "reusing cert $($cert.Thumbprint)"
}

$cer = Join-Path $env:TEMP 'djimic-desktop-winusb.cer'
Export-Certificate -Cert $cert -FilePath $cer -Type CERT | Out-Null
foreach ($store in @('Cert:\LocalMachine\Root', 'Cert:\LocalMachine\TrustedPublisher')) {
    Import-Certificate -FilePath $cer -CertStoreLocation $store | Out-Null
    Say "trusted in $store"
}

$pkg = Join-Path $env:TEMP 'djimic-desktop-winusb'
if (Test-Path $pkg) { Remove-Item -LiteralPath $pkg -Recurse -Force }
New-Item -ItemType Directory -Path $pkg | Out-Null
Copy-Item (Join-Path $root 'djimic_winusb.inf') (Join-Path $pkg 'djimic_winusb.inf')
$cat = Join-Path $pkg 'djimic_winusb.cat'
New-FileCatalog -Path $pkg -CatalogFilePath $cat -CatalogVersion 2.0 | Out-Null
$sig = Set-AuthenticodeSignature -FilePath $cat -Certificate $cert -HashAlgorithm SHA256
Say "signature $($sig.Status) $($sig.StatusMessage)"
if ($sig.Status -ne 'Valid') { exit 2 }

Say "pnputil install"
& pnputil.exe /add-driver (Join-Path $pkg 'djimic_winusb.inf') /install
Say "pnputil exit $LASTEXITCODE"
& pnputil.exe /scan-devices | Out-Null
Start-Sleep -Seconds 2

$control = Get-PnpDevice | Where-Object { $_.InstanceId -like '*VID_2CA3&PID_4011&MI_06*' }
$audio = Get-PnpDevice | Where-Object { $_.InstanceId -like '*VID_2CA3&PID_4011&MI_01*' }
Say ("control " + (($control | ForEach-Object { "$($_.Status) $($_.Problem) $($_.InstanceId)" }) -join ' | '))
Say ("audio " + (($audio | ForEach-Object { "$($_.Status) $($_.Problem) $($_.InstanceId)" }) -join ' | '))
if ($control.Status -ne 'OK') { exit 3 }
Say "OK"
exit 0
