[CmdletBinding()]
param([string]$Apk)
$ErrorActionPreference="Stop"
Set-Location -LiteralPath $PSScriptRoot
. .\tools\env.ps1
npm.cmd ci --no-fund --no-audit
if($LASTEXITCODE){throw "npm ci failed"}
npm.cmd run build
if($LASTEXITCODE){throw "Panel build failed"}
cargo test --release --locked
if($LASTEXITCODE){throw "Rust tests failed"}
cargo build --release --locked
if($LASTEXITCODE){throw "PC build failed"}
New-Item -ItemType Directory -Path 'release\0.10.0' -Force | Out-Null
Copy-Item -LiteralPath 'target\release\CodexBox.exe' -Destination 'release\0.10.0\CodexBox.exe'
Copy-Item -LiteralPath 'README.md' -Destination 'release\0.10.0\README.md'
Copy-Item -LiteralPath 'THIRD-PARTY.txt' -Destination 'release\0.10.0\THIRD-PARTY.txt'
if($Apk){
    python android\build.py $Apk
    if($LASTEXITCODE){throw "Android build failed"}
    python tools\package.py
    if($LASTEXITCODE){throw "Packaging failed"}
}
