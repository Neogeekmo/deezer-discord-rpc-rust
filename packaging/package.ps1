#Requires -Version 7.2
param([string]$Tag, [switch]$SmokeTest, [switch]$PrepareVersionOnly)
$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot\.."

if ($PrepareVersionOnly) {
    $number = '(?:0|[1-9][0-9]*)'
    if ($Tag -cnotmatch "\Av?($number\.$number\.$number)\z") {
        throw "Expected a stable release tag like v1.2.3 or 1.2.3, got '$Tag'"
    }
    $releaseVersion = $Matches[1]

    # Only change [package].version, even if a dependency has its own version field.
    $inPackage = $false
    $manifest = foreach ($line in Get-Content -LiteralPath Cargo.toml) {
        if ($line -match '^\s*\[') { $inPackage = $line -cmatch '^\s*\[package\]' }
        if ($inPackage -and $line -cmatch '^\s*version\s*=') {
            'version = "{0}"' -f $releaseVersion
        } else { $line }
    }
    $manifest | Set-Content -LiteralPath Cargo.toml
    cargo update --workspace
    if ($LASTEXITCODE) { throw 'Cannot update Cargo.lock for the release' }
}

$package = (cargo metadata --locked --format-version 1 --no-deps | ConvertFrom-Json).packages[0]
if ($LASTEXITCODE -ne 0 -or !$package) { throw 'Cannot read Cargo package metadata' }
$version = $package.version
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "Expected a stable Cargo version, got '$version'" }
if ($Tag -and $Tag -cne "v$version" -and $Tag -cne $version) {
    throw "Expected release tag '$Tag' but Cargo reports v$version"
}
if ($PrepareVersionOnly) { return }
cargo build --locked --release
if ($LASTEXITCODE) { throw 'Cargo build failed' }

# Pin both compiler and third-party language files. Keep them out of the installation.
function Get-VerifiedToolFile($Url, $Path, $Hash) {
    if (!(Test-Path -LiteralPath $Path)) { Invoke-WebRequest -Uri $Url -OutFile $Path }
    if ((Get-FileHash -LiteralPath $Path).Hash -ne $Hash) { throw "SHA-256 mismatch for $Path" }
}
$tools = "$PWD\target\tools"
$compiler = "$tools\inno\ISCC.exe"
if (!(Test-Path -LiteralPath $compiler)) {
    New-Item -ItemType Directory -Force $tools | Out-Null
    $setup = "$tools\innosetup-7.1.1-x64.exe"
    Get-VerifiedToolFile 'https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe' $setup '8A5A6711C3766A6E5FB74F280BA0E3551E719CE94538D901FDBD1F8F9920B3F0'
    $argsInno = '/PORTABLE=1 /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER /NOICONS /DIR="' + $tools + '\inno"'
    $process = Start-Process -FilePath $setup -ArgumentList $argsInno -Wait -WindowStyle Hidden -PassThru
    if ($process.ExitCode) { throw 'Portable compiler setup failed' }
}
$extra = @{
    Croatian = 'DA7323027CADA9D0B7333F1252B60FD31D3584B06BD1A1A89A19D4AE3EFDE02E'
    SerbianLatin = '841C5E269B3CD434C5A00E29FB1EF71C8D9F4EE03515F10CCE3D8E9F5F4C1D26'
    Romanian = '0DA808AF7190F59A72B1EF41E071E43EE33029492AE9A3629F7D99E2D48F6073'
}
foreach ($name in $extra.Keys) {
    Get-VerifiedToolFile "https://raw.githubusercontent.com/jrsoftware/issrc/is-7_1_1/Files/Languages/Unofficial/$name.isl" "$tools\inno\Languages\$name.isl" $extra[$name]
}
$languages = [ordered]@{
    en='Default'; ar='Arabic'; bg='Bulgarian'; cs='Czech'; da='Danish'; de='German'
    es='Spanish'; fi='Finnish'; fr='French'; hr='Croatian'; hu='Hungarian'; it='Italian'
    ja='Japanese'; nl='Dutch'; pl='Polish'; 'pt-BR'='BrazilianPortuguese'; pt='Portuguese'
    ro='Romanian'; ru='Russian'; sk='Slovak'; sl='Slovenian'; sr='SerbianLatin'
    sv='Swedish'; tr='Turkish'; uk='Ukrainian'
}
$messages = @('[CustomMessages]')
$lines = foreach ($code in $languages.Keys) {
    $id = $code.Replace('-', '')
    $path = if ($code -eq 'en') { 'Default' } else { 'Languages\' + $languages[$code] }
    $prompt = (Get-Content -Raw -Encoding utf8 "rust/locales/$code.json" | ConvertFrom-Json).purge
    if (!$prompt) { throw "Missing uninstall message for $code" }
    $messages += "$id.PurgeData=$prompt"
    'Name: "' + $id + '"; MessagesFile: "compiler:' + $path + '.isl"'
}
@('[Languages]') + $lines + $messages | Set-Content target/installer-languages.iss -Encoding utf8BOM
& $compiler /Q "/DVersion=$version" packaging/windows.iss
if ($LASTEXITCODE) { throw 'Installer compilation failed' }
$asset = "Deezer-Discord-RPC-$version-x64-Setup.exe"
$hash = (Get-FileHash -LiteralPath "dist/$asset").Hash.ToLowerInvariant()
# The Linux release job reads this filename with sha256sum.
"$hash  $asset`n" | Set-Content "dist/$asset.sha256" -Encoding ascii -NoNewline
Write-Host "dist/$asset  $hash"
if ($SmokeTest) { & "$PSScriptRoot\test-install.ps1" -Compiler $compiler -Version $version }
