$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot\.."
$version = (Get-Content Cargo.toml | Select-String '^version = "(.+)"').Matches.Groups[1].Value
cargo build --release --locked
if ($LASTEXITCODE) { throw 'Cargo build failed' }
python packaging/notices.py x86_64-pc-windows-msvc
if ($LASTEXITCODE) { throw 'License collection failed' }
$compiler = Join-Path ([Environment]::GetFolderPath("ProgramFilesX86")) 'Inno Setup 6\ISCC.exe'
if (!(Test-Path $compiler)) { $compiler = (Get-Command ISCC.exe).Source }
& $compiler "/DVersion=$version" 'packaging\windows.iss'
if ($LASTEXITCODE) { throw 'Inno Setup failed' }
if ($env:GITHUB_ACTIONS -eq 'true') {
    $dir = "$env:RUNNER_TEMP\AstroWerkTest"
    $setup = "dist\AstroWerk-$version-Windows-x64-Setup.exe"
    $install = Start-Process $setup -Wait -PassThru -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /DIR=""$dir"""
    if ($install.ExitCode) { throw "Install failed $($install.ExitCode)" }
    $run = Start-Process "$dir\astrowerk.exe" -Wait -PassThru -ArgumentList "assets\jupiter.jpg dist\test.tif planet" -WorkingDirectory $PWD.Path
    if ($run.ExitCode -or !(Test-Path dist\test.tif) -or (Get-Item dist\test.tif).Length -lt 1000) { throw 'TIFF export failed' }
    $uninstall = Start-Process "$dir\unins000.exe" -Wait -PassThru -ArgumentList '/VERYSILENT /NORESTART'
    if ($uninstall.ExitCode) { throw 'Uninstall failed' }
}
