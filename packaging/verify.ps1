$ErrorActionPreference = 'Stop'
$version = (cargo metadata --locked --format-version 1 --no-deps | ConvertFrom-Json).packages[0].version
$base = "target/dist/DropDock-$version-x64"
$out = "target/verify-$([guid]::NewGuid())"
New-Item -ItemType Directory $out | Out-Null
& target/wix/tools/dark.exe -nologo -sui -x "$out/msi" "$base.msi" "$out/installer.wxs"
if ($LASTEXITCODE) { throw 'MSI extraction failed' }
Expand-Archive "$base.zip" "$out/zip"
$expected = (Get-FileHash target/release/dropdock.exe).Hash
foreach ($path in "$out/msi/File/DockExe","$out/zip/dropdock.exe") {
    if ((Get-FileHash $path).Hash -ne $expected) { throw "Payload mismatch in $path" }
}
Write-Output "MSI and ZIP match release executable $expected"
# Read the compiled MSI directly because dark can omit UI rows.
$installer = New-Object -ComObject WindowsInstaller.Installer
$db = $installer.OpenDatabase((Resolve-Path "$base.msi").Path,0)
function Assert-SetupRow([string]$sql) {
    $view = $db.OpenView($sql)
    $view.Execute()
    if (!$view.Fetch()) { throw "Missing installer record $sql" }
    $view.Close()
}
foreach ($dialog in 'WelcomeEulaDlg','ProgressDlg','ExitDialog') {
    Assert-SetupRow "SELECT * FROM ``Dialog`` WHERE ``Dialog``='$dialog'"
}
Assert-SetupRow "SELECT * FROM ``Control`` WHERE ``Dialog_``='ExitDialog' AND ``Control``='Finish'"
Assert-SetupRow "SELECT * FROM ``ControlEvent`` WHERE ``Dialog_``='ExitDialog' AND ``Control_``='Finish' AND ``Argument``='LaunchDock'"
Assert-SetupRow "SELECT * FROM ``Property`` WHERE ``Property``='ARPPRODUCTICON' AND ``Value``='DropDock.ico'"
Assert-SetupRow "SELECT * FROM ``Icon`` WHERE ``Name``='DropDock.ico'"
# Search both Rust diagnostic strings and UTF-16 Windows resources.
$bytes = [IO.File]::ReadAllBytes((Resolve-Path "$out/zip/dropdock.exe").Path)
foreach ($encoding in [Text.Encoding]::UTF8, [Text.Encoding]::Unicode) {
    $strings = $encoding.GetString($bytes)
    foreach ($path in $HOME, $PWD.Path) {
        if ($strings.Contains($path, [StringComparison]::OrdinalIgnoreCase)) {
            throw 'A local build path remains in the release executable'
        }
    }
}
Add-Type -AssemblyName System.Drawing.Common
$icon = [System.Drawing.Icon]::ExtractAssociatedIcon((Resolve-Path "$out/zip/dropdock.exe").Path)
if ($null -eq $icon) { throw 'Missing app icon' }
$icon.Dispose()
Write-Output 'Verified setup dialogs, launch action and app icon'
