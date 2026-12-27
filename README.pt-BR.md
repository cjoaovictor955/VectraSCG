# VectraSCG

SCG significa **Security Control Gateway**. Você escolhe quais recursos o PC pode usar em cada sessão Android.

## Celular limitado ou com tela danificada · 0.14.0

1. Em **Configuração**, escolha **Mínimo** para reduzir o trabalho solicitado ao codificador. Para ler texto com mais detalhe e pouca animação, experimente **Leitura**. O cálculo em MB usa a taxa alvo de vídeo multiplicada pela duração. Serve de referência, sem medir o tráfego real ou o consumo de energia.
2. Para espelhar com o painel físico apagado, selecione **Poupar bateria · só no PC** em Configuração ou na autorização de controle. Esse botão aplica Mínimo e H.264, desativa o áudio, desmarca manter acordado, solicita apagar a tela física e evita o pedido inicial para acordar. **Restaurar energia padrão** desmarca somente as três opções de energia. Se mudar uma opção após aceitar os limites, confira e confirme de novo.
3. Com o vídeo em foco, use **Alt esquerdo + O** para apagar a tela física ou **Alt esquerdo + Shift + O** para acendê-la. O aparelho pode bloquear ou suspender o vídeo. Se estiver dormindo, pode ser necessário acordá-lo e autorizar o PC no próprio Android. Se a tela nunca puder acender, não dependa disso como garantia. **Somente visualizar** preserva o bloqueio dos comandos de energia.
4. Na **Central do Android**, clique em **Atualizar informações**. A última consulta pode sugerir ações para bateria abaixo de 20% sem carregamento confirmado, menos de 512 MiB de RAM disponível ou menos de 1 GiB de armazenamento livre. São orientações locais, sem ajustes automáticos.

O MCP de desenvolvimento agora tem 26 ferramentas, com listagem de árvore e leitura por intervalo. Veja [MCP.md](https://github.com/cjoaovictor955/VectraSCG/blob/main/MCP.md).

## Segurança da versão 0.13.1

No Windows, mantenha a distribuição oficial scrcpy 5.0.1 x64 completa em uma pasta exclusiva. O aplicativo confere o manifesto SHA-256 em segundo plano na descoberta, na atualização manual sem sessão e antes da conexão. Se houver divergências, restaure a distribuição em uma pasta limpa. O console aceita somente uma linha. Encerrar uma sessão remove o comando pendente e, quando a IA tinha acesso ao Android, seu rascunho. Trocar a chave ou o destino da API também limpa o rascunho.

## Novidades da versão 0.13.0

- **Vídeo**. Abra **Configuração** antes de conectar. H.264 continua como padrão. H.265/HEVC, AV1, VP8 e VP9 exigem um codificador compatível no celular. A taxa pode seguir o perfil ou ser escolhida separadamente entre 1 e 32 Mb/s. Se o vídeo falhar com outro codec, volte para H.264 e autorize uma nova sessão.
- **Fluidez**. Ative **Mostrar FPS** para acompanhar o contador do scrcpy. A Central do Android exibe as últimas 30 amostras recebidas e destaca as que tiveram quadros pulados. Imagens estáticas podem gerar 0 FPS. Após três segundos sem amostra, o indicador deixa de apresentar um valor atual. Os dados ficam em memória até o fim da sessão.
- **Transferências**. Use **Pausar fila** e **Retomar fila** para interromper a sequência entre operações do ADB. A operação atual pode terminar. A fila inclui os envios pelo painel e MCP. O envio direto sobre a imagem usa o scrcpy e segue separado. Cancelamento e temporizador continuam ativos.
- **Wi-Fi**. Em Conexões, use **Usar IP do pareamento** e complete a porta de conexão. Confira o aviso se repetir a porta de pareamento.
- **Busca rápida**. Pressione **Ctrl+K**, busque por “Wi-Fi”, “H.265” ou “FPS”, escolha com **↑/↓** e abra com **Enter**. **Esc** fecha a busca.

## Correções e robustez — 0.12.2 (23/11/2026)

- **Workspace e instalação:** `Workspace` canônico bloqueia aliases curtos 8.3 (NTFS), dispositivos reservados e links; o instalador CLI TOML usa tabela padrão `[mcp_servers]` com limpeza de backup em erro e recusa NUL interno no caminho Win32.
- **MCP e supervisor:** RPC interna com IDs monotônicos e prazo máximo de 22 s com cancelamento; controle de janela/fila com `sync_channel(32)`, recusa `-32700` por tamanho, poda automática de cópias shadow antigas, `VECTRA_TOOL_DIR` relativo ao workspace e `vectra_dev_reload` condicional ao estado seguro.
- **Central de IA e segredos:** limpeza de memória ao descartar `Config` e `PairingCode`, limpeza do histórico de desfazer (`TextEditState`) na chave e código de pareamento, correções nos adaptadores OpenAI, Gemini (`synthetic_id` explícito e paginação) e Claude, além de ajuste de socket bloqueante no servidor loopback de teste no Windows.
- **ADB, worker e Win32:** gerações e cancelamento por desconexão/shutdown em consultas, pareamento e descoberta (`Option<Instant>` sem underflow), normalização IPv4-mapeado em IPv6 e de permissões em somente visualização, ocultação/foco seguro na janela embarcada e omissão de saída binária bruta em erros de subprocesso.
- **Interface, busca rápida e chassi:** guarda unificada `any_modal_open()` contra drag-and-drop e atalhos globais, busca rápida sem exigência de acentos, remoção de altura fixa do seletor de destino em Transferências, correção de alinhamento no modo compacto e reconhecimento mais preciso para Pixel 7a, Samsung Galaxy Tab e codinomes Xiaomi.

## Otimizações — 0.12.1 (18/11/2026)

Transferências compartilha a lista de lotes entre quadros e elimina a espera periódica do worker com fila vazia. O pedido de chat movimenta o histórico do worker para o corpo JSON e preserva o formato de cada provedor. O supervisor MCP sem backend aguarda eventos do cliente, incluindo EOF. Confira as medidas e condições em [VALIDACAO.md](VALIDACAO.md).

## Busca, conexões, transferências e IA — 0.12.0 (18/11/2026)

- **Busca rápida (Ctrl+K)** abre páginas, Histórico ou Central de IA e copia o diagnóstico técnico. Digite para filtrar e pressione Enter para abrir o resultado selecionado.
- **Conexões recentes** preenche até seis endereços confirmados nesta execução. Confira a porta antes de conectar. No Bluetooth PAN, o perfil Econômico é aplicado pelo botão e preserva a opção de áudio.
- **Transferências** permite cancelar o lote selecionado. A barra usa os bytes de arquivos já confirmados pelo ADB e os demais lotes seguem na fila.
- **Central de IA** mantém o rascunho após falha da API, permite copiar a resposta exibida e retomar uma resposta usando resultados já aprovados. O catálogo de modelos usa o mesmo cliente HTTP entre páginas e tem prazo total de 60 s.
- **MCP** recusa chassis inválidos e pedidos de sessão sem aparelho pronto antes de abrir o preview no backend em segundo plano. A consulta de aparelhos informa se a atualização pôde entrar na fila.

## Conexões e correções — 0.11.2 (16/11/2026)

- Respostas do backend acordam o supervisor MCP imediatamente, sem aguardar o próximo intervalo de polling. Em teste local de leitura de arquivo pequeno: p50 30,87 → 0,88 ms; p95 31,52 → 1,09 ms. São medidas de stdio local, sem Android; não representam FPS, Wi-Fi ou internet.
- Supervisor e backend compartilham validação JSON-RPC e negociação das revisões MCP suportadas. Initialize incompleto não contamina a conexão; notifications não recebem resposta; arguments pode ser omitido onde é opcional. IDs inválidos/repetidos são recusados.
- Background não publica repaint para um Context sem renderer. O destino de wakeup só é ligado ao abrir a UI; descoberta ADB e períodos do worker permanecem preservados.
- Pareamento e desconexão ADB conferem o destino exato da confirmação. IPv6 equivalente é reconhecido sem depender da escrita textual; prompt nativo de pareamento continua compatível e o código permanece por stdin, omitido dos erros.

A instalação atualiza arquivos/backend; **supervisor já carregado só adota as mudanças do próprio transporte após reconectar esse MCP uma vez no cliente**. Não encerre o cliente de IA ou ADB compartilhado. Abrir clientes, catálogo e consultas continua sem abrir janelas; sessões Android continuam manuais.


## MCP sem janelas automáticas — 0.11.1 (16/11/2026)

Abrir um cliente de IA e consultar o catálogo MCP não inicia a interface. Estado, diagnóstico e operações de código usam um backend sem janela/OpenGL. O preview só abre por pedido de interface, captura ou consentimento Android. Fechar o preview mantém o transporte disponível; consultas de catálogo e novos builds não o reabrem. Cada cliente mantém seu transporte isolado. Não é necessário desativar o MCP para evitar janelas ao abrir aplicativos de IA.

Uma conexão antiga pode conservar o supervisor carregado, mas o backend atualizado já executa sem renderer até um pedido de interface. Novas conexões adotam também a inicialização tardia do supervisor. Veja [MCP.md](MCP.md).

## Central de IA — 0.11.0 (16/11/2026)

Configuração ganhou uma central com abas de API e conversa: consulta de modelos, ID manual, filtro, limite de tokens e adaptadores OpenAI compatível (OpenAI, Groq, xAI/Grok e servidores locais), Gemini e Claude nativos. Endereços personalizados precisam usar um desses protocolos; não há compatibilidade automática com qualquer API.

Chave e conversa ficam apenas em memória. Envio optativo, escopos separados e aprovação de cada ação. Android mantém consentimento manual e bloqueios no worker; fontes/Cargo somente na edição developer com workspace explícito. Revogação limpa contexto; requisições já enviadas não são desfeitas. Recarga da UI aguarda desconectar a IA quando houver chave/conversa/operação ativa. Veja [IA.md](IA.md) para configuração, privacidade e limites.


## Melhorias gerais — 0.10.0 (16/11/2026)

- Configuração e Histórico permitem copiar um diagnóstico técnico por lista permitida, sem serial, IP, caminhos, nomes de apps/arquivos ou logs brutos. O Histórico ganhou busca e filtro Somente erros.
- Transferências ganhou resumo dos registros retidos e filtros Todos, Em andamento, Concluídos e Falhas/cancelados. Contagens refletem arquivos concluídos, não bytes estimados do arquivo em andamento. Limpar histórico continua sem apagar arquivos.
- Atalhos locais: Ctrl+1 Espelhamento, Ctrl+2 Central, Ctrl+3 Transferências, Ctrl+4 Conexões, Ctrl+5 Ações, Ctrl+6 Configuração, Ctrl+7 Tela quebrada, Ctrl+8 Privacidade, Ctrl+Shift+H Histórico e F1 ajuda. Não atuam no modo compacto nem por cima de consentimento/modais; foco SDL/atalhos Android permanecem próprios.
- MCP: vectra_dev_diagnostics retorna o mesmo resumo; vectra_dev_search busca texto literal em um arquivo permitido (até 2 MiB, query até 256 bytes, até 50 linhas/240 caracteres por linha, números de linha e SHA-256). case_sensitive começa false. Respeita cancelamento, exclusões e recusa de links. Na versão 0.10.0 havia 24 ferramentas. O preview `page:history` abre o histórico.
- Supervisor novo notifica tools/list_changed também na recarga explícita e registra falhas dessa ação em last_error. A instância do supervisor que já estava carregada conserva seu código até o cliente recarregar a conexão; a UI/worker recarrega automaticamente.



## MCP persistente — 0.9.0

Supervisor Rust mantém stdio separado da interface. Initialize não depende do renderer; fechar/falhar a janela não encerra a conexão. O próximo pedido pode reabri-la, sem repetir operações interrompidas. Novas funções: vectra_dev_runtime, vectra_dev_reload e vectra_dev_lifecycle (22 no total).

Após build release pronto, a recarga automática verifica candidato local mais recente/diferente a cada 2 s e aguarda ausência de pedidos, sessão Android, consentimento e operações. A janela é recriada; stdio e identidade do cliente permanecem. Não baixa atualizações nem compila a cada salvamento. Migrar da 0.8.6 exige recarregar a conexão MCP uma vez. Detalhes, limites, cópias por hash e diagnóstico em [MCP.md](MCP.md).




Aplicativo desktop escrito em **Rust**, para visualizar e controlar um **Android no Windows x64**, com mouse, teclado e comandos tipados. Suporta USB, Wi-Fi por ADB e, de forma experimental, ADB por uma rede **Bluetooth PAN** previamente configurada. A interface incorpora a janela de vídeo do scrcpy em uma moldura de celular. Transporte e captura usam **ADB + scrcpy**.

## Executar

Na edição portátil, extraia **toda** a pasta do ZIP e abra `VectraSCG.exe`. Mantenha `tools/scrcpy` junto do executável. Não é necessário instalar Rust para usar o pacote.

**Faltam ferramentas?** A partir da versão 0.13.2, clique em **Instalar / Baixar automaticamente** no cartão **Ferramentas ausentes** ou em **Configuração**. O Windows PowerShell baixa o pacote oficial do scrcpy com ADB. Após verificar o ZIP e os arquivos, o VectraSCG instala em `tools/scrcpy` ao lado do executável e busca os aparelhos novamente. A autorização do Android continua necessária.

Use uma pasta com permissão de escrita. Se houver arquivos não verificados, preserve a pasta antiga e extraia o ZIP portátil completo em uma pasta limpa. Essa alternativa também funciona com o PowerShell bloqueado. Um caminho personalizado em `VECTRA_TOOL_DIR` tem prioridade. O botão fica desativado na prévia MCP.

1. Use um cabo USB **de dados** com o Android iniciado.
2. No Android, ative **Opções do desenvolvedor > Depuração USB**.
3. Desbloqueie o aparelho e aceite **Permitir depuração USB** para este PC.
4. No VectraSCG, selecione o aparelho e clique **Autorizar e conectar**.
5. Leia os limites e autorize **esta sessão**, escolhendo controle ou somente visualização.
6. No modo padrão **Mouse e teclado físicos (UHID)**, clique na imagem para capturar o mouse. O cursor aparece no Android; use-o para clicar, arrastar e rolar. **Pressione e solte Alt esquerdo para alternar a captura. Ctrl+Alt+F8 ou Liberar mouse devolvem mouse e teclado ao PC.** Alt direito permanece disponível para AltGr. Use os botões laterais Voltar/Início/Recentes para navegar. No modo **Toque direto**, clique equivale a toque, botão direito volta e botão central abre Início, desde que o Android permita injeção. A moldura acompanha as dimensões do vídeo, inclusive mudanças de orientação do Android.

**Tela quebrada não significa acesso garantido.** A depuração do transporte escolhido precisa estar ativa e este PC autorizado, ou deve ser possível autorizar no próprio aparelho. O botão do VectraSCG não concede autorização no lugar do Android. Leia [LIMITES.md](LIMITES.md).

Para **Wi-Fi**, abra **Conexões**, habilite Depuração sem fio no Android 11+, pareie usando IP:porta de pareamento e código de 6 dígitos. Depois informe IP:porta de **conexão**, selecione o aparelho e autorize a sessão. As portas podem ser diferentes.

Para **Bluetooth**, o pareamento comum não basta: é necessário preparar uma rede **PAN** no Windows e no Android e disponibilizar ADB TCP/IP nessa rede. O VectraSCG conecta pelo IP do celular; não configura Bluetooth nem comprova qual interface o Windows usa. Esse modo é **experimental**, depende do fabricante e pode ser lento ou indisponível. Veja o passo a passo em [CONEXOES.md](CONEXOES.md).

O botão **Encerrar sessão** fecha o espelhamento e invalida comandos pendentes. Operações já enviadas podem terminar. O servidor ADB compartilhado não é encerrado para não afetar Android Studio ou outros programas. A confiança RSA deve ser revogada **no Android**, nas opções do desenvolvedor.

## Recursos

### Otimizações — versão 0.8.6

- A interface ociosa acorda por eventos; mantém timers de sessão, conexão e liberação do botão Buscar. O vídeo continua no renderer próprio do scrcpy.
- A busca de aplicativos reaproveita os resultados até mudar o texto ou a lista. O cache é descartado ao encerrar a sessão.
- Preview MCP codifica os pixels existentes sem criar outra cópia RGBA inteira: evita 31,6 MiB temporários por imagem 3840×2160, preservando os bytes do PNG.
- A tela de Configuração verifica o pacote MCP em segundo plano, mostra falhas e permite atualizar o resultado por **Rever pacote MCP**. O cadastro dos clientes continua sendo uma ação explícita.
- Medições, regressões e limites em [VALIDACAO.md](VALIDACAO.md). O benchmark optativo não usa Android nem integra os testes físicos.

### Qualidade interna e validação — versão 0.8.5

- Renderer vetorial, widgets, conexões e preferências em módulos próprios, preservando a interface e os IDs dos componentes.
- Catálogo MCP inicializado uma vez e preview com páginas/opções tipadas; o contrato JSON público permanece compatível.
- PNG Android validado integralmente, com limites de dimensão/memória e cancelamento durante a leitura das linhas; conteúdo truncado/corrompido não vira imagem aceita.
- Origem das cópias conferida por tipo, tamanho e data de modificação antes/depois do envio. Mudança do arquivo exige nova tentativa; isso não substitui hash nem oferece snapshot/rollback.
- Geração de cancelamento da fila capturada antes de publicar o item; tratamento de links e troca de arquivos centralizado entre fontes, configurações e cópias.


### Alinhamento e precisão do preview — versão 0.8.4

- Brilho e símbolo central compartilham a mesma origem e escala no painel completo e em Só tela.
- Capturas MCP são identificadas por pedido; uma resposta atrasada não pode substituir a imagem de um pedido novo.
- Cadastro de clientes informa falhas parciais também pelo resultado/exit code, preservando os clientes cadastrados com sucesso.
- O preview MCP permite escolher dimensões e orientação local. A auditoria visual captura 16 cenários por stdio, incluindo janela mínima, ampla, compacta e paisagem, com registro das dimensões reais. Veja `MCP.md`.


### Correções visuais e estabilidade de layout — versão 0.8.3

- Eliminado o crescimento vertical progressivo em cartões pareados, modais e linhas horizontais ao alternar entre páginas da barra lateral.
- Corrigido o layout da galeria de chassis e do diálogo de consentimento fora de tela cheia, ajustando cabeçalho, área rolável por linhas inteiras e espaçamento dos cartões.
- Alinhadas grades em duas colunas, campos de entrada de linha única, seletores, cartões de conexão, botão do modo compacto, contraste de controles desabilitados/placeholders e moldura inferior do telefone.
- A ferramenta MCP `vectra_dev_ui` agora também aceita `design: "gallery"` e a página `mcp` para inspeção visual.

### Cadastro MCP automático — versão 0.8.2

No pacote developer, **Configuração → Configurar clientes automaticamente** cadastra o servidor nos perfis detectados de Antigravity, Codex, Claude Code, Cursor e Gemini CLI. Preserva outros servidores e aprovações e cria backups. Recarregue o cliente; ele inicia o MCP e informa sua identidade automaticamente. **Copiar configuração para outro CLI** atende outros clientes MCP stdio. Não há descoberta universal de programas sem MCP nem autorização automática do Android. Detalhes e caminhos em [MCP.md](MCP.md).

### Estado do MCP e IA — versão 0.8.1

O indicador MCP no cabeçalho/rodapé e o cartão **Configuração → IA e funções** mostram se o MCP está desabilitado, aguardando cliente ou habilitado. Os detalhes listam as 19 funções disponíveis/bloqueadas e os motivos, além do nome e versão do cliente de IA conectado. O modelo é indicado como não informado pelo MCP; confira a escolha no próprio cliente. A edição comum continua sem servidor MCP, e o painel não concede permissões Android. No modo Só tela, retorne ao painel para consultar esses detalhes.

### MCP exclusivo para desenvolvimento — versão 0.8.0

O pacote **developer** inclui `VectraSCG-Dev-MCP.exe`, um servidor MCP local por stdio com workspace explícito. Uma IA pode ler/editar fontes com verificação SHA-256, executar Cargo, trocar páginas/chassis e receber imagens PNG da própria interface, sem Computer Use nem captura do monitor. Alterações de código exigem recompilação e reinício para aparecer no preview.

O aplicativo comum não inicia MCP e o pacote comum não inclui o servidor de desenvolvimento. Use somente clientes e projetos confiáveis: Cargo executa código com os privilégios do desenvolvedor. Controle Android continua exigindo consentimento manual por sessão, com permissões separadas para imagens e cópias. Instruções, 19 ferramentas e configuração em [MCP.md](MCP.md) no checkout/pacote developer.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/Build-Portable.ps1 -Developer
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/Test-Mcp.ps1
```

### Estabilidade e manutenção — versão 0.7.0

- Cancelar a preparação de uma conexão interrompe as verificações ADB/UHID e impede iniciar o espelhamento quando o cancelamento já foi observado. Entrada HID em andamento também pode ser cancelada; ações já recebidas pelo Android não são desfeitas.
- Uma solicitação de conexão recusada por fila cheia preserva a geração da sessão atual. A admissão da nova sessão e sua invalidação são sincronizadas sem executar I/O sob a trava.
- Cancelar cópias atua diretamente no worker de arquivos, sem aguardar consultas de informações. O temporizador também é observado pela fila de arquivos independentemente da próxima consulta do worker principal.
- Os lotes exigem uma pasta nova no Android. Nomes selecionados que diferem apenas por maiúsculas/minúsculas recebem prefixo para evitar colisão; colisões dentro de uma mesma pasta são recusadas para o usuário renomear. Subpastas são criadas em grupos de até 64 por comando, respeitando o limite da linha de comando.
- **Limpar histórico concluído** remove somente registros terminados da lista; preserva envios ativos e todos os arquivos no PC/Android.
- O estado da interface ao encerrar foi centralizado; seletores pendentes e o filtro de aplicativos são limpos. A Central e o painel de transferências agora têm módulos próprios, preservando o visual minimalista da 0.6.1.
- O empacotador verifica documentos, ferramentas/DLLs essenciais e a igualdade do executável dentro do ZIP com o build release. Gera também um arquivo `.zip.sha256` ao lado do pacote.

### Funcionalidades

- **Central do Android:** informações de sistema, bateria/temperatura, RAM e armazenamento sob demanda; busca de atividades do lançador, abertura de apps e cópia do identificador.
- **Mídia:** reproduzir/pausar, próxima/anterior, parar e mudo, além do volume.
- Dez atalhos para telas de configuração do Android, sem alterar preferências automaticamente.
- Seis perfis rápidos de vídeo, temporizador de sessão e opções explícitas de energia.
- **Só tela:** janela compacta, sem a moldura decorativa, para usar ao lado dos outros programas. Inclui fixação sobre outras janelas, tela cheia e tamanhos Pequeno/Médio/Grande.
- **Transferências:** cópia de arquivos e pastas para Downloads, Imagens ou Documentos, com fila, progresso por arquivos concluídos, cancelamento e histórico temporário da sessão.
- Espelhamento por USB e rede, com limite de 5/15/30/60/90/120 FPS, resolução e bitrate configuráveis. O padrão continua 60 FPS; o valor solicitado depende do encoder, tela e rede. Bluetooth PAN tem limitações de banda.
- Suavização de rede configurável: 0, 50 ou 100 ms. Valores maiores toleram oscilação, ao custo de atraso adicional.
- Botões Usar teclado e Liberar mouse, indicação do destino do teclado e atalho de saída Ctrl+Alt+F8.
- Pareamento Wi-Fi Android 11+ por código enviado pelo stdin do ADB, sem aparecer na linha de comando ou histórico.
- Modo legado ADB TCP/IP preparado por USB com consentimento explícito e botão para desativá-lo.
- Moldura de celular nativa, proporção automática do vídeo e indicação da resolução recebida.
- Mouse e teclado físicos por UHID, inclusive sobre Wi-Fi, quando disponíveis no aparelho.
- Botões de navegação por relatórios HID enviados à ferramenta nativa Android, sem usar `input keyevent` no modo UHID.
- Modo Toque direto para coordenadas/gestos/texto, condicionado à permissão de injeção do Android.
- Somente visualização por sessão, com injeção e transferência de arquivos bloqueadas pelo scrcpy.
- Áudio e sincronização automática de clipboard opcionais, inicialmente desligados.
- Estados de autorização, offline, ausência de ferramentas e perda de conexão explícitos.
- Sem reconexão automática, conta, telemetria ou armazenamento de vídeo/histórico de texto.
- Guia permanente de limitações, autorização em duas etapas e encerramento da sessão.

**Controle permite mudanças reais nos dados.** Arrastar arquivos na tela espelhada pode transferi-los; arrastar APK pode solicitar instalação. Clipboard manual ainda pode transferir texto no modo controle, mesmo com sincronização automática desligada. O Android continua aplicando suas permissões.

## Central do Android e preferências — versão 0.6.0

Abra **Central do Android** durante uma sessão autorizada. Clique em **Atualizar informações** para consultar fabricante/modelo, versão/API do Android, bateria, temperatura, estado de carregamento, RAM disponível e espaço livre do armazenamento compartilhado. São leituras pontuais; o horário relativo mostra sua idade. Dados ausentes aparecem como indisponíveis, sem estimativas inventadas. RAM disponível pode incluir memória recuperável pelo Android.

**Carregar / atualizar aplicativos** lista atividades que têm entrada no lançador do usuário Android atual, com busca pelo pacote/atividade e **Copiar ID**. Não é inventário de todos os serviços nem garante nomes comerciais. **Abrir** inicia a atividade escolhida; o Android pode exigir desbloqueio ou recusar por política. Lista e informações permanecem apenas na memória e são limpas ao encerrar/trocar a sessão. Não há coleta automática de contatos, mensagens ou conteúdo de aplicativos.

Os controles de mídia atuam no player selecionado pelo Android; o aplicativo precisa aceitar a tecla. No UHID, usam relatórios físicos com liberação da tecla; no Toque direto continuam sujeitos a `INJECT_EVENTS`. Os atalhos **Configurações, Wi-Fi, Bluetooth, Tela, Som, Bateria, Armazenamento, Aplicativos, Acessibilidade e Sobre** somente abrem telas; o usuário decide qualquer alteração no aparelho. Podem ser indisponíveis em alguns fabricantes. **Somente visualizar** permite as consultas solicitadas, mas bloqueia abertura de apps/configurações, mídia e cópias também no backend; não solicita acordar a tela ao iniciar o scrcpy.

Em **Configuração**, escolha um perfil para a próxima sessão. Cada perfil redefine a taxa manual e ajusta resolução, FPS e buffer. Codec e permissões continuam sob seu controle.

| Perfil | Lado maior solicitado | Taxa de vídeo | Limite de FPS | Buffer |
|---|---|---|---|---|
| Mínimo | 480 px | 1 Mb/s | 15 | 0 ms |
| Leitura | 720 px | 2 Mb/s | 5 | 0 ms |
| Econômico | 720 px | 2 Mb/s | 30 | 0 ms |
| Equilibrado | 1080 px | 8 Mb/s | 60 | 0 ms |
| Mais detalhe | 1440 px | 16 Mb/s | 60 | 0 ms |
| Rede variável | 720 px | 2 Mb/s | 30 | 100 ms |

Não há garantia de FPS ou ganho de desempenho. Você pode ajustar os valores manualmente depois de escolher o perfil.

**Encerrar automaticamente esta sessão** oferece 2/5/10/15/30/60/120 minutos, ou sem temporizador (padrão). O prazo começa ao iniciar o scrcpy e é aplicado pelo worker, mesmo fora da Central. O painel de conexão e a Central mostram o tempo restante. Consultas são canceláveis e comandos novos são recusados após o prazo. I/O em andamento pode atrasar alguns segundos o encerramento; não é uma revogação de segurança com prazo rígido. Ações já enviadas podem terminar; confiança RSA/pareamento ADB permanecem no Android.

As opções de energia ficam desligadas inicialmente, exigem controle e aparecem no consentimento da sessão:

- **Manter Android acordado enquanto estiver carregando:** usa `--stay-awake`. Requer alimentação externa; somente Wi-Fi sem carregador não basta. Altera temporariamente uma preferência que o scrcpy tenta restaurar ao sair. Falhas do aparelho podem impedir a restauração; confira a opção no Android se necessário.
- **Apagar tela física ao iniciar:** usa `--turn-screen-off` para preservar o vídeo com a tela física apagada, quando suportado. Use o botão físico de energia para reacendê-la. Pode depender de permissões do fabricante, mesmo com UHID; não desbloqueia o aparelho.
- **Não solicitar que o Android acorde ao conectar:** usa `--no-power-on`. Não é um comando para bloquear o aparelho; apenas evita a solicitação inicial de acordar.

Esses comportamentos e limites de energia seguem a [documentação oficial do scrcpy 5.0.1](https://github.com/Genymobile/scrcpy/blob/v5.0.1/doc/device.md). Aparelhos/fabricantes novos exigem homologação própria.

## Só tela e arquivos — versão 0.5.0

Após autorizar a sessão, clique em **Só tela**. Arraste a alça **::** para mover a janela; **Fixar** a mantém sobre outros programas. Em **Mais**, escolha tamanho, tela cheia, foco do teclado ou liberação do mouse. **Painel** restaura a janela anterior.

| Atalho | Ação |
|---|---|
| Ctrl+Alt+F8 | Liberar mouse/teclado para o PC |
| Ctrl+Alt+F9 | Alternar Só tela / painel |
| Ctrl+Alt+F10 | Alternar fixação |
| Ctrl+Alt+F11 | Alternar tela cheia |

Durante uma sessão, os atalhos nativos atuam quando o host ou vídeo está em primeiro plano. Conflitos com outros aplicativos podem impedir o registro; os botões continuam disponíveis. **Somente imagem · sem barra** fica disponível em Mais apenas com a saída Ctrl+Alt+F9 registrada. Essa opção oculta todos os controles; use o atalho para voltar. A sessão encerrada restaura a barra. Sem sessão, F9/F10/F11 funcionam com foco na janela do host. Essas opções de exibição também funcionam em Somente visualizar, sem conceder entrada ou cópia.

Há dois caminhos de envio, ambos exigindo uma sessão de **controle** autorizada:

- **Soltar diretamente na imagem:** usa o comportamento nativo do scrcpy. Arquivos comuns vão para `/sdcard/Download`; **APKs solicitam instalação** e arquivos com o mesmo nome podem ser substituídos. Não usa o progresso/cancelamento do painel. Não solte APK na imagem se pretende apenas guardá-lo.
- **Abrir Transferências (ou Arquivos na janela compacta):** solte arquivos/pastas no painel, selecione arquivos pelo botão ou informe um caminho absoluto. Escolha Downloads, Imagens ou Documentos. Cada lote recebe uma subpasta própria em `VectraSCG/envio-…`. **APKs são apenas copiados**, sem instalar. Os originais permanecem no PC; o recurso copia, não move nem sincroniza continuamente.

O painel aceita até 512 itens selecionados por lote, 10.000 entradas e 32 níveis de pastas, com 16 lotes aguardando além do atual. Recusa links simbólicos, junções e arquivos especiais. Mantém até 50 registros em memória, sem histórico persistente. A porcentagem avança quando um arquivo termina; o arquivo atual usa indicação de andamento, sem estimativa de bytes por segundo. Confirmação significa sucesso informado pelo ADB, não conferência criptográfica do conteúdo. Falta de espaço, políticas Android ou perda de conexão podem impedir a cópia.

**Cancelar envios deste painel** interrompe o cliente ADB da cópia atual e invalida a fila; novos envios continuam possíveis. Encerrar/perder a sessão também cancela esses lotes. Arquivos concluídos e arquivos parciais podem permanecer no Android; o programa não os apaga automaticamente. O cancelamento do painel não controla envios iniciados diretamente no vídeo. Não há acesso automático a diretórios privados de aplicativos nem contorno das permissões Android.

## Console

No modo **UHID**, comandos de teclas/navegação usam o periférico HID. `toque`, `arraste` e `texto` exigem o modo **Toque direto** e a respectiva autorização do Android. UHID usa o utilitário `/system/bin/hid` e acesso autorizado a `/dev/uhid`; não concede permissões de sistema e pode ser indisponível em aparelhos antigos ou sob políticas do fabricante.

| Comando | Ação |
|---|---|
| `inicio`, `voltar`, `recentes` | Navegação |
| `toque 540 960` | Toque em pixels da tela Android |
| `arraste 500 1500 500 400 300` | Gesto de 300 ms |
| `texto Hello world` | Texto ASCII, até 1000 caracteres, sem `%` |
| `volume+`, `volume-` | Volume |
| `mudo`, `reproduzir` | Alternar mudo ou reproduzir/pausar |
| `anterior`, `proxima`, `parar-midia` | Faixa anterior/próxima ou parar mídia |
| `acordar`, `energia` | Acordar ou pressionar energia |
| `enter`, `apagar` | Teclas |
| `teclado` | Abrir configurações do teclado físico no Android; disponível também em UHID |

O console **não executa shell arbitrário**. Coordenadas: 0–65535; duração: 50–5000 ms. Coordenadas fora da tela podem ser ignoradas pelo Android. Para acentos/emojis, use colar/teclado na tela espelhada conforme o suporte do Android/scrcpy. Mensagens de êxito confirmam o envio, não que um app aceitou a ação.

## Compilar do código-fonte

Requisitos: Rust estável (mínimo 1.88), PowerShell e um toolchain/linker Windows compatível. Pode-se usar o toolchain Rust GNU ou o MSVC com Visual Studio Build Tools. O projeto não requer Node, Python ou servidor web.

```powershell
.\scripts\Install-Tools.ps1
cargo run --locked
```

O instalador baixa **scrcpy 5.0.1 Windows x64** do repositório oficial, verifica o SHA-256 fixado e extrai ADB, servidor Android, bibliotecas e licenças. Não instala drivers nem concede permissões. O aplicativo só inicia esse download quando você clica no botão.

Para apontar outra cópia da mesma distribuição oficial, configure `VECTRA_TOOL_DIR` com o caminho absoluto da pasta exclusiva. O primeiro diretório candidato precisa conter tudo. Não há combinação de ferramentas de pastas diferentes. O transporte é conferido novamente por `adb get-devpath` e o estado autorizado por `adb get-state` antes do espelhamento. Dispositivos de rede, inclusive mDNS conhecidos pelo ADB, aparecem na lista. Emuladores não fazem parte desta versão.

```powershell
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked
powershell -ExecutionPolicy Bypass -File scripts/Build-Portable.ps1
```

`Build-Portable.ps1` verifica, compila e cria uma nova pasta e ZIP em `dist/`, sem sobrescrever pacotes anteriores. Não execute o aplicativo como administrador sem necessidade; a interface e o scrcpy precisam estar no mesmo nível de privilégio.

## Organização técnica

`src/app.rs`: interface e consentimento; `src/bridge.rs`: descoberta USB/rede, operações ADB, worker e ciclo da sessão; `src/device.rs`: consultas, atividades do lançador e atalhos de configurações; `src/files.rs`: fila de cópias e cancelamento; `src/view.rs`: modos de janela; `src/input.rs`: modos de entrada, relatórios HID e diagnóstico de permissões; `src/network.rs`: endereços, código e ações de rede tipadas; `src/native.rs`: integração Win32 da janela scrcpy; `src/commands.rs`: parser e argumentos tipados; `src/process.rs`: subprocessos com timeout e saída limitada.

A thread de interface não executa ADB. O worker serializa ações, usa fila limitada e invalida comandos com uma geração de sessão. Ao desconectar, uma nova sessão exige consentimento. Subprocessos scrcpy são finalizados ao encerrar a sessão/aplicativo; o ADB compartilhado permanece disponível. Diagnósticos ficam em um buffer em memória, limitado a 100 entradas; conteúdo digitado no console não é registrado.

O vídeo é renderizado pelo scrcpy/SDL, sem redecodificar frames no Rust. No Windows, a janela sem bordas pertence à janela do VectraSCG e é alinhada à moldura. Ela permanece uma janela principal para preservar o foco exigido pelo SDL, em vez de usar `WS_CHILD`. Um acompanhamento nativo mantém a posição durante o movimento da moldura, sem depender de redraw egui. A integração fica em `native.rs`, com validação de PID/título e handles. `process.rs` também contém uma chamada Win32 isolada para cancelar I/O das threads de pipes no timeout. Fora do Windows, há apenas um fallback não homologado de janela separada.

## Mouse, teclado e fluidez na versão 0.4.0

Para digitar, selecione um campo de texto no Android e clique em **Usar teclado** ou na imagem. O rodapé informa quando o teclado está direcionado ao Android. Letras, números, Tab e combinações como Ctrl+C/Ctrl+V dependem do aplicativo e das permissões do aparelho; não funcionam como comandos de shell.

**Alt esquerdo** alterna a captura UHID; o Alt direito é preservado para **AltGr**. **Ctrl+Alt+F8** devolve o foco ao PC sem encerrar a sessão. O atalho fica registrado durante uma sessão e só executa a liberação local quando o VectraSCG/vídeo está em primeiro plano. Se outro programa já usa essa combinação, a interface informa a indisponibilidade; use Alt esquerdo ou Liberar mouse. O atalho é removido ao encerrar a sessão.

Use **Layout / teclado na tela** para abrir a configuração de teclado físico do Android. Para ç, acentos e símbolos, o layout do Android deve corresponder ao teclado do PC, por exemplo Português Brasil / ABNT2. Nessa tela o usuário também pode habilitar o teclado virtual junto do físico, quando o fabricante oferece a opção. O programa abre a tela e não altera o layout ou essa preferência automaticamente.

Em Configuração, escolha o limite de FPS e o buffer para a próxima sessão. **0 ms** prioriza resposta imediata; **50/100 ms** podem reduzir oscilações de rede, mas adicionam atraso. **90/120 FPS não são garantidos** e exigem suporte do aparelho, encoder e conexão. A resolução original não aumenta. O worker e o atalho acordam a interface por eventos; o vídeo continua sendo renderizado pelo scrcpy, sem uma segunda decodificação na interface Rust.

## Qualidade e estabilidade na versão 0.3.1

Os perfis de 480, 720, 1080 e 1440 pixels limitam o **lado maior** do vídeo; não representam 720p/1080p/1440p. O encoder pode ajustar as dimensões e reduzir a resolução se necessário. O aplicativo mostra o tamanho recebido e ajusta a moldura para preservar a proporção. Não cria detalhe acima da resolução do Android. Esse comportamento de tamanho segue a [documentação do scrcpy 5.0.1](https://github.com/Genymobile/scrcpy/blob/v5.0.1/doc/video.md#size). Se outra versão não informar dimensões num formato reconhecido, a opção manual de moldura permanece disponível. A rotação aplicada apenas por atalhos no cliente scrcpy pode exigir voltar à orientação original; a adaptação automática acompanha as dimensões recebidas do Android.

Uma ausência na listagem ADB ou falha de descoberta agora exige confirmar o estado do **mesmo transporte selecionado** antes de encerrar uma sessão existente. Isso evita confundir descoberta temporariamente indisponível com autorização revogada. Um estado explicitamente não autorizado continua encerrando o controle; não há reconexão automática. Eventos de sessões anteriores são descartados pela interface, e atualizar a lista durante o uso não troca os executáveis da sessão.

O prazo dos comandos cobre a escrita de stdin, a execução e a leitura dos pipes. No Windows, I/O pendente das threads locais é cancelado durante a limpeza, com espera limitada. Trocar de página oculta o vídeo sem reduzir o renderer para 1 × 1 pixel. Avisos longos têm rolagem própria, e a rolagem das páginas é independente.

## Diagnóstico

### Controle negado com INJECT_EVENTS

Essa é uma restrição do Android/fabricante, distinta da autorização ADB e da conexão Wi-Fi. O modo padrão UHID oferece uma rota de mouse/teclado físicos e navegação por periférico HID quando o aparelho permite. Clique na imagem para capturar o mouse e pressione e solte Alt esquerdo para soltá-lo. Ctrl+Alt+F8 devolve o foco ao PC. Os botões de navegação usam relatórios HID no modo UHID.

Para usar **Toque direto**, no Xiaomi/Redmi/POCO habilite manualmente **Opções do desenvolvedor > Depuração USB (configurações de segurança)**, confirme no aparelho e reinicie-o. A opção é diferente de Depuração USB e também pode afetar a conexão Wi-Fi. Depois reconecte e autorize a sessão. O VectraSCG não concede essa permissão pelo PC. Leia os [requisitos oficiais](https://github.com/Genymobile/scrcpy/blob/v5.0.1/README.md#prerequisites).

No UHID, todos os botões do mouse são encaminhados ao Android. Atalhos internos do scrcpy que simulam teclas SDK ainda podem exigir `INJECT_EVENTS`; prefira os botões laterais do VectraSCG. O layout do teclado físico é configurado no Android. Alguns gestos de toque, como multitouch, não são equivalentes ao mouse físico.

O erro de injeção agora apresenta orientação em português e não cancela a sessão de vídeo. Se o fabricante não disponibilizar UHID e não permitir a autorização adicional, somente visualização continua disponível.

Na versão **0.2.1**, a integração aguarda a primeira janela de vídeo visível do scrcpy, usa OpenGL no Windows para compatibilidade com o host e envia mudanças de posição/visibilidade de forma assíncrona. Falhas da exibição preservam seu diagnóstico: a confirmação posterior de encerramento não deve encobri-las com uma mensagem de revogação. Encerrar o VectraSCG não altera a autorização concedida pelo Android.

Há um teste físico opcional que espelha por oito segundos em modo somente leitura numa janela de teste fora da tela, sem gravação ou injeção de comandos. Ele é ignorado pela suíte comum e exige um aparelho explicitamente selecionado e já autorizado:

```powershell
$env:VECTRA_HARDWARE_SERIAL = 'SERIAL_DO_APARELHO_JA_AUTORIZADO'
cargo test --locked real_scrcpy_survives_embedding -- --ignored --nocapture
```

Há também `cargo test --locked real_hid_back_uses_authorized_android -- --ignored --nocapture`, que **envia um comando Voltar real** ao Android selecionado e verifica o registro do periférico no InputReader. Execute somente num aparelho autorizado e num contexto em que esse comando seja adequado.

- **Nada aparece:** confira cabo de dados, porta, driver USB OEM e depuração. Use Buscar dispositivos.
- **Não autorizado:** aceite a chave RSA no celular; consulte o guia de tela quebrada.
- **Offline:** reconecte o cabo e confira o Android. Não há reconexão automática de sessão.
- **Vídeo aparece, mas toques falham:** alguns fabricantes exigem uma permissão adicional de depuração de segurança. Veja Atividade.
- **Tela de app preta:** conteúdo seguro/DRM pode impedir captura. O programa não remove essa proteção.
- **Sem áudio:** depende do Android, do aplicativo e da política de captura; o vídeo pode continuar sem áudio.
- **Wi-Fi não conecta:** confira a porta de conexão, que pode ser diferente da porta de pareamento. Verifique rede, autorização, isolamento e firewall. Não encaminhe portas no roteador.
- **Bluetooth pareado, mas sem tela:** Bluetooth comum não é um transporte ADB. Precisa de PAN, IP do celular alcançável e ADB de rede previamente ativado. Não há suporte Bluetooth direto sem PAN.
- **Falha na moldura:** confira drivers gráficos e o mesmo nível de privilégio para os processos. O aplicativo encerra a sessão se não consegue incorporar o vídeo.

## Fontes oficiais

- [Android Debug Bridge e autorização USB](https://developer.android.com/tools/adb)
- [scrcpy: projeto e requisitos](https://github.com/Genymobile/scrcpy)
- [scrcpy: controle e clipboard](https://github.com/Genymobile/scrcpy/blob/master/doc/control.md)
- [scrcpy: Windows](https://github.com/Genymobile/scrcpy/blob/master/doc/windows.md)
- [eframe](https://docs.rs/eframe/0.33.3/eframe/)
- [Bluetooth PAN no Windows](https://support.microsoft.com/en-us/windows/hardware/bluetooth/connect-to-a-bluetooth-network-in-windows)

