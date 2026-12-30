[CmdletBinding()]
param(
    [string]$Executable,
    [string]$PreviewDirectory,
    [switch]$LayoutAudit,
    [switch]$IdleOnly,
    [string]$UpdateExecutable
)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
if (-not $Executable) { $Executable = Join-Path $projectRoot 'target\release\vectra-dev-mcp.exe' }
if (-not $PreviewDirectory) { $PreviewDirectory = Join-Path $projectRoot 'target\mcp-previews' }
$Executable = (Resolve-Path -LiteralPath $Executable).Path
if (-not $UpdateExecutable) { $UpdateExecutable = $Executable }
$UpdateExecutable = (Resolve-Path -LiteralPath $UpdateExecutable).Path
$fixture = Join-Path $projectRoot ('target\mcp-smoke-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path (Join-Path $fixture 'src') -Force | Out-Null
New-Item -ItemType Directory -Path $PreviewDirectory -Force | Out-Null
$PreviewDirectory = (Resolve-Path -LiteralPath $PreviewDirectory).Path
$utf8 = [Text.UTF8Encoding]::new($false)
[IO.File]::WriteAllText((Join-Path $fixture 'Cargo.toml'), "[package]`nname='vectra-mcp-smoke'`nversion='0.1.0'`nedition='2024'`n", $utf8)
[IO.File]::WriteAllText((Join-Path $fixture 'Cargo.lock'), "version = 4`n[[package]]`nname = 'vectra-mcp-smoke'`nversion = '0.1.0'`n", $utf8)
[IO.File]::WriteAllText((Join-Path $fixture 'src\main.rs'), "fn main() {}`n", $utf8)
$info = [Diagnostics.ProcessStartInfo]::new()
$info.FileName = $Executable
$info.Arguments = '--workspace "' + $fixture + '"'
$info.WorkingDirectory = $env:TEMP
$info.UseShellExecute = $false
# As cópias e a poda de runtime dos dois clientes ficam na sessão descartável.
$info.EnvironmentVariables['LOCALAPPDATA'] = Join-Path $fixture 'target\mcp-local'
$info.CreateNoWindow = $true
$info.RedirectStandardInput = $true
$info.RedirectStandardOutput = $true
$info.RedirectStandardError = $true
$info.StandardOutputEncoding = $utf8
$info.StandardErrorEncoding = $utf8
$process = [Diagnostics.Process]::new()
$process.StartInfo = $info
if (-not ('VectraMcpWindowProbe' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class VectraMcpWindowProbe {
    private delegate bool Visitor(IntPtr window, IntPtr data);
    [DllImport("user32.dll")] private static extern bool EnumWindows(Visitor visitor, IntPtr data);
    [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll")] private static extern bool PostMessage(IntPtr window, uint message, IntPtr wparam, IntPtr lparam);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] private static extern int GetWindowText(IntPtr window, StringBuilder text, int capacity);
    public static int Count(int pid) { return Inspect(pid, false); }
    public static int CloseVisible(int pid) { return Inspect(pid, true); }
    private static int Inspect(int pid, bool close) {
        int count = 0;
        EnumWindows(delegate(IntPtr window, IntPtr data) {
            uint owner; GetWindowThreadProcessId(window, out owner);
            var title = new StringBuilder(256);
            GetWindowText(window, title, title.Capacity);
            // Winit tem uma janela interna de mensagens visível e sem título; não é a interface.
            if (owner == (uint)pid && IsWindowVisible(window) && title.ToString().StartsWith("VectraSCG", StringComparison.Ordinal)) {
                count++;
                if (close) PostMessage(window, 0x0010, IntPtr.Zero, IntPtr.Zero);
            }
            return true;
        }, IntPtr.Zero);
        return count;
    }
}
'@
}
$script:nextId = 0
$script:catalogChanges = 0
function Send-Rpc($message) {
    $process.StandardInput.WriteLine(($message | ConvertTo-Json -Depth 20 -Compress))
    $process.StandardInput.Flush()
}
function Invoke-Rpc([string]$method, $params, [int]$timeoutMs = 25000) {
    $script:nextId++
    $id = $script:nextId
    Send-Rpc @{ jsonrpc = '2.0'; id = $id; method = $method; params = $params }
    $deadline = [Diagnostics.Stopwatch]::StartNew()
    do {
        $read = $process.StandardOutput.ReadLineAsync()
        $remaining = $timeoutMs - [int]$deadline.ElapsedMilliseconds
        if ($remaining -le 0 -or -not $read.Wait($remaining)) { throw "Timeout no método $method." }
        if ($null -eq $read.Result) { throw "Servidor encerrou durante $method." }
        $reply = $read.Result | ConvertFrom-Json
        if ($reply.method -eq 'notifications/tools/list_changed') { $script:catalogChanges++ }
    } while ($reply.method -and $null -eq $reply.id)
    if ($reply.id -ne $id -or $reply.error) { throw "Resposta JSON-RPC inválida para $method." }
    return $reply.result
}
function Expect-RpcError($message, [int]$expectedCode) {
    Send-Rpc $message
    $read = $process.StandardOutput.ReadLineAsync()
    if (-not $read.Wait(5000) -or $null -eq $read.Result) { throw 'Protocolo inválido encerrou/travou a conexão.' }
    $reply = $read.Result | ConvertFrom-Json
    if ($reply.error.code -ne $expectedCode) { throw ('Código de erro inesperado: '+($reply|ConvertTo-Json -Compress)) }
}
function Invoke-Tool([string]$name, $arguments, [int]$timeoutMs = 25000) {
    $result = Invoke-Rpc 'tools/call' @{ name = $name; arguments = $arguments } $timeoutMs
    if ($result.isError) { throw "Falha em $name : $($result.content[0].text)" }
    return $result
}
$fixturePassed = $false
try {
    if (-not $process.Start()) { throw 'Não foi possível iniciar o servidor.' }
    $diagnostic = $process.StandardError.ReadToEndAsync()
    Expect-RpcError @{jsonrpc='1.0';id=999;method='ping'} -32600
    Expect-RpcError @{jsonrpc='2.0';id=$true;method='ping'} -32600
    Expect-RpcError @{jsonrpc='2.0';id=998;method='initialize';params=@{clientInfo=@{}}} -32602
    $process.StandardInput.WriteLine('{');$process.StandardInput.Flush()
    $malformed = $process.StandardOutput.ReadLineAsync()
    if (-not $malformed.Wait(5000) -or ($malformed.Result|ConvertFrom-Json).error.code -ne -32700) { throw 'JSON malformado não recebeu parse error.' }
    $null = Invoke-Rpc 'ping' @{}
    $init = Invoke-Rpc 'initialize' @{ protocolVersion = '2025-11-25'; capabilities = @{}; clientInfo = @{ name = 'vectra-smoke'; title = 'Cliente MCP de teste'; version = '1' } }
    if ($init.protocolVersion -ne '2025-11-25') { throw 'Versão de protocolo incorreta.' }
    Send-Rpc @{ jsonrpc = '2.0'; method = 'notifications/initialized' }
    # Notificação não pode receber resposta, nem contaminar o próximo pedido.
    Send-Rpc @{jsonrpc='2.0';method='tools/list'}
    $null = Invoke-Rpc 'ping' @{}
    $withoutArguments = Invoke-Rpc 'tools/call' @{name='vectra_dev_runtime'}
    if ($withoutArguments.isError) { throw 'arguments opcional foi recusado.' }
    $tools = Invoke-Rpc 'tools/list' @{}
    if ($tools.tools.Count -ne 26 -or 'vectra_dev_write' -notin $tools.tools.name -or 'vectra_dev_capture' -notin $tools.tools.name) { throw 'Catálogo MCP incompleto.' }
    foreach ($name in 'vectra_dev_tree','vectra_dev_read_range') {
        if (-not ($tools.tools | Where-Object { $_.name -eq $name }).annotations.readOnlyHint) { throw "Consulta de leitura ausente no catálogo MCP ($name)." }
    }
    # Abrir dois clientes e consultar metadados nunca deve iniciar OpenGL/janelas.
    for ($probe=0; $probe -lt 4; $probe++) {
        $null = Invoke-Rpc 'tools/list' @{}
        $null = Invoke-Rpc 'ping' @{}
    }
    $idle = (Invoke-Tool 'vectra_dev_runtime' @{}).structuredContent
    if ($idle.transport_pid -ne $process.Id -or -not $idle.supervisor_pid -or $idle.supervisor_pid -eq $process.Id -or $idle.supervisor_updates -ne 0) { throw 'Supervisor não está isolado do transporte.' }
    Send-Rpc @{jsonrpc='2.0';id='vectra-internal-1';method='vectra/retire';params=@{}}
    $privateProbe = $process.StandardOutput.ReadLineAsync()
    if (-not $privateProbe.Wait(5000) -or ($privateProbe.Result | ConvertFrom-Json).error.code -ne -32601) { throw 'Cliente teve acesso ao protocolo privado.' }
    if ($idle.backend_pid) { throw 'Descoberta MCP abriu processo de interface.' }
    $null = Invoke-Tool 'vectra_dev_reload' @{}
    foreach ($bad in @(
        @{name='vectra_dev_tree';arguments=@{max_depth=9}},
        @{name='vectra_dev_read_range';arguments=@{path='src/main.rs';start_line=0}}
    )) {
        if (-not (Invoke-Rpc 'tools/call' $bad).isError) { throw 'Paginação inválida aceita pelo supervisor.' }
    }
    $invalidDesign = Invoke-Rpc 'tools/call' @{name='vectra_dev_ui';arguments=@{page='mirror';design='nonexistent-vectra-design'}}
    if (-not $invalidDesign.isError) { throw 'Design inválido aceito.' }
    $invalid = Invoke-Rpc 'tools/call' @{name='vectra_dev_ui';arguments=@{page='inexistente'}}
    if (-not $invalid.isError) { throw 'Preview inválido aceito.' }
    $script:nextId++
    Send-Rpc @{jsonrpc='2.0';id=$script:nextId;method='resources/list';params=@{}}
    $readProbe = $process.StandardOutput.ReadLineAsync()
    if (-not $readProbe.Wait(5000)) { throw 'Método não suportado travou.' }
    $unsupported = $readProbe.Result | ConvertFrom-Json
    if ($unsupported.id -ne $script:nextId -or $unsupported.error.code -ne -32601) { throw 'Resposta ao método não suportado incorreta.' }
    $first = $process
    $second = [Diagnostics.Process]::new()
    $second.StartInfo = $info
    try {
        if (-not $second.Start()) { throw 'Segundo cliente não iniciou.' }
        $secondError = $second.StandardError.ReadToEndAsync()
        $process = $second
        $older = Invoke-Rpc 'initialize' @{protocolVersion='2025-06-18';capabilities=@{};clientInfo=@{name='vectra-idle-second';version='1'}}
        if ($older.protocolVersion -ne '2025-06-18') { throw 'Versão MCP suportada não foi negociada.' }
        Send-Rpc @{jsonrpc='2.0';method='notifications/initialized'}
        $null = Invoke-Rpc 'tools/list' @{}
        $secondIdle = (Invoke-Tool 'vectra_dev_runtime' @{}).structuredContent
        if ($secondIdle.backend_pid -or [VectraMcpWindowProbe]::Count($second.Id)) { throw 'Segundo cliente abriu interface.' }
    } finally {
        $process = $first
        $second.StandardInput.Close()
        if (-not $second.WaitForExit(5000)) { $second.Kill(); throw 'Segundo cliente não encerrou.' }
        $second.Dispose()
    }
    if ((Invoke-Tool 'vectra_dev_runtime' @{}).structuredContent.backend_pid) { throw 'Probes abriram uma interface.' }
    Write-Host 'Protocolo validado: recuperação após erros, arguments opcional, negociação e notificações sem resposta.'
    Write-Host 'Inicialização silenciosa aprovada: dois clientes, catálogo repetido, ping, reload ocioso e probes inválidos sem interface.'
    if ($IdleOnly) {
        $fixturePassed = $true
        return
    }
    $status = Invoke-Tool 'vectra_status' @{}
    # Mesmo com o prefixo de RPC interna, este ID pertence ao cliente externo.
    $clientId = 'vectra-internal-1'
    Send-Rpc @{jsonrpc='2.0';id=$clientId;method='tools/call';params=@{name='vectra_dev_read_range';arguments=@{path='src/main.rs'}}}
    $clientRead = $process.StandardOutput.ReadLineAsync()
    if (-not $clientRead.Wait(5000) -or $null -eq $clientRead.Result) { throw 'Resposta com ID do cliente não chegou.' }
    $clientReply = $clientRead.Result | ConvertFrom-Json
    if ($clientReply.id -cne $clientId -or $clientReply.result.structuredContent.content -cne "fn main() {}`n") {
        throw 'O supervisor alterou o ID ou o conteúdo da resposta do backend.'
    }
    if (-not $status.structuredContent.developer_mode -or $status.structuredContent.session_id -or $status.structuredContent.permissions.enabled) { throw 'MCP não iniciou isolado e sem autorização Android.' }
    $mcp = $status.structuredContent.mcp
    if (-not $mcp.enabled -or -not $mcp.connected -or $mcp.client.name -ne 'vectra-smoke' -or $mcp.ai.model -or $mcp.functions.Count -ne 26) { throw 'Estado MCP ou identidade do cliente incorretos.' }
    foreach ($name in 'vectra_dev_tree','vectra_dev_read_range') {
        if (-not ($mcp.functions | Where-Object { $_.name -eq $name }).enabled) { throw "Consulta indisponível no workspace de teste ($name)." }
    }
    if (-not ($mcp.functions | Where-Object { $_.name -eq 'vectra_dev_write' }).enabled -or ($mcp.functions | Where-Object { $_.name -eq 'vectra_screen' }).enabled) { throw 'Disponibilidade das funções MCP incorreta.' }
    Start-Sleep -Milliseconds 300
    $noDevice = Invoke-Rpc 'tools/call' @{name='vectra_request_session';arguments=@{serial='vectra-mcp-inexistent-smoke-serial'}}
    if (-not $noDevice.isError) { throw 'Pedido de sessão inválido aceito.' }
    $hidden = (Invoke-Tool 'vectra_dev_runtime' @{}).structuredContent
    if (-not $hidden.backend_pid -or [VectraMcpWindowProbe]::Count($hidden.backend_pid)) { throw ('Consulta de estado abriu janela visível: '+($hidden|ConvertTo-Json -Compress)+' count='+[VectraMcpWindowProbe]::Count($hidden.backend_pid)) }
    $report = (Invoke-Tool 'vectra_dev_diagnostics' @{}).structuredContent
    if ($null -eq $report.version -or $report.session.active) { throw 'Diagnóstico inicial incorreto.' }
    $search = (Invoke-Tool 'vectra_dev_search' @{path='src/main.rs';query='fn main';case_sensitive=$true}).structuredContent
    if ($search.total_matches -ne 1 -or $search.matches[0].line -ne 1) { throw 'Busca MCP incorreta.' }
    $files = Invoke-Tool 'vectra_dev_files' @{ path = 'src' }
    $source = Invoke-Tool 'vectra_dev_read' @{ path = 'src/main.rs' }
    [IO.File]::WriteAllText((Join-Path $fixture 'src\.env.test'), 'fixture', $utf8)
    [IO.File]::WriteAllText((Join-Path $fixture 'src\notas [1].txt'), "linha 1`r`nação", $utf8)
    $tree = (Invoke-Tool 'vectra_dev_tree' @{path='src';limit=1}).structuredContent
    if ($tree.total_entries -ne 2 -or $tree.entries[0].path -ne 'src/main.rs' -or $tree.next_offset -ne 1) { throw 'Árvore, ordenação ou exclusões incorretas.' }
    $tail = (Invoke-Tool 'vectra_dev_tree' @{path='src';offset=$tree.next_offset}).structuredContent
    if ($tail.entries[0].path -ne 'src/notas [1].txt' -or $null -ne $tail.next_offset) { throw 'Continuação da árvore incorreta.' }
    $range = (Invoke-Tool 'vectra_dev_read_range' @{path=$tail.entries[0].path;limit=1}).structuredContent
    if ($range.content -cne "linha 1`r`n" -or $range.next_line -ne 2 -or $range.total_lines -ne 2) { throw 'Primeira página de texto incorreta.' }
    $last = (Invoke-Tool 'vectra_dev_read_range' @{path=$range.path;start_line=$range.next_line;expected_sha256=$range.sha256}).structuredContent
    if ($last.content -cne 'ação' -or $null -ne $last.next_line) { throw 'Continuação de texto UTF-8 incorreta.' }
    $excluded = Invoke-Rpc 'tools/call' @{name='vectra_dev_read_range';arguments=@{path='src/.env.test'}}
    if (-not $excluded.isError -or [VectraMcpWindowProbe]::Count($hidden.backend_pid)) { throw 'Consulta acessou arquivo excluído ou abriu janela.' }
    $content = "fn main() { println!(`"MCP verificado`" ); }`n"
    $written = Invoke-Tool 'vectra_dev_write' @{ path = 'src/main.rs'; content = $content; expected_sha256 = $source.structuredContent.sha256 }
    if ([IO.File]::ReadAllText((Join-Path $fixture 'src\main.rs')) -ne $content) { throw 'Edição MCP não persistiu.' }
    $stale = Invoke-Rpc 'tools/call' @{ name = 'vectra_dev_write'; arguments = @{ path = 'src/main.rs'; content = 'stale'; expected_sha256 = $source.structuredContent.sha256 } }
    if (-not $stale.isError) { throw 'Edição com revisão antiga foi aceita.' }
    $staleRange = Invoke-Rpc 'tools/call' @{ name='vectra_dev_read_range'; arguments=@{ path='src/main.rs'; expected_sha256=$source.structuredContent.sha256 } }
    if (-not $staleRange.isError) { throw 'Leitura parcial aceitou revisão antiga.' }
    $denied = Invoke-Rpc 'tools/call' @{ name = 'vectra_command'; arguments = @{ session_id = 0; command = 'voltar' } }
    if (-not $denied.isError) { throw 'Comando Android sem sessão foi aceito.' }
    $outside = Invoke-Rpc 'tools/call' @{ name = 'vectra_dev_read'; arguments = @{ path = '../Cargo.toml' } }
    if (-not $outside.isError) { throw 'Navegação fora do workspace foi aceita.' }
    $cargo = Invoke-Tool 'vectra_dev_cargo' @{ command = 'check' } 200000
    $runtime = (Invoke-Tool 'vectra_dev_runtime' @{}).structuredContent
    $reloaded = (Invoke-Tool 'vectra_dev_reload' @{}).structuredContent
    if ($runtime.supervisor_pid -ne $reloaded.supervisor_pid -or $runtime.backend_pid -eq $reloaded.backend_pid) { throw 'Recarga perdeu supervisor ou não substituiu interface.' }
    if ([VectraMcpWindowProbe]::Count($reloaded.backend_pid)) { throw 'Recarga abriu janela sem pedido de preview.' }
    # Simula fechamento/crash somente do filho deste teste, sem Android autorizado.
    Stop-Process -Id $reloaded.backend_pid -ErrorAction Stop
    Start-Sleep -Milliseconds 250
    $recovered = (Invoke-Tool 'vectra_status' @{}).structuredContent
    if ($recovered.mcp.client.name -ne 'vectra-smoke' -or $recovered.permissions.enabled) { throw 'Recuperação alterou identidade/permissões.' }
    # Candidato de teste: overlay PE inofensivo diferencia o hash sem alterar código.
    # Nunca é distribuído nem substitui os binários de produção.
    $buildDir = Join-Path $fixture 'target/release'
    New-Item -ItemType Directory -Path $buildDir -Force | Out-Null
    $candidate = Join-Path $buildDir 'vectra-dev-mcp.exe'
    [IO.File]::WriteAllText($candidate, 'invalid build fixture', $utf8)
    [IO.File]::SetLastWriteTimeUtc($candidate, [DateTime]::UtcNow.AddSeconds(1))
    $deadline = [DateTime]::UtcNow.AddSeconds(20)
    do {
        Start-Sleep -Milliseconds 250
        $rejected = (Invoke-Tool 'vectra_dev_runtime' @{}).structuredContent
        if ([DateTime]::UtcNow -gt $deadline) { throw 'Candidato inválido não foi sinalizado.' }
    } until ($rejected.last_error)
    if ($rejected.supervisor_pid -ne $runtime.supervisor_pid -or $rejected.update_available -or -not $rejected.backend_pid) { throw 'Candidato inválido desalojou o supervisor funcional.' }
    $null = Invoke-Tool 'vectra_status' @{}
    $afterReject = (Invoke-Tool 'vectra_dev_reload' @{}).structuredContent
    if ($afterReject.supervisor_pid -ne $rejected.supervisor_pid -or
        -not $afterReject.backend_pid -or $afterReject.backend_pid -eq $rejected.backend_pid -or
        $afterReject.update_available -or $afterReject.last_error -ne $rejected.last_error) {
        throw 'Recarga local perdeu o diagnóstico ou reativou o build rejeitado.'
    }
    $beforeSwap = $script:catalogChanges
    Copy-Item -LiteralPath $UpdateExecutable -Destination $candidate
    if ($UpdateExecutable -eq $Executable) {
        $append = [IO.File]::Open($candidate, [IO.FileMode]::Append)
        try { $marker = $utf8.GetBytes('VectraSCG reload fixture'); $append.Write($marker, 0, $marker.Length) } finally { $append.Dispose() }
    }
    [IO.File]::SetLastWriteTimeUtc($candidate, [DateTime]::UtcNow.AddSeconds(1))
    $deadline = [DateTime]::UtcNow.AddSeconds(25)
    do {
        Start-Sleep -Milliseconds 250
        $updated = (Invoke-Tool 'vectra_dev_runtime' @{}).structuredContent
        if ([DateTime]::UtcNow -gt $deadline) { throw ('Atualização automática não ocorreu: '+($updated | ConvertTo-Json -Compress)) }
    } while ($updated.supervisor_updates -lt 1)
    if ($script:catalogChanges -le $beforeSwap) { throw 'Catálogo não sinalizou a troca.' }
    if ($updated.reloads -lt 2 -or $updated.transport_pid -ne $process.Id -or $updated.last_error -or $updated.sha256 -ne (Get-FileHash -LiteralPath $candidate).Hash) { throw 'Build não assumiu o transporte original.' }
    if ($updated.supervisor_pid -eq $runtime.supervisor_pid -or [IO.Path]::GetFullPath($updated.loaded_build.Replace('\\?\','')) -ne [IO.Path]::GetFullPath($candidate)) { throw ('Atualização automática divergente: '+($updated | ConvertTo-Json -Compress)+' esperado '+$candidate+' PID '+$runtime.supervisor_pid) }
    $events = Invoke-Tool 'vectra_dev_lifecycle' @{}
    $status = (Invoke-Tool 'vectra_status' @{}).structuredContent
    if ($status.mcp.client.name -ne 'vectra-smoke' -or $status.permissions.enabled) { throw 'Atualização não preservou o isolamento.' }
    if ($status.mcp.supervisor_updates -ne $updated.supervisor_updates) { throw 'Indicador do painel não acompanhou a troca de supervisor.' }
    # Preview é explícito; fechamento deve continuar fechado mesmo com outro build.
    $null = Invoke-Tool 'vectra_dev_ui' @{page='mirror'}
    Start-Sleep -Milliseconds 200
    $visible = (Invoke-Tool 'vectra_dev_runtime' @{}).structuredContent
    if ([VectraMcpWindowProbe]::Count($visible.backend_pid) -eq 0) { throw 'Preview explícito não abriu janela.' }
    if ([VectraMcpWindowProbe]::CloseVisible($visible.backend_pid) -eq 0) { throw 'Janela de teste não recebeu fechamento.' }
    $closeDeadline = [DateTime]::UtcNow.AddSeconds(10)
    do {
        Start-Sleep -Milliseconds 100
        $closed = (Invoke-Tool 'vectra_dev_runtime' @{}).structuredContent
        if ([DateTime]::UtcNow -gt $closeDeadline) { throw 'Janela de teste não encerrou.' }
    } while ($closed.backend_pid)
    $append = [IO.File]::Open($candidate, [IO.FileMode]::Append)
    try { $marker = $utf8.GetBytes(' closed fixture'); $append.Write($marker,0,$marker.Length) } finally { $append.Dispose() }
    [IO.File]::SetLastWriteTimeUtc($candidate,[DateTime]::UtcNow.AddSeconds(1))
    $deadline = [DateTime]::UtcNow.AddSeconds(25)
    do {
        Start-Sleep -Milliseconds 250
        $swapped = (Invoke-Tool 'vectra_dev_runtime' @{}).structuredContent
        if ([DateTime]::UtcNow -gt $deadline) { throw 'Supervisor não se atualizou com o preview fechado.' }
    } until ($swapped.supervisor_updates -gt $updated.supervisor_updates)
    if ($swapped.transport_pid -ne $process.Id -or $swapped.supervisor_pid -eq $updated.supervisor_pid -or $swapped.backend_pid) { throw 'Troca ociosa perdeu transporte ou reabriu o worker.' }
    Write-Host "Supervisor atualizado duas vezes no transporte $($process.Id). PIDs $($runtime.supervisor_pid), $($updated.supervisor_pid), $($swapped.supervisor_pid)."
    $null = Invoke-Rpc 'tools/list' @{}
    $null = Invoke-Tool 'vectra_dev_reload' @{}
    if ((Invoke-Tool 'vectra_dev_runtime' @{}).structuredContent.backend_pid) { throw 'Catálogo/build/recarga reabriu interface fechada.' }
    $null = Invoke-Tool 'vectra_status' @{}
    $silentRecovery = (Invoke-Tool 'vectra_dev_runtime' @{}).structuredContent
    if (-not $silentRecovery.backend_pid -or [VectraMcpWindowProbe]::Count($silentRecovery.backend_pid) -or $silentRecovery.sha256 -eq $updated.sha256) { throw 'Retomada não usou novo build oculto.' }
    # Captura também deve promover diretamente, sem depender de vectra_dev_ui anterior.
    $directCapture = Invoke-Tool 'vectra_dev_capture' @{}
    if (-not ($directCapture.content | Where-Object { $_.type -eq 'image' -and $_.mimeType -eq 'image/png' })) { throw 'Captura direta não promoveu renderer.' }
    $captureRuntime = (Invoke-Tool 'vectra_dev_runtime' @{}).structuredContent
    if ([VectraMcpWindowProbe]::Count($captureRuntime.backend_pid) -eq 0) { throw 'Captura explícita não abriu preview.' }
    Write-Host 'Supervisor aprovado: consulta/recarga/recuperação silenciosas, preview explícito e fechamento preservado após novo build.'
    $cases = @('mirror','settings','mcp','history','ai','ai_chat','quick') | ForEach-Object { @{ name=$_; args=@{page=$_;design='auto'} } }
    if ($LayoutAudit) {
        $cases = @(
            @{name='mirror';args=@{page='mirror';design='auto';compact=$false;landscape=$false;viewport=@{width=1320;height=880}}},
            @{name='mirror-min';args=@{page='mirror';viewport=@{width=1080;height=740}}},
            @{name='mirror-wide';args=@{page='mirror';viewport=@{width=1920;height=1080}}},
            @{name='mirror-landscape';args=@{page='mirror';landscape=$true;viewport=@{width=1320;height=880}}},
            @{name='compact';args=@{page='mirror';compact=$true;landscape=$false;viewport=@{width=360;height=820}}},
            @{name='compact-small';args=@{page='mirror';viewport=@{width=280;height=620}}},
            @{name='compact-landscape';args=@{page='mirror';landscape=$true;viewport=@{width=480;height=300}}},
            @{name='gallery';args=@{page='mirror';compact=$false;landscape=$false;design='gallery';viewport=@{width=1080;height=740}}},
            @{name='settings';args=@{page='settings';design='auto';viewport=@{width=1320;height=880}}},
            @{name='mcp';args=@{page='mcp'}},
            @{name='connections';args=@{page='connections';viewport=@{width=1080;height=740}}},
            @{name='commands';args=@{page='commands'}},
            @{name='gestures';args=@{page='gestures';viewport=@{width=1320;height=880}}},
            @{name='gestures-small';args=@{page='gestures';viewport=@{width=1080;height=740}}},
            @{name='commands-full';args=@{page='commands';viewport=@{width=1320;height=880}}},
            @{name='files';args=@{page='files'}},
            @{name='device';args=@{page='device'}},
            @{name='broken';args=@{page='broken'}},
            @{name='privacy';args=@{page='privacy'}},
            @{name='history';args=@{page='history'}},
            @{name='ai';args=@{page='ai'}},
            @{name='ai-chat';args=@{page='ai_chat'}}
            @{name='quick';args=@{page='quick'}}
        )
    }
    $captures = @()
    foreach ($case in $cases) {
        $ui = Invoke-Tool 'vectra_dev_ui' $case.args
        # Aguarda o resize nativo antes de pedir o framebuffer pelo MCP.
        # Aguarda também a animação de abertura dos modais antes do framebuffer.
        Start-Sleep -Milliseconds $(if ($case.name -eq 'mirror') { 1200 } else { 200 })
        $image = Invoke-Tool 'vectra_dev_capture' @{}
        $block = $image.content | Where-Object { $_.type -eq 'image' } | Select-Object -First 1
        if (-not $block -or $block.mimeType -ne 'image/png') { throw 'Preview não retornou PNG MCP.' }
        $png = [Convert]::FromBase64String($block.data)
        if ($png.Length -lt 24 -or [BitConverter]::ToString($png, 0, 8) -ne '89-50-4E-47-0D-0A-1A-0A') { throw 'PNG inválido.' }
        $preview = Join-Path $PreviewDirectory ($case.name + '.png')
        if ($LayoutAudit) {
            $snapshot = (Invoke-Tool 'vectra_status' @{}).structuredContent
            if (-not $snapshot.viewport) { throw 'Servidor não informa dimensões do preview.' }
            $widthBytes = $png[16..19]; [Array]::Reverse($widthBytes)
            $heightBytes = $png[20..23]; [Array]::Reverse($heightBytes)
            $imageWidth = [BitConverter]::ToUInt32($widthBytes,0)
            $imageHeight = [BitConverter]::ToUInt32($heightBytes,0)
            if ([Math]::Abs($imageWidth - $snapshot.viewport.width * $snapshot.viewport.pixels_per_point) -gt 1 -or [Math]::Abs($imageHeight - $snapshot.viewport.height * $snapshot.viewport.pixels_per_point) -gt 1) { throw 'PNG difere do viewport informado pelo MCP.' }
            $captures += @{name=$case.name;viewport=$snapshot.viewport;png_width=$imageWidth;png_height=$imageHeight}
        }
        [IO.File]::WriteAllBytes($preview, $png)
        Write-Host "Preview: $preview"
    }
    if ($LayoutAudit) { [IO.File]::WriteAllText((Join-Path $PreviewDirectory 'viewports.json'), ($captures | ConvertTo-Json -Depth 8), $utf8) }
    $fixturePassed = $true
    Write-Host "MCP aprovado com 26 ferramentas, árvore, leitura paginada, edição, revisão, Cargo, isolamento, recusa Android e preview egui."
} finally {
    if ($process.Id) {
        $process.StandardInput.Close()
        if (-not $process.WaitForExit(10000)) {
            $process.Kill()
            $process.WaitForExit(5000) | Out-Null
            throw 'Servidor não encerrou após EOF; processo deste teste foi finalizado.'
        }
        if ($process.ExitCode -ne 0) { throw "Servidor encerrou com código $($process.ExitCode): $($diagnostic.Result)" }
    }
    $process.Dispose()
    if ($fixturePassed) {
        $targetDir = (Resolve-Path -LiteralPath (Join-Path $projectRoot 'target')).Path
        $sessionDir = Get-Item -LiteralPath $fixture
        if ($sessionDir.Parent.FullName -ne $targetDir -or
            $sessionDir.Name -notmatch '^mcp-smoke-[0-9a-f]{32}$' -or
            ($sessionDir.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            ((Get-Item -LiteralPath $targetDir).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Diretório inesperado ao limpar a sessão de teste MCP.'
        }
        Remove-Item -LiteralPath $sessionDir.FullName -Recurse -ErrorAction Stop
    }
}
