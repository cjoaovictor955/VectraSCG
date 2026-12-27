[CmdletBinding()]
param([switch]$Embedded)
$ErrorActionPreference = 'Stop'
if ($Embedded) {
    # O processo filho pode herdar módulos do PowerShell 7 incompatíveis com o 5.1.
    $env:PSModulePath = [IO.Path]::Combine($PSHOME, 'Modules')
    $ProgressPreference = 'SilentlyContinue'
}
$projectRoot = Split-Path -Parent $PSScriptRoot
$toolsRoot = Join-Path $projectRoot 'tools'
$destination = Join-Path $toolsRoot 'scrcpy'
$version = '5.0.1'
$expectedHash = 'b12a2c4ee8be317422451fc7dcf8ee20a71b5ea7ef9ad73ddd825a25316227a5'
$url = "https://github.com/Genymobile/scrcpy/releases/download/v$version/scrcpy-win64-v$version.zip"

function Assert-VectraTools([string]$Folder) {
    $expected = @{}
    foreach ($row in (Get-Content -LiteralPath (Join-Path $PSScriptRoot "scrcpy-$version.sha256"))) {
        if ($row -cnotmatch '^([0-9a-f]{64})  ([a-zA-Z0-9_.-]+)$') { throw 'Manifesto de ferramentas inválido.' }
        $expected[$Matches[2]] = $Matches[1]
    }
    if ($expected.Count -ne 16 -or ((Get-Item -LiteralPath $Folder).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Origem das ferramentas inválida.'
    }
    foreach ($file in (Get-ChildItem -LiteralPath $Folder -Force)) {
        if ($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Pasta ou link inesperado nas ferramentas.' }
        if ($file.Name -ceq 'vectra-tools-version.txt' -and $file.Length -le 32) { continue }
        if (!$expected.ContainsKey($file.Name) -or (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash -ne $expected[$file.Name]) {
            throw "Arquivo inesperado ou alterado na distribuição do scrcpy: $($file.Name)"
        }
        $expected.Remove($file.Name)
    }
    if ($expected.Count) { throw 'A distribuição do scrcpy está incompleta.' }
}

function Assert-LocalDirectory([string]$Folder) {
    $item = Get-Item -LiteralPath $Folder -Force
    if (!$item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'A instalação exige uma pasta local sem links.'
    }
}

if (-not [Environment]::Is64BitOperatingSystem -or $env:PROCESSOR_ARCHITECTURE -eq 'ARM64') {
    throw 'Este pacote exige Windows x64.'
}
Assert-LocalDirectory $projectRoot
[IO.Directory]::CreateDirectory($toolsRoot) | Out-Null
Assert-LocalDirectory $toolsRoot
if (Test-Path -LiteralPath $destination) {
    Assert-LocalDirectory $destination
    if ([IO.Directory]::GetFileSystemEntries($destination).Length) {
        Assert-VectraTools $destination
        Write-Host "Ferramentas já instaladas: $destination"
        exit 0
    }
}

# No app, a pasta temporária também é limpa pelo Rust se o processo for interrompido.
$stageRoot = if ($Embedded) { $PSScriptRoot } else { $toolsRoot }
$staging = Join-Path $stageRoot ('.download-' + [Guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($staging) | Out-Null
Assert-LocalDirectory $staging
try {
    $archive = Join-Path $staging 'scrcpy.zip'
    Write-Host "Baixando scrcpy $version da distribuição oficial..."
    # O PowerShell 5.1 interpreta colchetes no caminho de -OutFile como curingas.
    Push-Location -LiteralPath $staging
    try {
        Invoke-WebRequest -Uri $url -OutFile 'scrcpy.zip' -UseBasicParsing -TimeoutSec 90
    } catch {
        throw "VECTRA_DOWNLOAD_FAILED: $($_.Exception.Message)"
    } finally {
        Pop-Location
    }
    $actualHash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actualHash -ne $expectedHash) { throw 'VECTRA_HASH_FAILED: SHA-256 divergente. Nenhum executável foi instalado.' }
    $unpacked = Join-Path $staging 'unpacked'
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::ExtractToDirectory($archive, $unpacked)
    $payload = Join-Path $unpacked "scrcpy-win64-v$version"
    Assert-VectraTools $payload
    foreach ($required in @('adb.exe', 'scrcpy.exe', 'scrcpy-server')) {
        if (-not (Test-Path -LiteralPath (Join-Path $payload $required))) { throw "Distribuição incompleta: $required" }
    }
    Set-Content -LiteralPath (Join-Path $payload 'vectra-tools-version.txt') -Value $version -Encoding ASCII
    Assert-LocalDirectory $toolsRoot
    if (Test-Path -LiteralPath $destination) {
        Assert-LocalDirectory $destination
        # Delete(false) falha se outro processo tiver adicionado qualquer arquivo.
        [IO.Directory]::Delete($destination, $false)
    }
    [IO.Directory]::Move($payload, $destination)
    Write-Host "Ferramentas verificadas e instaladas: $destination"
}
finally {
    $resolvedStaging = [IO.Path]::GetFullPath($staging)
    if ([IO.Path]::GetDirectoryName($resolvedStaging) -eq [IO.Path]::GetFullPath($stageRoot) -and
        (Split-Path -Leaf $resolvedStaging).StartsWith('.download-') -and
        (Test-Path -LiteralPath $resolvedStaging)) {
        Assert-LocalDirectory $stageRoot
        Assert-LocalDirectory $resolvedStaging
        Remove-Item -LiteralPath $resolvedStaging -Recurse
    }
}
