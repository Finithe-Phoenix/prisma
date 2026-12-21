# Read-only preflight. A connected device does not establish APK execution.
[CmdletBinding()]
param(
    [string]$AdbPath = "$env:LOCALAPPDATA\Android\Sdk\platform-tools\adb.exe",
    [string]$Serial = "",
    [ValidateRange(1024, 65535)][int]$Port = 5059
)
Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function Get-PrismaDeviceStatus {
    param([string]$DeviceId, [string]$Abi, [string]$Machine,
          [string]$KernelQemu, [string]$BootQemu, [string]$Api)
    if ($DeviceId -match '^emulator-' -or $KernelQemu -eq "1" -or $BootQemu -eq "1") {
        return "emulator"
    }
    if ($Machine -ne "aarch64" -or ($Abi -split ',') -notcontains "arm64-v8a") {
        return "unsupported-architecture"
    }
    if ($Api -notmatch '^[0-9]+$' -or [int]$Api -lt 29) { return "unsupported-api" }
    return "arm64-candidate"
}

function Read-PrismaDeviceProperty {
    param([string]$Property)
    $value = & $AdbPath -P $Port -s $selected shell getprop $Property
    if ($LASTEXITCODE -ne 0) { throw "Unable to read $Property" }
    return ([string]$value).Trim()
}

if ($MyInvocation.InvocationName -eq '.') { return }
if (-not (Test-Path -LiteralPath $AdbPath -PathType Leaf)) { throw "Missing adb.exe" }
$listeners = [Net.NetworkInformation.IPGlobalProperties]::GetIPGlobalProperties().GetActiveTcpListeners()
$ownServer = $Port -notin @($listeners | ForEach-Object { $_.Port })
$code = 75
try {
    $devices = & $AdbPath -P $Port devices
    if ($LASTEXITCODE -ne 0) { throw "ADB inventory failed" }
    $available = @()
    foreach ($row in $devices) {
        if ($row -match '^(\S+)\s+device\s*$' -and (!$Serial -or $Matches[1] -ceq $Serial)) {
            $available += $Matches[1]
        }
    }
    if ($available.Count -eq 0) {
        Write-Output "status=no-authorized-device"
    } elseif ($available.Count -gt 1) {
        Write-Output "status=select-one-device-with-Serial"
    } else {
        $selected = $available[0]
        $machine = ([string](& $AdbPath -P $Port -s $selected shell uname -m)).Trim()
        if ($LASTEXITCODE -ne 0) { throw "Unable to read machine type" }
        $abi = Read-PrismaDeviceProperty "ro.product.cpu.abilist"
        $api = Read-PrismaDeviceProperty "ro.build.version.sdk"
        $status = Get-PrismaDeviceStatus -DeviceId $selected -Abi $abi -Machine $machine -Api $api `
            -KernelQemu (Read-PrismaDeviceProperty "ro.kernel.qemu") `
            -BootQemu (Read-PrismaDeviceProperty "ro.boot.qemu")
        Write-Output "status=$status api=$api machine=$machine abi=$abi"
        if ($status -eq 'arm64-candidate') {
            $page = ([string](& $AdbPath -P $Port -s $selected shell getconf PAGE_SIZE)).Trim()
            if ($LASTEXITCODE -ne 0 -or $page -notmatch '^[0-9]+$') { throw "Cannot read page size" }
            $installed = & $AdbPath -P $Port -s $selected shell pm path dev.prismaemu.app
            $present = [bool]($installed -match '^package:')
            Write-Output "page_bytes=$page prisma_apk_present=$present physical_hardware=unverified"
            $code = 0
        }
    }
} finally {
    if ($ownServer) { & $AdbPath -P $Port kill-server | Out-Null }
}
exit $code
