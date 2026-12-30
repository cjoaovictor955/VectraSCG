# Limites de acesso — leia antes de conectar

**Gestos de precisão** só enviam entrada em uma sessão de controle com Toque direto. A grade não vê o conteúdo da tela nem verifica o alvo. Usa a última resolução consultada no Android e a orientação inferida do vídeo. Se a proporção divergir em mais de 5%, as medidas estiverem ausentes ou a entrada for recusada, o envio pelo mapa fica indisponível. Mudanças que conservam a proporção podem passar despercebidas. Atualize as informações depois de alterar o tamanho de exibição. Pressionar usa um deslize sem deslocamento e o resultado depende do aplicativo e do tempo configurado no Android.

A pausa da fila aguarda o fim da operação ADB em curso e respeita o prazo da sessão. Encerrar ou cancelar não permite retomar esse lote. O envio nativo sobre a imagem do scrcpy é independente da fila. O contador opcional mede os quadros informados pelo scrcpy no PC. Uma imagem parada pode gerar 0 FPS. O suporte aos codecs depende do aparelho.

Desde a versão 0.12.0, cada lote pode ser cancelado separadamente. Arquivos já concluídos permanecem no Android e um arquivo em trânsito pode ficar parcial. O progresso conta bytes de arquivos confirmados pelo ADB. Conexões recentes só preenche endereços usados nesta execução. Uma nova sessão continua exigindo autorização.

## Central de IA — 0.11.0 (16/11/2026)

Configuração ganhou uma central com abas de API e conversa: consulta de modelos, ID manual, filtro, limite de tokens e adaptadores OpenAI compatível (OpenAI, Groq, xAI/Grok e servidores locais), Gemini e Claude nativos. Endereços personalizados precisam usar um desses protocolos; não há compatibilidade automática com qualquer API.

Chave e conversa ficam apenas em memória. Envio optativo, escopos separados e aprovação de cada ação. Android mantém consentimento manual e bloqueios no worker; fontes/Cargo somente na edição developer com workspace explícito. Revogação limpa contexto; requisições já enviadas não são desfeitas. Recarga da UI aguarda desconectar a IA quando houver chave/conversa/operação ativa. Veja [IA.md](IA.md) para configuração, privacidade e limites.


**MCP de desenvolvimento (0.8.0):** disponível somente pelo executável dedicado e workspace explícito, em pacote developer. Pode ler/alterar fontes, executar Cargo e enviar imagens da interface ao cliente de IA escolhido. Não é sandbox: compilar/testar pode executar código do projeto com os privilégios do desenvolvedor. O aplicativo comum não inicia MCP. A captura do renderer mostra apenas egui; imagem do Android exige autorização própria. Cada sessão Android exige consentimento manual e permissão MCP, com imagens e arquivos inicialmente desligados. Nenhuma ferramenta aprova essa autorização. Leia [MCP.md](MCP.md) no checkout/pacote developer; todos os limites abaixo continuam válidos.

VectraSCG é para aparelhos próprios ou para os quais você tem autorização. Nenhum botão no PC substitui a confiança exigida pelo Android.

| Situação | O que é possível | O que não é possível |
|---|---|---|
| Android iniciado, depuração USB ativa e PC autorizado | Espelhar e controlar dentro das permissões do Android; acesso pode continuar com painel quebrado | Garantir acesso a telas protegidas ou ignorar credenciais |
| Wi-Fi previamente configurado e PC pareado | Conectar via IP alcançável e autorizar sessão sem cabo; Android 11+ permite pareamento por código | Ativar depuração, ler código ou autorizar no lugar do Android sem acesso prévio |
| Bluetooth PAN configurado e ADB TCP/IP acessível | Tentar espelhamento via IP da rede PAN, com possível baixa performance | Espelhar por pareamento Bluetooth comum, garantir compatibilidade ou configurar PAN automaticamente |
| Tela sem toque, mas com imagem | Um mouse OTG pode ajudar a configurar o Android; talvez seja necessário parear um mouse Bluetooth antes de reconectar ao PC e aceitar a chave RSA | Ativar depuração apenas pelo cabo; garantir OTG e ADB simultâneos em um hub comum |
| Tela sem imagem, PC já autorizado | Pode funcionar se Android, USB e captura de tela funcionam; credenciais continuam necessárias | Garantir funcionamento se o dano afetou outras peças |
| Tela sem imagem, PC nunca autorizado | Pode exigir reparo temporário ou saída de vídeo externa em aparelhos compatíveis | Aprovar remotamente o diálogo RSA usando este programa |
| Depuração desativada | Configurar diretamente no Android, se ainda houver acesso físico funcional | Conceder depuração pelo VectraSCG sem acesso prévio |
| Senha, PIN ou biometria | Usar as credenciais válidas pelos meios aceitos pelo Android; biometria pode exigir contato físico | Remover senha, adivinhar PIN, ignorar criptografia ou simular biometria |
| Celular desligado ou não inicia | Encaminhar a reparo e preservar dados | Ligar por software sem suporte físico, controlar sistema que não inicia ou recuperar dados criptografados |
| Porta USB danificada, mas Android inicia | Wi-Fi pode funcionar se já configurado/autorizado; PAN depende de preparação anterior e suporte do fabricante | Forçar uma conexão USB defeituosa ou conceder depuração sem acesso prévio |
| Apps bancários, DRM, políticas corporativas e telas seguras | Usar somente o que o Android permite capturar/controlar | Contornar `FLAG_SECURE`, DRM, administração corporativa ou permissões |
| iPhone/iPad | Não há suporte nesta versão | Espelhar/controlar iOS por esta implementação ADB |

## Autorizações distintas

1. **No Android:** habilitar depuração e aceitar a chave RSA do PC. Pode permanecer autorizada após fechar o VectraSCG.
   Por Wi-Fi moderno, habilitar Depuração sem fio e parear por código. Para PAN, parear os sistemas e preparar a rede Bluetooth não substitui a autorização ADB.
2. **No VectraSCG:** autorizar cada sessão e escolher visualizar/controlar, áudio e clipboard. Desconexões não reconectam automaticamente a sessão.

Somente visualizar bloqueia controles e transferências pelo scrcpy. Controle permite ações reais nos aplicativos e pode permitir transferir arquivos/instalar APK arrastando-os na tela. Copiar/colar manualmente pode transferir texto mesmo sem sincronização automática de clipboard.

**Encerrar sessão** fecha o scrcpy, invalida comandos pendentes e encerra a permissão local. Uma operação já recebida pelo Android pode terminar. Para remover a confiança USB de fato, no Android use **Opções do desenvolvedor > Revogar autorizações de depuração USB** ou desative a depuração. O VectraSCG não altera essas configurações silenciosamente.

O software não oferece acesso root nem “permissão de tudo”. Cada acesso continua limitado pelo sistema operacional, pelo usuário, pelo fabricante e pelos aplicativos. USB não garante acesso a arquivos privados, dados de apps, senhas ou dados após reinício sem desbloqueio.

**Limites de rede:** pareamento Bluetooth comum não espelha o Android. O modo PAN é experimental, exige rede IP alcançável e ADB de rede previamente ativado; o programa não confirma a rota física escolhida pelo Windows. ADB TCP/IP legado não garante TLS, pode escutar em outras interfaces e pode permanecer ativo após encerrar o programa. Há botão para solicitar retorno ao modo USB, mas depuração sem fio moderna e pareamentos precisam ser revogados separadamente no Android. Consulte [CONEXOES.md](CONEXOES.md).

## Performance e privacidade

**Proteção de cópias na 0.7.0:** se a pasta do lote já existir, o envio falha em vez de reutilizá-la. Nomes selecionados que diferem apenas por maiúsculas/minúsculas recebem prefixo; colisões dentro da mesma pasta precisam ser renomeadas pelo usuário. O cancelamento direto e o temporizador limitam o trabalho ainda pendente; não desfazem cópias aceitas pelo Android e podem deixar arquivos parciais. Limpar o histórico afeta apenas registros em memória.

**Central do Android:** informações e lista de atividades do lançador são consultadas somente por solicitação, durante uma sessão autorizada, inclusive somente visualização. Ficam na memória e são limpas ao encerrar a sessão. Não incluem conteúdo privado dos aplicativos. Nomes/atividades, métricas, temperatura e espaço livre dependem do Android/fabricante; ausência não significa valor zero. Abrir apps/configurações e enviar mídia exigem controle. Um atalho de configurações não ativa opções nem concede permissões.

**Só no PC** solicita apagar a tela física. O sistema pode reacendê-la, bloquear o celular ou suspender o vídeo. Se a tela nunca puder acender, não há garantia de uso seguro nessa condição. Um celular em repouso pode exigir intervenção no aparelho. Reduzir FPS e resolução não garante economia de bateria ou suporte do codificador.

**Energia e prazo:** manter acordado e apagar tela física são opções explícitas de controle, inicialmente desligadas. Manter acordado depende de alimentação e altera uma preferência temporária restaurada pelo mecanismo de limpeza do scrcpy quando possível; não se garante restauração em falha do aparelho. Tela física apagada não equivale a bloqueio ou desbloqueio. O temporizador encerra somente a sessão local, pode atrasar alguns segundos por I/O e não revoga confiança ADB nem desfaz ações recebidas pelo Android. Perfis de vídeo são configurações solicitadas, sem garantia de desempenho.

**Arquivos:** o painel Transferências copia arquivos/pastas para o armazenamento compartilhado, preservando os originais no PC e criando uma pasta por lote. APK nesse painel é apenas arquivo. Arrastar diretamente na imagem usa o scrcpy: APK solicita instalação e arquivos comuns vão para `/sdcard/Download`, podendo substituir nomes existentes. O cancelamento do painel vale somente para sua fila e pode deixar arquivos parciais no Android. Não há acesso garantido aos dados privados dos aplicativos, recuperação de arquivos apagados ou sincronização permanente. Somente visualizar bloqueia ambos os caminhos, inclusive no worker do painel.

**Só tela:** altera a apresentação da janela, sem ampliar permissões. Fixar mantém o celular sobre outros programas; Ctrl+Alt+F9 retorna ao painel. Ocultar a barra só é oferecido quando esse atalho nativo está disponível. Tela cheia ocupa o monitor; o modo compacto permite trabalhar ao lado de outros programas. Foco no vídeo continua necessário para usar mouse/teclado Android.

**Mouse e teclado:** o padrão UHID simula periféricos físicos, captura o cursor na tela espelhada e libera com Alt esquerdo, Ctrl+Alt+F8 ou o botão Liberar mouse. Alt direito permanece para AltGr. Para digitar, é necessário foco na imagem e num campo de texto do Android; acentos e símbolos exigem layout físico compatível no Android. O botão Layout / teclado na tela apenas abre essa configuração, sem alterá-la. Depende do kernel, do utilitário nativo `hid` e de acesso autorizado a `/dev/uhid`; não remove políticas do fabricante. No modo UHID, navegação usa relatórios HID, enquanto coordenadas e texto do console exigem mudar para Toque direto. Toque direto pode exigir “Depuração USB (configurações de segurança)” no próprio aparelho, inclusive por Wi-Fi. Nenhuma dessas permissões é concedida automaticamente pelo VectraSCG.

Os limites disponíveis de 5 a 120 FPS são solicitações. Resolução, rede, encoder, driver gráfico, tela e hardware influenciam. O padrão é 60 FPS. O buffer de 50 ou 100 ms pode reduzir oscilações com atraso adicional. A opção de 0 ms prioriza resposta imediata. A meta em MB sugere uma taxa de vídeo entre 1 e 32 Mb/s e não impõe um limite de dados. Áudio depende de suporte e autorização de captura. O app não salva vídeos, telas ou conteúdo do console. Diagnósticos temporários podem mostrar modelo e serial. O programa não envia telemetria, mas aplicativos no celular continuam usando a internet conforme suas próprias configurações.

