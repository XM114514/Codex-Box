# Use a workspace-local installation when present. Otherwise use the developer's normal toolchain.
if(Test-Path "$PSScriptRoot\..\.work\rustup\toolchains\stable-x86_64-pc-windows-msvc\bin\rustc.exe") {
    $local=(Resolve-Path "$PSScriptRoot\..\.work").Path
    $env:RUSTUP_HOME="$local\rustup"
    $env:CARGO_HOME="$local\cargo"
    $env:PATH="$env:RUSTUP_HOME\toolchains\stable-x86_64-pc-windows-msvc\bin;$env:CARGO_HOME\bin;$env:PATH"
}
$env:CARGO_BUILD_JOBS="8"
