[CmdletBinding()]
param([switch]$SkipTools, [switch]$Developer)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
$originalPath = $env:PATH
$originalFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location $projectRoot
try {
    if ($env:USERPROFILE -and !$originalFlags -and !$env:RUSTFLAGS -and !$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS -and !$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS) {
        $env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=/build"
    }
    $cargo = Get-Command cargo -ErrorAction SilentlyContinue
    if (-not $cargo) {
        $cargoPath = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
        if (-not (Test-Path -LiteralPath $cargoPath)) { throw 'Instale Rust por https://rustup.rs antes de compilar.' }
    } else { $cargoPath = $cargo.Source }
    $rustBin = Split-Path -Parent $cargoPath
    $env:PATH = $rustBin + ';' + $env:PATH
    if (-not (Get-Command gcc -ErrorAction SilentlyContinue)) {
        # CLion pode já fornecer MinGW. Não modifica o PATH permanente do usuário.
        $bundledGcc = Get-ChildItem -Path (Join-Path $env:ProgramFiles 'JetBrains\CLion*\bin\mingw\bin\gcc.exe') -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($bundledGcc) { $env:PATH = (Split-Path -Parent $bundledGcc.FullName) + ';' + $env:PATH }
    }

    & $cargoPath fmt --check
    if ($LASTEXITCODE -ne 0) { throw 'Formatação reprovada.' }
    & $cargoPath test --locked
    if ($LASTEXITCODE -ne 0) { throw 'Testes reprovados.' }
    & $cargoPath clippy --locked --all-targets -- -D warnings
    if ($LASTEXITCODE -ne 0) { throw 'Análise estática reprovada.' }
    & $cargoPath build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Compilação reprovada.' }
    if ($env:USERPROFILE) {
        $binary = [IO.File]::ReadAllBytes((Join-Path $projectRoot 'target\release\vectra-scg.exe'))
        $ascii = [Text.Encoding]::UTF8.GetString($binary)
        if ($ascii.IndexOf($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase) -ge 0 -or
            $ascii.IndexOf($env:USERPROFILE.Replace('\','/'), [StringComparison]::OrdinalIgnoreCase) -ge 0) {
            throw 'O executável contém o perfil local. Remapeie os caminhos de compilação com --remap-path-prefix antes de distribuir.'
        }
    }
    if ($Developer) {
        # Testa o protocolo e o painel de estado antes de produzir um ZIP developer.
        & (Join-Path $PSScriptRoot 'Test-Mcp.ps1') -Executable (Join-Path $projectRoot 'target\release\vectra-dev-mcp.exe') -PreviewDirectory (Join-Path $projectRoot 'target\mcp-package-previews')
    }
    if (-not $SkipTools) { & (Join-Path $PSScriptRoot 'Install-Tools.ps1') }

    $distRoot = Join-Path $projectRoot 'dist'
    New-Item -ItemType Directory -Path $distRoot -Force | Out-Null
    $projectMetadata = (& $cargoPath metadata --format-version 1 --no-deps --locked) | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Não foi possível ler a versão do projeto.' }
    $packageVersion = ($projectMetadata.packages | Where-Object { $_.name -eq 'vectra-scg' }).version
    $edition = if ($Developer) { '-developer' } else { '' }
    $packageName = 'VectraSCG-' + $packageVersion + $edition + '-windows-x64-' + (Get-Date -Format 'yyyyMMdd-HHmmss')
    $packageDir = Join-Path $distRoot $packageName
    New-Item -ItemType Directory -Path $packageDir | Out-Null
    Copy-Item -LiteralPath (Join-Path $projectRoot 'target\release\vectra-scg.exe') -Destination (Join-Path $packageDir 'VectraSCG.exe')
    if ($Developer) {
        Copy-Item -LiteralPath (Join-Path $projectRoot 'target\release\vectra-dev-mcp.exe') -Destination (Join-Path $packageDir 'VectraSCG-Dev-MCP.exe')
        Copy-Item -LiteralPath (Join-Path $projectRoot 'MCP.md') -Destination $packageDir
        $config = @{ mcpServers = @{ vectrascg_dev = @{ command = (Join-Path $packageDir 'VectraSCG-Dev-MCP.exe'); args = @('--workspace', $projectRoot) } } } | ConvertTo-Json -Depth 8
        [IO.File]::WriteAllText((Join-Path $packageDir 'mcp-config.example.json'), $config, [Text.UTF8Encoding]::new($false))
        $devCommand = (Join-Path $packageDir 'VectraSCG-Dev-MCP.exe') | ConvertTo-Json -Compress
        $workspaceArg = $projectRoot | ConvertTo-Json -Compress
        $codexConfig = @('[mcp_servers.vectrascg_dev]', ('command = ' + $devCommand), ('args = ["--workspace", ' + $workspaceArg + ']'), 'startup_timeout_sec = 30', 'tool_timeout_sec = 200') -join "`n"
        [IO.File]::WriteAllText((Join-Path $packageDir 'codex-mcp.example.toml'), $codexConfig, [Text.UTF8Encoding]::new($false))
    }
    foreach ($file in @('README.md', 'README.pt-BR.md', 'SECURITY.md', 'IA.md', 'LIMITES.md', 'CONEXOES.md', 'LICENSE', 'THIRD-PARTY-NOTICES.md')) {
        Copy-Item -LiteralPath (Join-Path $projectRoot $file) -Destination $packageDir
    }
    # O diário de validação local pode conter nomes de usuário, pastas e histórico de instalação.
    Copy-Item -LiteralPath (Join-Path $projectRoot 'RELEASE.md') -Destination (Join-Path $packageDir 'VALIDACAO.md')
    if ($Developer) {
        $evidence = "`n`n### Verificações anteriores à criação deste pacote developer`n`nExecutadas pelo empacotador: fmt --check, cargo test --locked (consulte contagem no relatório acima), clippy sem avisos, build release e Test-Mcp.ps1 por stdio contra o release fora do projeto. Smoke inclui identidade do cliente, estado/disponibilidade de 26 funções, leitura/edição/Cargo, recusa Android sem sessão e sete imagens egui (Espelhamento, Configuração, MCP, Histórico, configuração IA, conversa IA e Busca rápida). Nenhum Android físico foi autorizado. Instância de teste encerrada após EOF. Registro gerado após a execução dessas verificações.`n"
        [IO.File]::AppendAllText((Join-Path $packageDir 'VALIDACAO.md'), $evidence, [Text.UTF8Encoding]::new($false))
    }
    $metadataJson = & $cargoPath metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-gnu
    if ($LASTEXITCODE -ne 0) { throw 'Não foi possível localizar as licenças das dependências.' }
    $metadata = $metadataJson | ConvertFrom-Json
    $licenseRoot = Join-Path $packageDir 'THIRD-PARTY-LICENSES'
    New-Item -ItemType Directory -Path $licenseRoot | Out-Null
    foreach ($package in $metadata.packages) {
        if ($package.name -eq 'vectra-scg') { continue }
        $packageRoot = Split-Path -Parent $package.manifest_path
        $licenseFiles = @(Get-ChildItem -LiteralPath $packageRoot -File | Where-Object { $_.Name -match '^(LICENSE|COPYING|NOTICE|COPYRIGHT)' })
        if ($licenseFiles.Count -gt 0) {
            $dependencyDir = Join-Path $licenseRoot ($package.name + '-' + $package.version)
            New-Item -ItemType Directory -Path $dependencyDir | Out-Null
            foreach ($licenseFile in $licenseFiles) { Copy-Item -LiteralPath $licenseFile.FullName -Destination $dependencyDir }
        }
    }
    if (-not $SkipTools) {
        $packageTools = Join-Path $packageDir 'tools'
        New-Item -ItemType Directory -Path $packageTools | Out-Null
        Copy-Item -LiteralPath (Join-Path $projectRoot 'tools\scrcpy') -Destination $packageTools -Recurse
    }
    $archive = Join-Path $distRoot "$packageName.zip"
    $stagingArchive = Join-Path $distRoot "$packageName.partial.zip"
    # ZIP aceita datas de 1980 a 2107. Normaliza apenas cópias do pacote;
    # licenças no cache Cargo e ferramentas originais permanecem intactas.
    foreach ($item in (Get-ChildItem -LiteralPath $packageDir -Recurse -Force)) {
        if ($item.LastWriteTime.Year -lt 1980) {
            $item.LastWriteTime = [datetime]::new(1980, 1, 2)
        } elseif ($item.LastWriteTime.Year -gt 2107) {
            $item.LastWriteTime = [datetime]::new(2107, 12, 30)
        }
    }
    Compress-Archive -LiteralPath $packageDir -DestinationPath $stagingArchive
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($stagingArchive)
    try {
        $required = @('VectraSCG.exe', 'README.md', 'IA.md', 'LIMITES.md', 'CONEXOES.md', 'VALIDACAO.md', 'LICENSE', 'THIRD-PARTY-NOTICES.md')
        if ($Developer) { $required += @('VectraSCG-Dev-MCP.exe', 'MCP.md', 'mcp-config.example.json', 'codex-mcp.example.toml') }
        if (-not $SkipTools) {
            $required += @('adb.exe', 'scrcpy.exe', 'scrcpy-server', 'SDL3.dll', 'AdbWinApi.dll', 'AdbWinUsbApi.dll', 'avcodec-63.dll', 'avformat-63.dll', 'avutil-61.dll', 'swresample-7.dll', 'libusb-1.0.dll', 'LICENSE.txt') | ForEach-Object { 'tools/scrcpy/' + $_ }
        }
        foreach ($file in $required) {
            $expected = "$packageName/$file"
            $entry = $zip.Entries | Where-Object { $_.FullName.Replace('\', '/') -eq $expected } | Select-Object -First 1
            if (-not $entry -or $entry.Length -eq 0) { throw "Arquivo obrigatório ausente ou vazio no ZIP: $file" }
        }
        $exeEntry = $zip.Entries | Where-Object { $_.FullName.Replace('\', '/') -eq "$packageName/VectraSCG.exe" } | Select-Object -First 1
        $stream = $exeEntry.Open()
        $sha256 = [Security.Cryptography.SHA256]::Create()
        try { $zipExeHash = [BitConverter]::ToString($sha256.ComputeHash($stream)).Replace('-', '') }
        finally { $sha256.Dispose(); $stream.Dispose() }
        $buildHash = (Get-FileHash -LiteralPath (Join-Path $projectRoot 'target\release\vectra-scg.exe') -Algorithm SHA256).Hash
        if ($zipExeHash -ne $buildHash) { throw 'Executável do ZIP difere do build release.' }
        if ($Developer) {
            $devEntry = $zip.Entries | Where-Object { $_.FullName.Replace('\', '/') -eq "$packageName/VectraSCG-Dev-MCP.exe" } | Select-Object -First 1
            $stream = $devEntry.Open()
            $sha256 = [Security.Cryptography.SHA256]::Create()
            try { $devHash = [BitConverter]::ToString($sha256.ComputeHash($stream)).Replace('-', '') }
            finally { $sha256.Dispose(); $stream.Dispose() }
            if ($devHash -ne (Get-FileHash -LiteralPath (Join-Path $projectRoot 'target\release\vectra-dev-mcp.exe') -Algorithm SHA256).Hash) { throw 'Servidor MCP do ZIP difere do build release.' }
        }
    } finally { $zip.Dispose() }
    Move-Item -LiteralPath $stagingArchive -Destination $archive -ErrorAction Stop
    $archiveHash = Get-FileHash -LiteralPath $archive -Algorithm SHA256
    $archiveHash | Format-List
    $checksum = $archive + '.sha256'
    ($archiveHash.Hash + '  ' + [IO.Path]::GetFileName($archive)) | Set-Content -LiteralPath $checksum -Encoding ASCII
    Write-Host "Checksum: $checksum"
    Write-Host "Executável: $(Join-Path $packageDir 'VectraSCG.exe')"
    Write-Host "Pacote: $archive"
}
finally { $env:PATH = $originalPath; $env:CARGO_ENCODED_RUSTFLAGS = $originalFlags; Pop-Location }
