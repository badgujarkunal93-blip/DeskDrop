# Run from the checkout root in PowerShell 7 on x64 Windows.
$ErrorActionPreference = 'Stop'
# Keep local Windows profile and checkout paths out of Rust diagnostics.
# Cargo's encoded form preserves spaces in Windows usernames.
$previous = $env:CARGO_ENCODED_RUSTFLAGS
$flags = if ($previous) { $previous.Split([char]31) } elseif ($env:RUSTFLAGS) { $env:RUSTFLAGS -split '\s+' } else { @() }
$maps = @("--remap-path-prefix=$HOME=/builder", "--remap-path-prefix=$PWD=/dropdock")
$env:CARGO_ENCODED_RUSTFLAGS = (@($flags) + $maps) -join [char]31
try {
    cargo build --locked --release
    if ($LASTEXITCODE) { throw 'Release build failed' }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previous
}
& "$PSScriptRoot/notices.ps1"
$version = (cargo metadata --locked --format-version 1 --no-deps | ConvertFrom-Json).packages[0].version
$archive = "target/wix.zip"
if (!(Test-Path $archive)) {
    Invoke-WebRequest https://api.nuget.org/v3-flatcontainer/wix/3.14.1/wix.3.14.1.nupkg -OutFile $archive
}
if ((Get-FileHash $archive).Hash -ne '15D50463C73DCE31FBEA5440AC33AF47E92D54D4188166D207E9E39577B8FE0F') {
    throw 'WiX 3.14.1 checksum mismatch'
}
Expand-Archive $archive target/wix -Force
New-Item -ItemType Directory -Path target/dist -Force | Out-Null
$base = "target/dist/DropDock-$version-x64"
$license=(Get-Content LICENSE -Raw).Replace('\','\\').Replace('{','\{').Replace('}','\}') -replace '\r?\n','\par '
'{\rtf1\ansi{\fonttbl{\f0 Segoe UI;}}\f0\fs19 ' + $license + '}' | Set-Content target/License.rtf -Encoding ascii
& target/wix/tools/candle.exe -nologo -arch x64 "-dVersion=$version" -out target/DropDock.wixobj packaging/DropDock.wxs
if ($LASTEXITCODE) { throw 'WiX compile failed' }
& target/wix/tools/light.exe -ext target/wix/tools/WixUIExtension.dll -ext target/wix/tools/WixUtilExtension.dll -cultures:en-us -nologo -spdb -out "$base.msi" target/DropDock.wixobj
if ($LASTEXITCODE) { throw 'WiX link failed' }
Compress-Archive target/release/dropdock.exe,LICENSE,target/THIRD-PARTY.txt,README.md "$base.zip" -Force
Get-FileHash "$base.msi","$base.zip" | ForEach-Object {
    "$($_.Hash)  $(Split-Path $_.Path -Leaf)"
} | Set-Content "$base.sha256" -Encoding ascii
