param([Parameter(Mandatory)]$Compiler, [Parameter(Mandatory)]$Version)
$ErrorActionPreference = 'Stop'
$nonce = [guid]::NewGuid().ToString('N')
$id = "DeezerDiscordRPC-Test-$nonce"
$root = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) $id
$app = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) "Programs\$id"
$data = Join-Path $root 'data'
$link = Join-Path ([Environment]::GetFolderPath('Programs')) "Deezer Discord RPC Test $nonce.lnk"
$testKey = "HKCU:\Software\$id"
$registration = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$($id)_is1"
$installer = "$PWD\target\test-$nonce.exe"
$probe = "$PWD\target\probe-$nonce.exe"
$uninstall = "$app\unins000.exe"
function Invoke-SetupTest($Path, $Options) {
    $proc = Start-Process -FilePath $Path -WindowStyle Hidden -Wait -PassThru -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART $Options"
    if ($proc.ExitCode) { throw "$Path failed ($($proc.ExitCode))" }
}
function Assert-Removed($Path) {
    if (Test-Path -LiteralPath $Path) { throw "Unexpected leftover at $Path" }
}
foreach ($path in $root,$app,$testKey,$link,$registration) { Assert-Removed $path }
try {
    rustc -C debuginfo=0 packaging/test-restart.rs -o $probe
    if ($LASTEXITCODE) { throw 'Restart probe compilation failed' }
    & $Compiler /Q "/DVersion=$Version" "/DSmoke=$nonce" "/O$PWD\target" "/Ftest-$nonce" packaging/windows.iss
    if ($LASTEXITCODE) { throw 'Test installer compilation failed' }
    Invoke-SetupTest $installer
    Assert-Removed "$app\restart.txt"
    foreach ($path in $uninstall,$link,$registration,"$app\deezer-discord-rpc.exe") {
        if (!(Test-Path -LiteralPath $path)) { throw "Missing $path" }
    }
    New-Item -ItemType Directory -Path "$data\webview","$data\panels" | Out-Null
    foreach ($file in 'settings.json','settings.invalid-123','settings-123.tmp','app.lock','webview\cookie','panels\cache') {
        Set-Content -LiteralPath "$data\$file" -Value 'test'
    }
    New-Item -Path $testKey | Out-Null
    New-ItemProperty -LiteralPath $testKey -Name $id -Value '"different.exe"' | Out-Null
    Set-Content -LiteralPath "$app\deezer-discord-rpc.exe" -Value 'old version'
    Copy-Item -LiteralPath $installer -Destination "$data\update.exe"
    $lock = [IO.File]::OpenRead("$data\update.exe")
    try {
        Invoke-SetupTest "$data\update.exe" '/SP- /NOCLOSEAPPLICATIONS /NORESTARTAPPLICATIONS /UPDATE=1'
    } finally { $lock.Dispose() }
    if ((Get-FileHash -LiteralPath "$app\deezer-discord-rpc.exe").Hash -ne
        (Get-FileHash -LiteralPath "$PWD\target\release\deezer-discord-rpc.exe").Hash -or
        (Get-Content -LiteralPath "$app\restart.txt" -Raw) -ne '--updated' -or
        (Get-Content -LiteralPath "$data\webview\cookie") -ne 'test') {
        throw 'Silent update failed to replace the executable, restart or preserve the session'
    }
    Remove-Item -LiteralPath "$app\restart.txt"
    Invoke-SetupTest $uninstall
    if ((Get-Content "$data\settings.json") -ne 'test' -or
        (Get-ItemPropertyValue -LiteralPath $testKey -Name $id) -ne '"different.exe"') {
        throw 'Reinstallation or keep-data uninstall damaged the profile or a different startup entry'
    }
    Invoke-SetupTest $installer
    Set-ItemProperty -LiteralPath $testKey -Name $id -Value ('"' + $app + '\deezer-discord-rpc.exe"')
    Invoke-SetupTest $uninstall '/PURGEDATA=1'
    foreach ($path in $root,$app,$link,$registration) { Assert-Removed $path }
    if ((Get-Item -LiteralPath $testKey).Property -contains $id) { throw 'Startup entry left behind' }
    Write-Host 'Install, silent upgrade, restart, keep-data and clean uninstall passed'
} finally {
    if (Test-Path -LiteralPath $uninstall) { Invoke-SetupTest $uninstall '/PURGEDATA=1' }
    if (Test-Path -LiteralPath $testKey) { Remove-Item -LiteralPath $testKey }
    foreach ($path in $installer,$probe) {
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path }
    }
}
