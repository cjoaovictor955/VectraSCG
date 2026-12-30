# MCP exclusivo do desenvolvedor — VectraSCG 0.16.0

## Controles e diagnóstico da versão 0.16

O catálogo mantém 26 ferramentas. Use `vectra_dev_ui` com `{"page":"gestures","compact":false}` para ver o mapa de gestos. O preview não concede permissão, não consulta o Android nem envia entrada por conta própria. A página exige o painel completo e a galeria fechada.

Em sessão autorizada, `vectra_overview` retorna também `display_size_natural_px`, um par [largura, altura] na orientação natural com a substituição de tamanho do Android quando presente, ou `null`. Não use as dimensões do vídeo reduzido como coordenadas do dispositivo. `vectra_command` aceita também `cima`, `baixo`, `esquerda`, `direita`, `tab`, `esc`, `backspace` e `delete`. Entrada exige controle, permissão MCP e sessão atual. Os comandos por coordenadas requerem Toque direto.

Um build rejeitado continua sinalizado em `last_error` após reiniciar o backend. A limpeza das cópias locais só remove o executável de trabalho das pastas antigas com nome de hash, preservando arquivos desconhecidos.

## Atualizar sem perder a conexão

1. Se o cliente já estava aberto com uma versão anterior à 0.15, reconecte **somente o servidor VectraSCG** uma vez para carregar a ponte. Mantenha o mesmo executável e o argumento `--workspace`. A ponte é o processo que mantém o canal stdio com a IA.
2. Execute `cargo build --release --locked` no workspace confiável. Após o primeiro catálogo ou chamada de ferramenta, a ponte acompanha o executável local e `target/release/vectra-dev-mcp.exe` a cada dois segundos quando livre. Ela considera o arquivo mais recente com conteúdo diferente. Não baixa código nem compila arquivos ao salvar. Proteja o workspace e o diretório de build. O hash identifica o conteúdo, sem autenticar sua procedência.
3. Abra o painel MCP na interface de desenvolvimento ou consulte `vectra_dev_runtime`. O `transport_pid` permanece estável, o `supervisor_pid` muda e `supervisor_updates` aumenta. Confira `supervisor_version` e `sha256` para identificar o código ativo. A versão anunciada no primeiro `initialize` pertence à ponte. `backend_pid` e `backend_version` podem ser nulos enquanto a interface está fechada.
4. Se `update_available` permanecer ativo, aguarde o fim dos pedidos, sessões Android (inclusive de visualização), consentimento ou operações locais. Chaves e conversa da Central de IA também impedem a troca. Desconecte a Central somente quando quiser descartar esse contexto. `vectra_dev_diagnostics` expõe a disponibilidade local em `mcp.reload_ready`. O aceite final é revalidado antes da saída.

Cada candidato precisa negociar o protocolo, fornecer o catálogo e confirmar sua identidade antes de substituir o supervisor. Uma falha nessa preparação mantém o anterior disponível e sinaliza `last_error`. Gere outro build com hash diferente. A troca avisa o cliente por `notifications/tools/list_changed`. A janela fica fechada até um pedido explícito de preview, captura ou consentimento. Nenhuma autorização Android é transferida e nenhum pedido interrompido é repetido. Mudanças incompatíveis no próprio transporte ou na negociação inicial ainda podem exigir reconexão.

## Explorar o workspace por páginas

O catálogo tem **26 ferramentas**. As duas novas consultas rodam no worker de desenvolvimento, sem abrir janela nem iniciar uma sessão Android. Exigem o executável MCP com workspace explícito e um cliente local confiável. A Central de IA não oferece essas duas consultas aos provedores.

1. Chame `vectra_dev_tree` com `{"path":"src","max_depth":2,"limit":50}`. A resposta traz `entries` em ordem de caminho relativo ao workspace, com `path`, `directory` e `bytes`, além de `total_entries`. Para continuar, repita a consulta passando o valor de `next_offset` em `offset`. O valor `null` indica o fim.
2. Localize uma linha com `vectra_dev_search`, por exemplo `{"path":"src/main.rs","query":"fn main"}`.
3. Chame `vectra_dev_read_range` com `{"path":"src/main.rs","start_line":1,"limit":20}`. A resposta inclui `content`, `lines_read`, `total_lines`, `next_line` e o `sha256` do **arquivo inteiro**. Se `next_line` tiver valor, use-o como `start_line` e passe o hash em `expected_sha256` para recusar uma continuação após mudança. Se a revisão mudar, reinicie a leitura. Antes de gravar com `vectra_dev_write`, leia o conteúdo completo para preservar os trechos fora da página.

Ambas aceitam `limit` entre 1 e 500, com padrão 100, respeitam cancelamento e usam as mesmas exclusões e verificações de caminhos da leitura existente.

- **Árvore** — omita `path` para começar na raiz. `max_depth` varia de 1 a 8 e começa em 3. O nível 1 contém os filhos diretos. `offset` começa em zero. Cada página admite até 128 KiB de caminhos. A consulta examina no máximo 5.000 entradas, incluindo as omitidas, com até 2 MiB de caminhos válidos acumulados e 32.768 bytes por caminho. Se exceder os limites, reduza a profundidade ou selecione uma subpasta. A árvore é recalculada por pedido. Se arquivos mudarem entre páginas, reinicie a listagem para evitar saltos ou duplicações.
- **Trecho** — `start_line` começa em 1. A consulta lê um arquivo UTF-8 de até 2 MiB e devolve até 64 KiB em linhas completas, preservando LF e CRLF. Após o fim do arquivo, devolve texto vazio e `next_line` igual a `null`. Se uma linha sozinha exceder o limite da página, use `vectra_dev_read`.

`vectra_dev_diagnostics` inclui `tools.state` (checking, installing, failed, missing ou ready) e `requested_settings` com limites de vídeo, áudio, energia e prazo. São opções solicitadas localmente. Não confirmam o estado do painel físico nem o tráfego real. Nenhuma dessas consultas instala ferramentas ou altera a sessão.

Os identificadores internos são separados dos enviados pelo cliente. Um pedido com ID `vectra-internal-1` recebe a resposta correspondente. Respostas e EOF acordam o processo imediatamente.

## Histórico

Na 0.13.0, `vectra_transfers` e `vectra_cancel_transfers` retornam também `paused`, o estado da pausa solicitada no painel. Uma operação ADB em curso pode terminar antes da espera. A consulta continua exigindo acesso a arquivos na sessão. `vectra_dev_diagnostics` inclui `frame_counter`, com `fps` e `skipped` da última amostra do scrcpy ou `null` quando indisponível ou defasada. O contador começa desligado.

Na 0.12.1, o supervisor sem backend aguarda mensagens ou EOF sem verificações periódicas. Supervisores já carregados adotam essa mudança ao reconectar. Transferências e chat usam as otimizações do backend após a recarga local.

## Preview e fila — 0.12.0 (18/11/2026)

`vectra_dev_ui` aceita a página `quick` para mostrar a Busca rápida no painel completo. Chassis desconhecidos são recusados pelo parser. Pedidos de sessão sem transporte pronto ou ferramentas são recusados em segundo plano. Depois de promover o renderer, a operação inicial confere novamente o cancelamento e a sessão ainda exige confirmação humana.

`vectra_devices` inclui `refresh_requested` e `refresh_error`. O primeiro indica se a atualização entrou na fila. O segundo informa uma recusa de fila, quando houver. A lista continua sendo o último snapshot conhecido.

## Conexões e correções — 0.11.2 (16/11/2026)

- Respostas do backend acordam o supervisor MCP imediatamente, sem aguardar o próximo intervalo de polling. Em teste local de leitura de arquivo pequeno: p50 30,87 → 0,88 ms; p95 31,52 → 1,09 ms. São medidas de stdio local, sem Android; não representam FPS, Wi-Fi ou internet.
- Supervisor e backend compartilham validação JSON-RPC e negociação das revisões MCP suportadas. Initialize incompleto não contamina a conexão; notifications não recebem resposta; arguments pode ser omitido onde é opcional. IDs inválidos/repetidos são recusados.
- Background não publica repaint para um Context sem renderer. O destino de wakeup só é ligado ao abrir a UI; descoberta ADB e períodos do worker permanecem preservados.
- Pareamento e desconexão ADB conferem o destino exato da confirmação. IPv6 equivalente é reconhecido sem depender da escrita textual; prompt nativo de pareamento continua compatível e o código permanece por stdin, omitido dos erros.

A partir da versão 0.15, consulte a seção de atualização no início deste guia. As regras de migração de versões anteriores são históricas.


## Inicialização silenciosa — 0.11.1 (16/11/2026)

Initialize, catálogo, ping e diagnóstico do supervisor não iniciam o backend gráfico. Probes de métodos não suportados e ferramentas/argumentos inválidos também não abrem interface. O backend de estado/código executa sem janela nem OpenGL. Ele só entrega seu estado ao eframe quando recebe vectra_dev_ui, vectra_dev_capture ou vectra_request_session; esta última continua exigindo autorização humana e nunca inicia controle por si só.

Fechar o preview não fecha o transporte. Catálogo e recarga sem backend ativo permanecem sem janela; um novo build não ressuscita o preview encerrado. O próximo pedido válido usa o candidato atual; consultas de estado recuperam backend sem renderer. Uma recarga com backend ativo também começa em segundo plano. Clientes distintos têm transportes/estado isolados e só abrem preview quando uma ferramenta o solicita explicitamente. O aplicativo comum continua abrindo normalmente pelo atalho.

A promoção para UI troca o destino dos wakeups MCP e recria somente o worker de descoberta sem sessão. Não reutilize um Context egui sem frames como ponte de repaint: ele agrega notificações e pode impedir a atualização posterior. Não tente apenas with_visible(false): o eframe 0.33.3 força exibição após o primeiro paint e uma janela oculta pode deixar de processar redraws. A fase de background não chama run_native.

Test-Mcp.ps1 verifica dois clientes simultâneos, catálogo repetido, ping, reload ocioso e probes sem backend; estado/diagnóstico/recarga/recuperação sem janela principal; preview explícito; fechamento seguido de novo build; e retomada silenciosa. -IdleOnly executa somente a regressão de descoberta. A verificação Win32 conta a janela VectraSCG do PID de teste, sem capturar monitor; exclui a janela interna de mensagens do Winit. Nenhum processo de cliente real é encerrado pelo teste.

O preview aceita `page:ai` e `page:ai_chat`, sem aceitar chaves via MCP. A auditoria atual percorre 20 cenários e o teste padrão salva sete PNGs. Capturas da central com dados reais podem conter conversa e resultados. Só capture para um cliente confiável com autorização. A chave permanece mascarada na interface.

## Central de IA — 0.11.0 (16/11/2026)

Configuração ganhou uma central com abas de API e conversa: consulta de modelos, ID manual, filtro, limite de tokens e adaptadores OpenAI compatível (OpenAI, Groq, xAI/Grok e servidores locais), Gemini e Claude nativos. Endereços personalizados precisam usar um desses protocolos; não há compatibilidade automática com qualquer API.

Chave e conversa ficam apenas em memória. Envio optativo, escopos separados e aprovação de cada ação. Android mantém consentimento manual e bloqueios no worker; fontes/Cargo somente na edição developer com workspace explícito. Revogação limpa contexto; requisições já enviadas não são desfeitas. Recarga da UI aguarda desconectar a IA quando houver chave/conversa/operação ativa. Veja [IA.md](IA.md) para configuração, privacidade e limites.


## Melhorias gerais — 0.10.0 (16/11/2026)

- Configuração e Histórico permitem copiar um diagnóstico técnico por lista permitida, sem serial, IP, caminhos, nomes de apps/arquivos ou logs brutos. O Histórico ganhou busca e filtro Somente erros.
- Transferências ganhou resumo dos registros retidos e filtros Todos, Em andamento, Concluídos e Falhas/cancelados. Contagens refletem arquivos concluídos, não bytes estimados do arquivo em andamento. Limpar histórico continua sem apagar arquivos.
- Atalhos locais: Ctrl+1 Espelhamento, Ctrl+2 Central, Ctrl+3 Transferências, Ctrl+4 Conexões, Ctrl+5 Ações, Ctrl+6 Configuração, Ctrl+7 Tela quebrada, Ctrl+8 Privacidade, Ctrl+Shift+H Histórico e F1 ajuda. Não atuam no modo compacto nem por cima de consentimento/modais; foco SDL/atalhos Android permanecem próprios.
- MCP: vectra_dev_diagnostics retorna o mesmo resumo; vectra_dev_search busca texto literal em um arquivo permitido (até 2 MiB, query até 256 bytes, até 50 linhas/240 caracteres por linha, números de linha e SHA-256). case_sensitive começa false. Respeita cancelamento, exclusões e recusa de links. Na versão 0.10.0 havia 24 ferramentas. O preview `page:history` abre o histórico.
- O supervisor notifica mudanças de catálogo também na recarga explícita e registra falhas em `last_error`.



## MCP persistente — 0.9.0 (16/11/2026)

A ponte mantém stdio durante a troca do supervisor. O fechamento do backend preserva a conexão. Pedidos interrompidos recebem erro de resultado desconhecido.

Novas ferramentas (22 no total):
- vectra_dev_runtime: versão/hash/PID do supervisor e interface, candidato local, recargas e último erro.
- `vectra_dev_reload` reinicia a interface ativa no build do supervisor. Não inicia uma interface fechada nem força uma troca bloqueada.
- vectra_dev_lifecycle: últimos 32 eventos limitados, sem capturar stderr Android/telas/texto digitado.

O supervisor e o backend utilizam a mesma cópia do executável durante a sessão.

O estágio atômico em `%LOCALAPPDATA%/VectraSCG/runtime/<hash>` libera o build para as próximas compilações. `--mcp-worker` e `--mcp-supervisor` são internos. Não os use na configuração de clientes.

O teste `scripts/Test-Mcp.ps1` valida dois clientes, rejeição de um candidato inválido e duas trocas na mesma conexão, inclusive com a janela fechada. Use `-UpdateExecutable` para testar outro binário local confiável como candidato.


## Desempenho e configuração local (0.8.6)

O preview reutiliza os bytes RGBA do framebuffer, sem uma segunda cópia integral, mantendo validação de dimensões e PNG sem perda. A janela em repouso depende de eventos; pedidos MCP, EOF, workers e animações continuam solicitando repaint. Não foi alterado o ciclo de verificação/autorização Android.

Na edição comum, Configuração resolve as informações do pacote MCP em um worker e guarda o resultado. **Rever pacote MCP** invalida essa informação, inclusive após uma falha. Instalar/cadastrar clientes ainda depende do botão explícito e revalida arquivos/workspace antes de escrever. Nenhuma busca de arquivos é feita a cada quadro da tela.

Medição local optativa: `cargo test --release --locked measure_hot_paths -- --ignored --nocapture`. Executa apenas esse benchmark, sem Android; compara filtros repetidos e codificação PNG com as implementações anteriores. Execute testes optativos individualmente após conferir os requisitos de rede, aparelho ou interação.


O executável **VectraSCG-Dev-MCP.exe** permite que uma IA de desenvolvimento leia e modifique o código Rust, execute Cargo, navegue pelas páginas da interface e receba imagens do renderer do VectraSCG. É uma ferramenta local para o desenvolvedor e seu cliente de IA confiável. O aplicativo comum **VectraSCG.exe não inicia um servidor MCP**. O pacote comum não inclui o executável de desenvolvimento.

## Validação e arquitetura interna (0.8.5)

O catálogo de 19 ferramentas é compartilhado e imutável após inicialização, sem reconstrução em cada chamada/frame. Preview usa páginas e opções tipadas internamente; nomes, esquemas JSON e respostas continuam compatíveis. A validação do pedido permanece anterior à alteração da UI.

A captura Android só é devolvida após validar PNG completo, CRC/dados e término do arquivo, com até 16.777.216 pixels e limite de 64 MiB do decoder/tamanho decodificado. A validação percorre linhas e observa cancelamento sem criar um segundo framebuffer inteiro. O transporte mantém seu limite de 16 MiB codificados. O preview egui compartilha a codificação RGBA e verifica a coerência entre dimensões e quantidade de pixels. Imagens protegidas continuam sujeitas ao Android.

Operações locais de troca de arquivo e recusa de links/junções estão em fs_support. Cadastro preserva as regras de backup/revisão e falha quando não consegue conferir metadados de um caminho. Isso não oferece isolamento contra processos locais maliciosos, CAS distribuído ou sandbox de Cargo.

## Preview preciso e auditoria visual (0.8.4)

`vectra_dev_ui` aceita opções adicionais: `landscape` booleano e `viewport: {"width":1080,"height":740}`. Dimensões são pontos lógicos, limitados a largura 240–3840 e altura 180–2160; o Windows pode aplicar o mínimo do modo de janela. `vectra_status.viewport` informa largura/altura reais, `pixels_per_point` e orientação local. Mudar a orientação do preview exige ausência de sessão Android; não gira o Android nem amplia permissões. Parâmetros inválidos são recusados antes de alterar a UI.

Capturas têm identidade própria por pedido. Eventos de uma captura cancelada/antiga são ignorados, sem substituir a próxima imagem. O brilho do símbolo é desenhado com o mesmo centro em todos os modos, respeitando o recorte da tela.

Para verificar páginas, modais, paisagem e múltiplos tamanhos pelo MCP stdio:
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/Test-Mcp.ps1 -Executable target/release/vectra-dev-mcp.exe -PreviewDirectory target/v084-layout -LayoutAudit
```
Com `-LayoutAudit`, o cliente salva 20 PNGs gerados por `vectra_dev_capture` e `viewports.json`, e compara as dimensões do PNG com o viewport real e o DPI. Isso verifica a apresentação da aplicação. Vídeo e entrada em Android físico exigem testes próprios. Edição, navegação, consultas, capturas e Cargo podem usar MCP. Empacotamento, troca do executável e inicialização do cliente stdio exigem o ciclo de vida externo.

Falhas de cadastro de um ou mais clientes agora fazem `--configure-clients` terminar com erro e relatório por cliente. Registros bem-sucedidos permanecem; não há rollback global nem sucesso falso para falhas parciais.

## Estado, funções e cliente de IA

### Cadastro automático em vários clientes (0.8.2)

Na edição comum do pacote developer, abra **Configuração → Configurar clientes automaticamente**. O cadastro é executado em worker, com o executável MCP ao lado do aplicativo e o workspace exibido no painel. Nesta máquina é `C:\VectraSCG`; em outro checkout, defina `VECTRA_WORKSPACE` antes de iniciar. Após o cadastro, recarregue/reinicie o cliente de IA: ele inicia o servidor automaticamente e o VectraSCG identifica seu nome/título/versão no handshake MCP, sem procurar processos ou adivinhar modelos. A edição comum continua separada da janela de desenvolvimento.

Perfis detectados por diretórios/arquivos de configuração conhecidos (a presença deles não prova que o programa esteja instalado ou autenticado):

| Cliente | Configuração de usuário |
|---|---|
| Codex | `CODEX_HOME/config.toml` ou `~/.codex/config.toml` |
| Antigravity App/CLI/IDE | `~/.gemini/config/mcp_config.json` |
| Antigravity legado | `~/.gemini/antigravity/mcp_config.json`, se já existir |
| Claude Code | `~/.claude.json` |
| Cursor IDE/CLI | `~/.cursor/mcp.json` |
| Gemini CLI | `~/.gemini/settings.json`, se já existir |

Fontes primárias dos formatos: [Antigravity](https://antigravity.google/docs/mcp), [Claude Code](https://code.claude.com/docs/en/mcp), [Cursor](https://cursor.com/docs/mcp), [Gemini CLI](https://geminicli.com/docs/tools/mcp-server/) e [OpenAI Docs](https://learn.chatgpt.com/docs/extend/mcp?surface=cli).

Também é possível executar `VectraSCG-Dev-MCP.exe --configure-clients --workspace CAMINHO_ABSOLUTO`. Esse modo só cadastra os clientes e termina; não abre sessão Android nem inicia o servidor stdio. O cadastro é uma ação explícita: não acontece ao abrir o aplicativo comum, testar o MCP ou receber mensagens de uma IA. É permitido quando o usuário solicita a configuração automática, como nesta entrega.

Antes de gravar, cria backup ao lado do arquivo (`.vectra-*.bak`), verifica novamente a revisão e substitui por arquivo temporário. Outros servidores, credenciais, preferências, políticas de confiança e aprovações são preservados. TOML usa parser próprio preservando comentários; JSON é reformatado sem mudar outros valores. Configuração inválida/com comentários JSON, links/junções ou conflito com outro `vectrascg_dev` são recusados e informados por cliente. Não há limpeza automática de backups nem garantia de transação entre clientes. Arquivos acima de 4 MiB são recusados. Como nos fontes, a verificação é otimista, sem trava distribuída com o cliente.

Para **qualquer outro CLI compatível com MCP stdio**, use **Copiar configuração para outro CLI** e importe o objeto `mcpServers`. Um CLI com outro formato precisa adaptar comando e argumentos; programas sem MCP não se conectam automaticamente. Clientes podem exigir reinício, confiança no workspace ou aprovação de ferramentas: essas etapas não são contornadas. Não existe descoberta universal de todas as IAs nem seleção automática do modelo.

Na interface, clique no indicador **MCP** do cabeçalho/rodapé ou abra **Configuração → IA e funções**. A edição comum indica **MCP desabilitado**. O executável de desenvolvimento mostra **aguardando cliente** até concluir `initialize` e `notifications/initialized`, depois **MCP habilitado**. O indicador é visível no painel completo; use Painel/Ctrl+Alt+F9 para sair do modo Só tela e consultar os detalhes.

O painel lista as 19 ferramentas com **Disponível/Bloqueada**, motivo e contagem de funções disponíveis naquele momento. Código/Cargo/preview ficam acessíveis ao cliente de desenvolvimento conectado; consultas, controle, imagens e cópias Android refletem as permissões reais e o modo somente visualizar. Disponibilidade significa poder solicitar: caminhos, revisões, fila, transporte e permissões Android são novamente verificados na execução. Uma captura já em andamento pode aparecer bloqueada temporariamente.

**Cliente de IA** mostra nome/título e versão declarados em `clientInfo` na inicialização. Isso não autentica a identidade nem comprova assinatura, cota ou disponibilidade de modelos. O protocolo identifica o cliente, sem informar automaticamente o modelo usado por ele; a UI exibe **Modelo de IA: não informado pelo MCP**. Confira ou selecione o modelo no cliente conectado. Não há catálogo de IAs instaladas, detecção por processos, IA embutida ou seleção automática de provedor.

`vectra_status` acrescenta o objeto `mcp` com `enabled`, `connected`, `state`, `protocol_version`, `client`, `ai` e `functions` (nome, título, disponibilidade e motivo). `ai.model` permanece `null`, sem inferências. As propriedades anteriores continuam compatíveis. `vectra_dev_ui` aceita `page: "mcp"` para abrir os detalhes; outras páginas fecham esse modal. Esse painel é informativo e não concede autorização Android.

## Preparação e conexão

Tenha o checkout de fontes, Rust/Cargo com o toolchain e linker do projeto e um cliente compatível com MCP por **stdio**. O binário exige `--workspace` com caminho absoluto de um projeto Rust contendo `Cargo.toml` e `src/`. O pacote portátil não inclui o código-fonte nem instala Rust. Não execute como administrador.

Compile e gere o pacote de desenvolvimento a partir da raiz:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/Build-Portable.ps1 -Developer
```

O ZIP de desenvolvimento contém os dois executáveis, ADB/scrcpy, licenças, este documento e `mcp-config.example.json` com os caminhos desta máquina. Importe/adapte o exemplo nas configurações MCP do seu cliente. Se mover a pasta, atualize o caminho do executável. Se mover o checkout, atualize `--workspace`.

Exemplo genérico de configuração do cliente:

```json
{
  "mcpServers": {
    "vectrascg_dev": {
      "command": "C:\\VectraSCG\\target\\release\\vectra-dev-mcp.exe",
      "args": ["--workspace", "C:\\VectraSCG"]
    }
  }
}
```

O cliente inicia o processo e mantém stdin/stdout abertos. Uma janela **VectraSCG · Desenvolvedor MCP** acompanha essa instância. Não há porta HTTP, acesso remoto ou servidor na rede. Fechar stdin/encerrar a conexão fecha somente essa instância e cancela seus pedidos; outras instâncias e o servidor ADB compartilhado permanecem independentes. Iniciar o executável com duplo clique não substitui um cliente MCP.

O servidor negocia MCP `2025-11-25` e versões anteriores reconhecidas (`2025-06-18`, `2025-03-26`, `2024-11-05`). Usa JSON-RPC delimitado por nova linha, `initialize`, `notifications/initialized`, `tools/list`, `tools/call`, `ping` e `notifications/cancelled`. Erros operacionais são resultados de ferramenta com `isError`; erros de protocolo são JSON-RPC. Referências oficiais: [transporte stdio](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports), [ciclo de vida](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle) e [ferramentas](https://modelcontextprotocol.io/specification/2025-11-25/server/tools).

No Codex, o bloco de configuração usa TOML. O pacote developer gera também `codex-mcp.example.toml` com os caminhos do pacote; incorpore esse bloco à configuração MCP do cliente quando desejar habilitá-lo. Exemplo para o build local:

```toml
[mcp_servers.vectrascg_dev]
command = 'C:\VectraSCG\target\release\vectra-dev-mcp.exe'
args = ['--workspace', 'C:\VectraSCG']
startup_timeout_sec = 30
tool_timeout_sec = 200
```

O prazo de ferramenta de 200 s comporta o limite interno de 180 s do Cargo. O formato e os campos foram conferidos na [documentação oficial OpenAI Docs sobre MCP](https://learn.chatgpt.com/docs/extend/mcp?surface=cli). Os exemplos não modificam configurações globais nem registram automaticamente um servidor nesta conversa.

## Desenvolvimento com código e imagens

| Ferramenta | Uso |
|---|---|
| `vectra_dev_files` | Lista um diretório relativo. `path: ""` lista a raiz; percorra os diretórios necessários. |
| `vectra_dev_tree` | Lista arquivos e subpastas por páginas, com profundidade configurável. |
| `vectra_dev_search` | Busca texto literal em um arquivo e retorna linhas numeradas com o SHA-256 do arquivo. |
| `vectra_dev_read` | Lê um arquivo UTF-8 e retorna conteúdo e `sha256`. |
| `vectra_dev_read_range` | Lê linhas completas com revisão opcional e indica a próxima página. |
| `vectra_dev_write` | Grava conteúdo completo com `expected_sha256` da leitura, ou `"missing"` para criar arquivo. |
| `vectra_dev_cargo` | Executa `check`, `test`, `clippy`, `build` ou `fmt`; `release` opcional para check/test/build. |
| `vectra_dev_ui` | Escolhe página, modo compacto e chassi para inspecionar a interface compilada. |
| `vectra_dev_capture` | Retorna uma imagem PNG da interface egui como conteúdo de imagem MCP. |

Consulte as instruções locais do projeto, localize os arquivos envolvidos, edite com a revisão atual, execute os testes pertinentes e recompile em release. Confira o build carregado em `vectra_dev_runtime` antes de usar `vectra_dev_ui` e `vectra_dev_capture`. A ponte atualiza o supervisor e o backend quando a sessão e as operações permitirem.

O preview aceita `mirror`, `connections`, `commands`, `broken`, `privacy`, `settings`, `files`, `device`, `mcp`, `history`, `ai`, `ai_chat` e `quick`. `compact` aceita booleano. `design: "auto"` remove a escolha manual e `design: "gallery"` abre a galeria de chassis. A resposta informa os IDs dos chassis. Um ID inválido recusa a atualização. Não é possível mudar o preview durante o diálogo de consentimento.

A captura vem do framebuffer OpenGL/egui da própria aplicação. **Não captura o monitor, outras aplicações, diálogos do Windows nem a janela SDL de vídeo Android sobreposta.** Não usa Windows Graphics Capture e não solicita captura do monitor, associada ao contorno amarelo relatado anteriormente. Para ver a imagem do Android, use a ferramenta específica e a permissão manual abaixo. As imagens não são gravadas pelo servidor; o cliente pode exibi-las, armazená-las ou enviá-las ao provedor da IA conforme sua configuração.

## Limites do workspace e confiança

O desenvolvedor permite editar todo o código do projeto ao iniciar esse executável com o workspace explícito. Leitura/gravação direta usa caminhos relativos, recusa navegação para fora da raiz, links/junções, ADS, nomes de dispositivo Windows e nomes com normalização ambígua. Exclui componentes `.git`, `target`, `dist`, `tools`, `.build-tools` e nomes iniciados em `.env`. Não fornece acesso direto a dados pessoais fora do projeto. Isso não é uma classificação completa de segredos: revise o conteúdo do checkout antes de conectá-lo a uma IA.

A escrita usa arquivo temporário, sincronização e substituição; confere novamente a revisão antes de substituir. É controle otimista, sem trava distribuída com IDEs/outras IAs: coordene edições concorrentes. Não há ferramenta de exclusão recursiva ou shell arbitrário. Código pode ser reorganizado/criado pelos arquivos de fontes; Cargo usa a configuração existente do projeto e não executa testes ignorados automaticamente.

**Este processo não é um sandbox do sistema operacional.** Cargo pode executar `build.rs`, testes, macros e ferramentas configuradas pelo projeto com os privilégios do usuário, inclusive fora do workspace. A possibilidade de editar fontes também permite criar código executável. Use somente fontes e clientes confiáveis; não exponha o stdio por um proxy de rede. A exclusividade é a separação de executável/pacote e a ativação explícita pelo desenvolvedor, não autenticação de uma profissão. Quem tiver acesso ao executável e aos arquivos com os mesmos privilégios poderá executá-lo.

Cargo é localizado no toolchain, no diretório Rust do usuário ou no PATH absoluto. O ambiente do filho inclui o diretório do Cargo e reutiliza MinGW do CLion quando disponível e GCC ausente no PATH. Não muda o PATH permanente nem instala compiladores. Prepare outros linkers normalmente quando necessário.

Limites: arquivo UTF-8 de até 2 MiB; mensagem de entrada de até 8 MiB (escapes JSON contam); listagem de até 5.000 itens; até 16 pedidos pendentes; prazo de 20 s por operação de interface/Android; 180 s por Cargo; saída Cargo limitada a 256 KiB por stream. Cancelamento não desfaz uma escrita já concluída ou uma ação recebida pelo Android e não garante encerrar descendentes arbitrários iniciados por código do projeto.

## Android autorizado — permissões separadas

| Ferramentas | Permissão/efeito |
|---|---|
| `vectra_status`, `vectra_devices` | Estado local, dispositivos ADB e pedido de atualização assíncrona; não inicia controle. |
| `vectra_request_session` | Abre o consentimento na janela para um serial exato. **Não aprova a sessão.** |
| `vectra_overview`, `vectra_apps` | Consultas de sistema/lançador após autorização MCP da sessão. |
| `vectra_command`, `vectra_open_app`, `vectra_settings` | Entrada e abertura de apps/configurações em controle autorizado. Comandos seguem a lista permitida existente. |
| `vectra_screen` | PNG do Android via ADB, até 16 MiB, com autorização adicional de imagens. Conteúdo protegido pode sair preto. |
| `vectra_upload`, `vectra_transfers`, `vectra_cancel_transfers` | Fila gerenciada com autorização adicional de arquivos; upload exige controle. |
| `vectra_end_session` | Encerra apenas a sessão local; não revoga confiança ADB. |

Selecione/solicite o aparelho e **autorize manualmente na janela**. Marque a permissão MCP e, se desejar, imagens e arquivos. Todas começam desligadas em cada novo consentimento. O cliente MCP não tem ferramenta para aprovar diálogos, aceitar ADB no Android ou conceder permissões a si mesmo. Consulte `vectra_status` e forneça o `session_id` atual nas operações da sessão; IDs antigos são recusados.

Somente visualizar bloqueia entrada, abertura de apps/configurações e cópias também no worker. Consultas e imagens continuam possíveis apenas quando especificamente permitidas. UHID continua sendo o padrão; coordenadas/texto do console dependem do modo SDK e das permissões do fabricante. Não existe bypass de PIN, criptografia, `INJECT_EVENTS` ou autorização ADB. Tela quebrada continua sujeita a [LIMITES.md](LIMITES.md).

Uploads aceitam caminhos absolutos escolhidos pelo cliente para copiar ao armazenamento compartilhado; podem ler arquivos fora do workspace de fontes quando o operador permite cópias MCP. São uma permissão separada e de impacto real. Destinos: `downloads`, `pictures`, `documents`. O retorno confirma enfileiramento, não término nem hash de integridade. Cancelar pode deixar cópias parciais. APK é apenas copiado nesse caminho.

## Validação reproduzível

Execute a partir da raiz do checkout de fontes:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/Test-Mcp.ps1
```

O script testa o executável release por stdio, a partir de outro diretório, com workspace Rust descartável dentro de `target/`. Verifica handshake, catálogo de 19 ferramentas, leitura/edição, recusa de revisão antiga e caminho externo, Cargo, recusa Android sem sessão e três imagens egui (Espelhamento, Configuração e MCP). Os PNGs são salvos **pelo cliente de teste** em `target/mcp-previews`. Não autoriza nem controla um Android. Fecha stdin e exige encerramento do próprio servidor; preserva os artefatos de teste para inspeção. Pode selecionar outro build com `-Executable CAMINHO`.

Consulte as [notas da versão](https://github.com/cjoaovictor955/VectraSCG/releases/tag/v0.16.0) para conhecer as mudanças e os limites da validação com Android.


### Contratos de transporte revisados na 0.11.2

Revisões negociadas: 2025-11-25, 2025-06-18, 2025-03-26 e 2024-11-05. Mantém o ciclo initialize → notifications/initialized; revisão não reconhecida recebe a suportada pelo servidor. Validação comum não aceita envelopes com versão JSON-RPC incorreta, id nulo/bool/fracionário, método ausente/vazio ou campos de resposta. Probes e erros não iniciam UI. Argumentos omitidos são normalizados para objeto vazio, respeitando parâmetros obrigatórios de cada ferramenta.

O sinal de pipe é limitado/coalescido (uma notificação), com fila de mensagens preservada. Não há repetição de operações nem aumento dos limites de linha/fila/build. O timeout de acompanhamento do filho continua existindo, mas não segura resposta pronta. Wakeup egui usa alvo opcional: None no background, Some(Context real) após promoção; Bridge de background não retém contexto de renderização.

Referência de negociação: [ciclo de vida MCP 2025-11-25](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle). A compatibilidade foi verificada por stdio, incluindo cliente 2025-06-18 e erros seguidos de pedidos válidos.
