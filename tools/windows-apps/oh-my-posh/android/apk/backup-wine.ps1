param([Parameter(Mandatory)][string]$Adb,[Parameter(Mandatory)][string]$Serial,[Parameter(Mandatory)][string]$Destination)
$ErrorActionPreference='Stop'
if($Serial -notmatch '^[a-zA-Z0-9_-]+$'){throw 'USB serial required'}
$pkg='dev.prismaemu.app.wine'
function Invoke-WineDevice {
    & $Adb -s $Serial @args
    if($LASTEXITCODE -ne 0){throw "ADB failed ($LASTEXITCODE)"}
}
function Confirm-WineIdle {
    if(([string](Invoke-WineDevice shell am get-current-user)).Trim() -ne '0'){throw 'Expected owner'}
    $uid=([string](Invoke-WineDevice shell "run-as $pkg id -u")).Trim()
    if($uid -notmatch '^[1-9][0-9]+$'){throw 'Unexpected app UID'}
    $running=Invoke-WineDevice shell 'ps -A -o UID,NAME' | Where-Object {$_ -match "^\s*$uid\s+" -and $_ -notmatch "\s$([regex]::Escape($pkg))\s*$"}
    if($running){throw 'Close Wine first'}
}
Confirm-WineIdle
$dst=[IO.Path]::GetFullPath($Destination)
$stream=[IO.File]::Open($dst+'.partial',[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
try {
    $info=[Diagnostics.ProcessStartInfo]::new()
    $info.FileName=$Adb
    $info.Arguments="-s $Serial exec-out run-as $pkg tar cf - no_backup/windows"
    $info.UseShellExecute=$false
    $info.CreateNoWindow=$true
    $info.RedirectStandardOutput=$true
    $child=[Diagnostics.Process]::Start($info)
    try {
        $child.StandardOutput.BaseStream.CopyTo($stream,1048576)
        $stream.Flush()
        $child.WaitForExit()
        if ($child.ExitCode -ne 0 -or $stream.Length -lt 1024) {throw 'Incomplete backup'}
    } finally {$child.Dispose()}
} finally {$stream.Dispose()}
Confirm-WineIdle
$hash=(Get-FileHash -Algorithm SHA256 -LiteralPath ($dst+'.partial')).Hash
[IO.File]::Move($dst+'.partial',$dst)
$hash
