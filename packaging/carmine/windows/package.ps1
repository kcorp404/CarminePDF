param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$stage = Join-Path $root 'dist\windows'
$release = Join-Path $root 'dist\release'
$zip = Join-Path $root 'dist\Carmine-windows-x64.zip'
$exe = Join-Path $root 'target\x86_64-pc-windows-msvc\release\carmine.exe'
$models = Join-Path $root 'assets\models'
$version = ((Get-Content (Join-Path $root 'Cargo.toml') | Select-String '^version = "([0-9]+\.[0-9]+\.[0-9]+)"' | Select-Object -First 1).Matches.Groups[1].Value)
if (-not $version) { throw 'Workspace version is missing.' }

Push-Location $root
try {
    if (-not $SkipBuild) {
        cargo build --release --locked -p pdfcraft --bin carmine --target x86_64-pc-windows-msvc
        if ($LASTEXITCODE -ne 0) { throw 'Windows release build failed.' }
    }
    if (-not (Test-Path -LiteralPath $exe)) { throw 'Windows release executable is missing.' }
    if (-not (Test-Path -LiteralPath (Join-Path $models 'text-detection.rten'))) {
        cargo xtask models
        if ($LASTEXITCODE -ne 0) { throw 'Offline OCR model download failed.' }
    }
    $modelHashes = @{
        'text-detection.rten' = 'f15cfb56bd02c4bf478a20343986504a1f01e1665c2b3a0ad66340f054b1b5ca'
        'text-recognition.rten' = 'e484866d4cce403175bd8d00b128feb08ab42e208de30e42cd9889d8f1735a6e'
    }
    foreach ($name in $modelHashes.Keys) {
        $path = Join-Path $models $name
        if (-not (Test-Path -LiteralPath $path)) { throw "Missing offline model: $name" }
        if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() -ne $modelHashes[$name]) {
            throw "Model checksum mismatch: $name"
        }
    }
    New-Item -ItemType Directory -Force -Path (Join-Path $root 'dist'),$release | Out-Null
    if (Test-Path -LiteralPath $stage) {
        $distRoot = (Resolve-Path (Join-Path $root 'dist')).Path
        $stageFull = [IO.Path]::GetFullPath($stage)
        if (-not $stageFull.StartsWith($distRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
            throw 'Stage is outside dist.'
        }
        Remove-Item -LiteralPath $stageFull -Recurse -Force
    }
    foreach ($folder in @($stage, (Join-Path $stage 'fonts'), (Join-Path $stage 'icons'), (Join-Path $stage 'licenses'), (Join-Path $stage 'models'))) {
        New-Item -ItemType Directory -Force -Path $folder | Out-Null
    }
    Copy-Item -LiteralPath $exe -Destination (Join-Path $stage 'carmine.exe')
    foreach ($name in @('pdf', 'txt', 'png', 'jpg', 'tiff', 'gif', 'bmp', 'jp2')) {
        $icon = Join-Path $root "assets\file-icons\$name.ico"
        if (-not (Test-Path -LiteralPath $icon)) { throw "Missing document icon: $name" }
        Copy-Item -LiteralPath $icon -Destination (Join-Path $stage "icons\$name.ico")
    }
    Copy-Item -Path (Join-Path $root 'assets\fonts\*.ttf') -Destination (Join-Path $stage 'fonts')
    Copy-Item -Path (Join-Path $root 'assets\fonts\OFL-*.txt') -Destination (Join-Path $stage 'licenses')
    if ($env:CRAFT_FONTS_DIR) {
        if (-not (Test-Path -LiteralPath $env:CRAFT_FONTS_DIR)) { throw 'Release font checkout is missing.' }
        foreach ($license in Get-ChildItem -Path (Join-Path $env:CRAFT_FONTS_DIR 'fonts\*\OFL.txt') -File) {
            Copy-Item -LiteralPath $license.FullName -Destination (Join-Path $stage "licenses\OFL-$($license.Directory.Name).txt")
        }
    }
    foreach ($file in @('LICENSE-MIT', 'LICENSE-APACHE', 'NOTICE', 'ATTRIBUTION.md', 'ATTRIBUTION.toml')) {
        Copy-Item -LiteralPath (Join-Path $root $file) -Destination (Join-Path $stage 'licenses')
    }
    Copy-Item -LiteralPath (Join-Path $root 'vendor\winprint\LICENSE.md') -Destination (Join-Path $stage 'licenses\LICENSE-winprint.md')
    foreach ($file in @('LICENSE-MIT', 'LICENSE-APACHE', 'NOTICE', 'FORK.md')) {
        Copy-Item -LiteralPath (Join-Path $root "vendor\carmine-docconv\$file") -Destination (Join-Path $stage "licenses\carmine-docconv-$file")
    }
    Copy-Item -LiteralPath (Join-Path $root 'assets\icons\LICENSE-lucide.txt') -Destination (Join-Path $stage 'licenses')
    Copy-Item -LiteralPath (Join-Path $root 'assets\brand\LICENSE-K-CORP.txt') -Destination (Join-Path $stage 'licenses')
    Copy-Item -LiteralPath (Join-Path $root 'vendor\hayro-interpret\assets\LICENSE_FOXIT') -Destination (Join-Path $stage 'licenses')
    Copy-Item -LiteralPath (Join-Path $root 'vendor\hayro-interpret\assets\CGATS_LICENSE.txt') -Destination (Join-Path $stage 'licenses')
    Copy-Item -LiteralPath (Join-Path $root 'vendor\wgpu-hal\LICENSE.MIT') -Destination (Join-Path $stage 'licenses\LICENSE-wgpu-hal.MIT')
    Copy-Item -LiteralPath (Join-Path $root 'vendor\wgpu-hal\LICENSE.APACHE') -Destination (Join-Path $stage 'licenses\LICENSE-wgpu-hal.APACHE')
    foreach ($name in $modelHashes.Keys) {
        Copy-Item -LiteralPath (Join-Path $models $name) -Destination (Join-Path $stage 'models')
        Copy-Item -LiteralPath (Join-Path $models "$name.LICENCE.txt") -Destination (Join-Path $stage 'licenses')
    }
    $archivePath = Join-Path $root 'dist\dxc_2026_11_26.zip'
    if (-not (Test-Path -LiteralPath $archivePath)) {
        Invoke-WebRequest 'https://github.com/microsoft/DirectXShaderCompiler/releases/download/v1.10.2611/dxc_2026_11_26.zip' -OutFile $archivePath
    }
    if ((Get-FileHash $archivePath).Hash -ne 'C3A3A2AE487B80907671EB2B141749A875FE316F50DE228D1BF20EB96374F113') {
        throw 'DXC checksum mismatch'
    }
    $dxc = Join-Path $root 'dist\dxc'
    Expand-Archive -LiteralPath $archivePath -DestinationPath $dxc -Force
    foreach ($dll in 'dxcompiler.dll','dxil.dll') {
        Copy-Item -LiteralPath (Join-Path $dxc "bin\x64\$dll") -Destination $stage
    }
    foreach ($notice in 'LICENCE-MIT.txt','LICENSE-LLVM.txt','LICENSE-MS.txt') {
        Copy-Item -LiteralPath (Join-Path $dxc $notice) -Destination (Join-Path $stage "licenses\DXC-$notice")
    }
    $redistRoot = Join-Path ${env:ProgramFiles} 'Microsoft Visual Studio'
    $runtime = Get-ChildItem -LiteralPath $redistRoot -Filter vcruntime140.dll -File -Recurse -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -match '\\MSVC\\[^\\]+\\x64\\Microsoft\.VC\d+\.CRT\\vcruntime140\.dll$' } |
        Sort-Object FullName -Descending | Select-Object -First 1
    if (-not $runtime) { throw 'The x64 Visual C++ runtime DLL is missing.' }
    Copy-Item -LiteralPath $runtime.FullName -Destination (Join-Path $stage 'vcruntime140.dll')
    Set-Content -LiteralPath (Join-Path $stage 'portable.txt') -Value 'Carmine portable mode' -Encoding ascii
    @(
        'Carmine is an offline desktop PDF editor.'
        'Run carmine.exe, then open or drop a PDF.'
        'Documents stay on your device. No network is required.'
    ) | Set-Content -LiteralPath (Join-Path $stage 'README.txt') -Encoding utf8
    if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::Open($zip, [IO.Compression.ZipArchiveMode]::Create)
    try {
        $stageFull = [IO.Path]::GetFullPath($stage).TrimEnd([IO.Path]::DirectorySeparatorChar)
        foreach ($file in Get-ChildItem -LiteralPath $stage -File -Recurse) {
            $relative = $file.FullName.Substring($stageFull.Length + 1).Replace('\', '/')
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                $archive, $file.FullName, "windows/$relative", [IO.Compression.CompressionLevel]::Optimal
            ) | Out-Null
        }
    } finally {
        $archive.Dispose()
    }
    $compiler = 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe'
    if (-not (Test-Path -LiteralPath $compiler)) { throw 'Inno Setup 6 is missing.' }
    & $compiler "/DMyAppVersion=$version" (Join-Path $PSScriptRoot 'Carmine.iss')
    if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed.' }
    Write-Output $zip
    Write-Output (Join-Path $release 'Carmine-Setup-windows-x64.exe')
} finally {
    Pop-Location
}
