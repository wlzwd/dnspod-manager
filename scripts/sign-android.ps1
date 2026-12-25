# Requires Windows PowerShell 7 and Android SDK build-tools.
[CmdletBinding()]
param(
  [string]$KeyFolder = (Join-Path $env:LOCALAPPDATA 'DNSPodManager\Signing'),
  [string]$BuildTools = (Join-Path $env:ANDROID_HOME 'build-tools\36.0.0')
)
$ErrorActionPreference='Stop'
$base=Split-Path -Parent $PSScriptRoot
$version=(Get-Content -LiteralPath (Join-Path $base 'package.json') -Raw | ConvertFrom-Json).version
$inputApk=Join-Path $base 'src-tauri\gen\android\app\build\outputs\apk\universal\release\app-universal-release-unsigned.apk'
$release=Join-Path $base 'release'
$apk=Join-Path $release "DNSPod-Manager-$version-android-arm64-v8a.apk"
$ks=Join-Path $KeyFolder 'dnspod-android-release.p12'
$pass=Join-Path $KeyFolder 'password.dpapi'
$keytool=Join-Path $env:JAVA_HOME 'bin\keytool.exe'
$signer=Join-Path $BuildTools 'apksigner.bat'
$align=Join-Path $BuildTools 'zipalign.exe'
foreach($f in @($inputApk,$keytool,$signer,$align)){
  if(!(Test-Path -LiteralPath $f)){throw "File not found: $f"}
}
if((Test-Path -LiteralPath $ks) -xor (Test-Path -LiteralPath $pass)){throw "Signing files incomplete. Recover both original files before signing."}
New-Item -ItemType Directory -Path $KeyFolder,$release -Force | Out-Null
try {
  if(!(Test-Path -LiteralPath $ks)){
    $env:DNSPOD_APK_PASSWORD=[Convert]::ToHexString([Security.Cryptography.RandomNumberGenerator]::GetBytes(32))
    $secret=ConvertTo-SecureString -String $env:DNSPOD_APK_PASSWORD -AsPlainText -Force
    ConvertFrom-SecureString -SecureString $secret | Set-Content -LiteralPath $pass -Encoding Ascii -NoNewline
    & $keytool -genkeypair -keystore $ks -storetype PKCS12 -alias dnspod -keyalg RSA -keysize 3072 -validity 10000 -dname 'CN=DNSPod Manager Android Release' -storepass:env DNSPOD_APK_PASSWORD -keypass:env DNSPOD_APK_PASSWORD -noprompt
    if($LASTEXITCODE){throw 'Key generation failed'}
  } else {
    $secret=Get-Content -LiteralPath $pass -Raw | ConvertTo-SecureString
    $env:DNSPOD_APK_PASSWORD=[Net.NetworkCredential]::new('',$secret).Password
  }
  & $align -c -P 16 4 $inputApk
  if($LASTEXITCODE){throw 'APK alignment verification failed'}
  & $signer sign --ks $ks --ks-key-alias dnspod --ks-pass env:DNSPOD_APK_PASSWORD --key-pass env:DNSPOD_APK_PASSWORD --v4-signing-enabled false --out $apk $inputApk
  if($LASTEXITCODE){throw 'APK signing failed'}
  & $signer verify --verbose --print-certs $apk
  if($LASTEXITCODE){throw 'APK verification failed'}
  & $align -c -P 16 4 $apk
  if($LASTEXITCODE){throw 'Signed APK alignment check failed'}
  Write-Output $apk
  Write-Output "Signing files: $KeyFolder"
} finally {
  $env:DNSPOD_APK_PASSWORD=$null
  if($secret){$secret.Dispose()}
}
