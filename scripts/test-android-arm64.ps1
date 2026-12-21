$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot 'check-android-arm64.ps1')
$cases = @(
    @("test", "arm64-v8a,armeabi-v7a", "aarch64", "", "", "34", "arm64-candidate"),
    @("test", "arm64-v8a", "aarch64", "0", "0", "28", "unsupported-api"),
    @("test", "arm64-v8a", "x86_64", "", "", "34", "unsupported-architecture"),
    @("test", "armeabi-v7a", "aarch64", "", "", "34", "unsupported-architecture"),
    @("emulator-5554", "arm64-v8a", "aarch64", "", "", "34", "emulator"),
    @("test", "arm64-v8a", "aarch64", "1", "0", "34", "emulator"),
    @("test", "arm64-v8a", "aarch64", "0", "1", "34", "emulator")
)
foreach ($case in $cases) {
    $actual = Get-PrismaDeviceStatus $case[0] $case[1] $case[2] $case[3] $case[4] $case[5]
    if ($actual -ne $case[6]) { throw "Expected $($case[6]), got $actual" }
}
Write-Output "$($cases.Count) Android preflight tests passed"
