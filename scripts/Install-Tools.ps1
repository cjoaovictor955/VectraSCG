[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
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

if (-not [Environment]::Is64BitOperatingSystem -or $env:PROCESSOR_ARCHITECTURE -eq 'ARM64') {
    throw 'Este pacote usa Windows x64. Em ARM64, instale a distribuição apropriada do scrcpy e defina VECTRA_TOOL_DIR.'
}
if (Test-Path -LiteralPath $destination) {
    Assert-VectraTools $destination
    $marker = Join-Path $destination 'vectra-tools-version.txt'
    if ((Test-Path -LiteralPath $marker) -and (Get-Content -LiteralPath $marker -Raw).Trim() -eq $version -and
        (Test-Path -LiteralPath (Join-Path $destination 'adb.exe')) -and
        (Test-Path -LiteralPath (Join-Path $destination 'scrcpy.exe'))) {
        Write-Host "Ferramentas já instaladas: $destination"
        exit 0
    }
    throw "O diretório $destination já existe. Preserve ou renomeie essa instalação antes de preparar outra."
}

New-Item -ItemType Directory -Path $toolsRoot -Force | Out-Null
$staging = Join-Path $toolsRoot ('.download-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $staging | Out-Null
try {
    $archive = Join-Path $staging 'scrcpy.zip'
    Write-Host "Baixando scrcpy $version da distribuição oficial..."
    Invoke-WebRequest -Uri $url -OutFile $archive -UseBasicParsing
    $actualHash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actualHash -ne $expectedHash) { throw 'SHA-256 divergente. Nenhum executável foi instalado.' }
    $unpacked = Join-Path $staging 'unpacked'
    Expand-Archive -LiteralPath $archive -DestinationPath $unpacked
    $payload = Join-Path $unpacked "scrcpy-win64-v$version"
    Assert-VectraTools $payload
    foreach ($required in @('adb.exe', 'scrcpy.exe', 'scrcpy-server')) {
        if (-not (Test-Path -LiteralPath (Join-Path $payload $required))) { throw "Distribuição incompleta: $required" }
    }
    # Os caminhos de origem/destino pertencem à pasta tools deste projeto.
    $absoluteTools = [IO.Path]::GetFullPath($toolsRoot).TrimEnd('\') + '\'
    foreach ($candidate in @($payload, $destination)) {
        if (-not [IO.Path]::GetFullPath($candidate).StartsWith($absoluteTools, [StringComparison]::OrdinalIgnoreCase)) {
            throw 'Caminho de instalação fora do projeto.'
        }
    }
    Move-Item -LiteralPath $payload -Destination $destination
    Set-Content -LiteralPath (Join-Path $destination 'vectra-tools-version.txt') -Value $version -Encoding ASCII
    Write-Host "Ferramentas verificadas e instaladas: $destination"
}
finally {
    $resolvedStaging = [IO.Path]::GetFullPath($staging)
    $resolvedTools = [IO.Path]::GetFullPath($toolsRoot).TrimEnd('\') + '\'
    if ($resolvedStaging.StartsWith($resolvedTools, [StringComparison]::OrdinalIgnoreCase) -and
        (Split-Path -Leaf $resolvedStaging).StartsWith('.download-') -and
        (Test-Path -LiteralPath $resolvedStaging)) {
        Remove-Item -LiteralPath $resolvedStaging -Recurse -Force
    }
}
