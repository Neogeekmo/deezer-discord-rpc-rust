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
$uninstall = "$app\unins000.exe"
function Invoke-SetupTest($Path, $Options) {
    $proc = Start-Process -FilePath $Path -WindowStyle Hidden -Wait -PassThru -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART $Options"
    if ($proc.ExitCode) { throw "$Path failed ($($proc.ExitCode))" }
}
function Assert-Removed($Path) {
    if (Test-Path -LiteralPath $Path) { throw "Unexpected leftover at $Path" }
}
foreach ($path in $root,$app,$testKey,$link,$registration) { Assert-Removed $path }
& $Compiler /Q "/DVersion=$Version" "/DSmoke=$nonce" "/O$PWD\target" "/Ftest-$nonce" packaging/windows.iss
if ($LASTEXITCODE) { throw 'Test installer compilation failed' }
try {
    Invoke-SetupTest $installer
    foreach ($path in $uninstall,$link,$registration,"$app\deezer-discord-rpc.exe") {
        if (!(Test-Path -LiteralPath $path)) { throw "Missing $path" }
    }
    New-Item -ItemType Directory -Path "$data\webview","$data\panels" | Out-Null
    foreach ($file in 'settings.json','settings.invalid-123','settings-123.tmp','app.lock','webview\cookie','panels\cache') {
        Set-Content -LiteralPath "$data\$file" -Value 'test'
    }
    New-Item -Path $testKey | Out-Null
    New-ItemProperty -LiteralPath $testKey -Name $id -Value '"different.exe"' | Out-Null
    Invoke-SetupTest $installer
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
    Write-Host 'Install, upgrade, keep-data and clean uninstall passed'
} finally {
    if (Test-Path -LiteralPath $uninstall) { Invoke-SetupTest $uninstall '/PURGEDATA=1' }
    if (Test-Path -LiteralPath $testKey) { Remove-Item -LiteralPath $testKey }
    Remove-Item -LiteralPath $installer
}
