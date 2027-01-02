[CmdletBinding()]
param([ValidateSet('x64','arm64')][string]$Arch='x64', [switch]$Smoke)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') {
    throw 'Packaging and smoke tests require a GitHub-hosted Windows runner.'
}
$target = if ($Arch -eq 'x64') { 'x86_64-pc-windows-msvc' } else { 'aarch64-pc-windows-msvc' }
$version = $env:VERSION
$tag = $env:TAG
if (!$version) {
    $version = (cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json).packages[0].version
    $tag = "v$version"
}
$numeric = ($version -split '-')[0] + '.0'
$iss = (Resolve-Path installer/meldhop.iss).Path
$raw = Get-Content -Raw -LiteralPath $iss
if ($raw -notmatch 'PrivilegesRequired=lowest' -or $raw -notmatch 'ArchitecturesAllowed=' -or $raw -match 'portable\.txt') {
    throw 'Unexpected privilege, architecture or portable marker policy'
}
$llvm = 'C:\Program Files\LLVM\bin'
if (!(Test-Path "$llvm\llvm-rc.exe")) { choco install llvm -y --no-progress }
$env:Path = "$llvm;$env:Path"
$sdk = 'C:\Program Files (x86)\Windows Kits\10'
$kit = Get-ChildItem "$sdk\Include" -Directory | Where-Object {Test-Path "$sdk\bin\$($_.Name)\x64\rc.exe"} |
    Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1
if (!$kit) { throw 'Windows SDK resource compiler was not found' }
$include = $kit.FullName
$vswhere = 'C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe'
$msvcInclude = if (Test-Path -LiteralPath $vswhere) {
    $vsPath = & $vswhere -latest -products * -property installationPath
    if ($vsPath) {
        Get-ChildItem "$vsPath\VC\Tools\MSVC\*\include" -Directory -ErrorAction SilentlyContinue |
            Sort-Object Name -Descending | Select-Object -First 1 -ExpandProperty FullName
    }
}
$env:INCLUDE = (@($msvcInclude, "$include\um", "$include\shared", "$include\ucrt", $env:INCLUDE) | Where-Object { $_ }) -join ';'
if ($Arch -eq 'x64') {
    $failed = @()
    $prevNative = $PSNativeCommandUseErrorActionPreference
    $PSNativeCommandUseErrorActionPreference = $false
    try {
        cargo fmt --all -- --check
        if ($LASTEXITCODE -ne 0) { $failed += 'cargo fmt' }
        cargo test --workspace --locked
        if ($LASTEXITCODE -ne 0) { $failed += 'cargo test' }
        cargo clippy --workspace --all-targets --locked -- -D warnings
        if ($LASTEXITCODE -ne 0) { $failed += 'cargo clippy' }
    } finally {
        $PSNativeCommandUseErrorActionPreference = $prevNative
    }
    if ($failed.Count -gt 0) {
        throw "Windows checks failed: $($failed -join ', ')"
    }
}

# Give the CLI the same Windows version resource without changing its Rust code.
$dir = New-Item -ItemType Directory -Path (Join-Path $env:RUNNER_TEMP "metadata-$Arch")
$resource = Join-Path $dir 'cli.res'
$rc = (Get-Content -Raw apps/desktop/meldhop.rc).Replace('meldhop-desktop','meldhop')
Copy-Item assets/meldhop.ico "$dir/icon.ico"
Set-Content -LiteralPath "$dir/cli.rc" -Value $rc -Encoding ascii
& "$sdk\bin\$($kit.Name)\x64\rc.exe" /nologo /i $dir.FullName /fo $resource "$dir/cli.rc"
cargo rustc --locked --release --target $target -p meldhop --bin meldhop -- -C "link-arg=$resource"
cargo build --locked --release --target $target -p meldhop-desktop
$bin = (Resolve-Path "target/$target/release").Path
$out = (New-Item -ItemType Directory -Path 'windows-dist').FullName
foreach ($name in 'meldhop.exe','meldhop-desktop.exe') {
    $info = (Get-Item "$bin/$name").VersionInfo
    if ($info.ProductVersion -ne $version -or $info.FileVersion -ne $version) { throw "$name version mismatch" }
}
function Find-InnoCompiler {
    foreach ($base in 'C:\Program Files (x86)', 'C:\Program Files') {
        $path = Join-Path $base 'Inno Setup 6\ISCC.exe'
        if (Test-Path -LiteralPath $path) { return $path }
    }
    return (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
}
$compiler = Find-InnoCompiler
if (!$compiler) {
    choco install innosetup -y --no-progress
    $compiler = Find-InnoCompiler
}
if (!$compiler) { throw 'Inno Setup compiler was not found' }
& $compiler "/DAppVersion=$version" "/DNumericVersion=$numeric" "/DTag=$tag" "/DArch=$Arch" "/DBinDir=$bin" "/DRepoRoot=$PWD" "/DOutDir=$out" $iss
$setup = Get-Item "$out/meldhop-windows-$Arch-$tag-setup.exe"
# Inno Setup's SetupLdr version resource pads FileVersion/ProductVersion with trailing spaces.
$setupProduct = "$($setup.VersionInfo.ProductVersion)".Trim()
$setupFile = "$($setup.VersionInfo.FileVersion)".Trim()
if ($setupProduct -ne $version -or $setupFile -ne $version -or
    $setup.VersionInfo.ProductVersionRaw -ne [version]$numeric -or
    $setup.VersionInfo.FileVersionRaw -ne [version]$numeric) {
    throw "Installer version mismatch: product='$setupProduct' file='$setupFile' rawProduct='$($setup.VersionInfo.ProductVersionRaw)' rawFile='$($setup.VersionInfo.FileVersionRaw)' expected='$version' ($numeric)"
}
$files = @("$bin/meldhop.exe", "$bin/meldhop-desktop.exe", 'installer/portable.txt',
           'installer/README-portable.txt', 'README.md', 'LICENSE')
Compress-Archive -LiteralPath $files -DestinationPath "$out/meldhop-windows-$Arch-$tag.zip"

if ($Smoke) {
    if ($Arch -ne 'x64') { throw 'Native smoke test requires x64' }
    $dest = Join-Path $env:RUNNER_TEMP "smoke-$([guid]::NewGuid())"
    $flags = @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/CURRENTUSER',"/DIR=`"$dest`"")
    $install = Start-Process -FilePath $setup.FullName -ArgumentList $flags -Wait -PassThru -WindowStyle Hidden
    if ($install.ExitCode -or (Test-Path "$dest/portable.txt")) { throw 'Incorrect installation' }
    foreach ($name in 'meldhop.exe','meldhop-desktop.exe') {
        if ((Get-FileHash "$bin/$name").Hash -ne (Get-FileHash "$dest/$name").Hash) { throw 'Installed bytes differ' }
    }
    & "$dest/meldhop.exe" --help
    $uninstaller = Get-ChildItem -Path $dest -Filter 'unins*.exe' -File | Select-Object -First 1
    $remove = Start-Process -FilePath $uninstaller.FullName -ArgumentList $flags[0..2] -Wait -PassThru -WindowStyle Hidden
    if ($remove.ExitCode) { throw 'Uninstall failed' }
    $deadline = (Get-Date).AddSeconds(30)
    while (Test-Path -LiteralPath $dest) {
        if ((Get-Date) -gt $deadline) { throw 'Uninstall left files behind' }
        Start-Sleep -Milliseconds 500
    }
}
"Windows $Arch compiled and packaged. Native install smoke: $Smoke" >> $env:GITHUB_STEP_SUMMARY
