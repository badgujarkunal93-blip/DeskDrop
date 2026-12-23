$ErrorActionPreference = 'Stop'
$graph = cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
if ($LASTEXITCODE) { throw 'Cargo metadata failed' }
$writer = [IO.StreamWriter]::new("$PWD/target/THIRD-PARTY.txt", $false)
try {
    $writer.WriteLine("DropDock dependencies and build tools. Each package retains its own license.")
    $writer.WriteLine("Slint desktop license https://github.com/slint-ui/slint/blob/v1.19.1/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md")
    foreach ($pkg in $graph.packages) {
        if (!$pkg.source) { continue }
        $writer.WriteLine("----- $($pkg.name) $($pkg.version) -----")
        $writer.WriteLine("https://crates.io/crates/$($pkg.name)/$($pkg.version)  $($pkg.license)")
        foreach ($file in Get-ChildItem -LiteralPath (Split-Path $pkg.manifest_path) -File | Where-Object Name -Match '^(LICENSE|LICENCE|COPYING|NOTICE|AUTHORS)') {
            $writer.WriteLine([IO.File]::ReadAllText($file.FullName))
        }
    }
} finally { $writer.Dispose() }
