$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Use a disposable GitHub-hosted Windows machine.'
}
function Invoke-ResaSetup([string]$File) {
    $job = Start-Process $File -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -PassThru
    if (!$job.WaitForExit(120000) -or $job.ExitCode) { throw "Setup failed: $File" }
}
$build = $env:BUILD_DIR ?? 'build'
$artifacts = Resolve-Path "$build/packages"
$portable = Join-Path $env:RUNNER_TEMP 'Resa portable'
$dir = Join-Path $env:LOCALAPPDATA 'Programs\Resa'
$before = [Environment]::GetEnvironmentVariable('Path', 'User')
if (Test-Path $dir) { throw 'Expected a clean runner' }
Expand-Archive (Get-Item "$artifacts\*.zip").FullName $portable
foreach ($name in 'resa-desktop.exe','resa-core.exe','Remove Resa.exe') {
    $pe = [System.Reflection.PortableExecutable.PEReader]::new([IO.File]::OpenRead("$portable\$name"))
    try {
        if ($pe.PEHeaders.PEHeader.Subsystem -ne 'WindowsGui') { throw "$name can open a console" }
    } finally {
        $pe.Dispose()
    }
}
$version = (Get-Content "$build/windows/version.txt").Trim()
if ((Get-Item "$portable\resa-desktop.exe").VersionInfo.ProductVersion -ne $version) { throw 'Version mismatch' }
if ((& "$portable\resa.exe" --version) -ne "Resa $version") { throw 'Missing terminal app' }
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if (!(Test-Path $runKey)) { New-Item $runKey | Out-Null }
New-ItemProperty $runKey -Name Resa -Value ('"' + $dir + '\resa.exe" --start --hidden') | Out-Null
Invoke-ResaSetup (Get-Item "$artifacts\*-setup.exe").FullName
try {
    if ((Get-ItemPropertyValue $runKey Resa) -ne ('"' + $dir + '\resa-desktop.exe" --start --hidden')) {
        throw 'Setup did not migrate the legacy sign-in entry'
    }
    foreach ($name in 'resa.exe','resa-core.exe','resa-platform.exe','resa-desktop.exe','THIRD-PARTY.txt') {
        if ((Get-FileHash "$portable\$name").Hash -ne (Get-FileHash "$dir\$name").Hash) {
            throw "Installed file differs: $name"
        }
    }
    python tests/hosted-proxy.py $dir
    if ($LASTEXITCODE) { throw 'System proxy check failed' }
} finally {
    Invoke-ResaSetup "$dir\unins000.exe"
}
if ((Test-Path "$dir\resa.exe") -or
    ([string][Environment]::GetEnvironmentVariable('Path', 'User')).TrimEnd(';') -ne ([string]$before).TrimEnd(';')) {
    throw 'Uninstall did not restore the original PATH and remove Resa'
}
