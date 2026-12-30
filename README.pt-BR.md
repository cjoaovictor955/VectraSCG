# VectraSCG

**Security Control Gateway** · Android no Windows · Código aberto sob a licença MIT

Espelhe seu Android por USB ou Wi-Fi e escolha o que o PC pode fazer em cada sessão. Use o mouse e o teclado, envie arquivos ou deixe uma janela compacta ao lado do trabalho. A interface é em português brasileiro. O espelhamento dispensa conta e provedor de IA.

[**Baixar 0.16.0 para Windows x64**](https://github.com/cjoaovictor955/VectraSCG/releases/download/v0.16.0/VectraSCG-0.16.0-windows-x64.zip) · [SHA-256](https://github.com/cjoaovictor955/VectraSCG/releases/download/v0.16.0/VectraSCG-0.16.0-windows-x64.zip.sha256) · [Notas da versão](https://github.com/cjoaovictor955/VectraSCG/releases/tag/v0.16.0)

[Site](https://cjoaovictor955.github.io/VectraSCG/pt.html) · [English](README.md) · [Segurança](SECURITY.md) · [Licença MIT](LICENSE)

![Prévia do espelhamento na edição de desenvolvimento, aguardando autorização](https://github.com/cjoaovictor955/VectraSCG/raw/main/docs/workspace.png)

## Instalar ou atualizar

1. Baixe o ZIP para Windows x64 e o arquivo de verificação acima. Os arquivos “Source code” do GitHub contêm os fontes.
2. Na pasta de downloads, execute `Get-FileHash -Algorithm SHA256 .\VectraSCG-0.16.0-windows-x64.zip` no PowerShell. Compare os 64 caracteres com o arquivo de verificação. Se houver diferença, pare. O executável não tem assinatura digital.
3. Se estiver atualizando, encerre a sessão e feche a versão anterior. Extraia o ZIP inteiro em uma pasta nova. Mantenha `tools` junto de `VectraSCG.exe` e abra o app como usuário comum.
4. No Android autorizado, ative a depuração USB, use um cabo de dados e confirme o PC no celular. Para Wi-Fi, use **Conexões** em uma rede privada. A porta de pareamento pode ser diferente da porta de conexão. Bluetooth exige uma rede PAN já configurada. Veja o [guia de conexões](CONEXOES.md).
5. Selecione o aparelho e confira as permissões em **Autorizar e conectar**. Comece por **Somente visualizar** se precisar apenas da imagem. Encerrar a sessão interrompe o controle pelo app. Para revogar a confiança no PC, use as opções do desenvolvedor do Android.

**Ferramentas ausentes?** Na edição comum, clique em **Instalar / Baixar automaticamente** no aviso ou em **Configuração**. O PowerShell baixa o pacote oficial do scrcpy com ADB. O app verifica os arquivos antes de instalar em `tools/scrcpy`. Se a pasta contiver arquivos desconhecidos ou o PowerShell estiver restrito, extraia o ZIP completo em uma pasta nova.

> **Para recuperar o mouse, pressione Ctrl + Alt + F8.** No modo físico, pressione e solte Alt esquerdo para alternar a captura.

## Uso no dia a dia

| Objetivo | Como fazer |
| --- | --- |
| Manter só o celular visível | Selecione **Só tela** e, se quiser, fixe a janela acima das demais. |
| Buscar uma função | Pressione **Ctrl + K**, digite uma palavra, navegue com as setas e confirme com Enter. |
| Enviar arquivos | Arraste arquivos para **Transferências**. Pause ou cancele o lote na fila. Uma cópia em curso pode terminar após a pausa. Soltar um APK diretamente no vídeo pode solicitar instalação. |
| Conferir a fluidez | Ative **Mostrar FPS** e veja as últimas 30 amostras na **Central do Android**. Uma imagem estática pode indicar zero FPS. |

## Controles de precisão e atalhos · 0.16.0

- Em **Espelhamento → Direcional**, use as setas, Tab, Enter e Esc. **Apagar** remove antes do cursor e **Del** remove à frente. Em **Só tela → Mais**, há opções de navegação, edição, sistema e mídia. Cada aplicativo decide como responder às teclas.
- Para gestos, conecte com controle em **Toque direto (SDK)**. Abra **Ações rápidas → Gestos de precisão → Atualizar informações**. Essa consulta usa os dados da Central e a resolução informada pelo Android. Sem medidas compatíveis, o mapa é demonstrativo e o envio fica bloqueado.
- Clique para posicionar um toque ou uma pressão longa. Em **Deslizar**, arraste do início ao fim ou selecione um sentido. **Inverter** troca os pontos. Ajuste X e Y em pixels e a duração entre 50 e 5.000 ms. **Conferir no espelhamento** leva ao botão ao lado do vídeo sem disparar a ação. Apenas **Enviar gesto** envia o gesto preparado.
- O mapa é uma grade sem captura da tela. A escala usa a resolução lógica do Android quando disponível e acompanha a orientação do vídeo. Atualize depois de mudar resolução, dobrar o aparelho ou trocar de tela. O Android pode recusar a simulação de toques mesmo quando o vídeo funciona.
- O console aceita também `cima`, `baixo`, `esquerda`, `direita`, `tab`, `esc`, `backspace` e `delete`. Use `enter` para confirmar. Os comandos existentes permanecem disponíveis.
- Na Central, consulte os aplicativos, pesquise por vários termos do pacote ou atividade e marque favoritos da sessão. A atualização da lista mantém os componentes ainda presentes. Encerrar a sessão limpa os favoritos.
- **Ctrl+K** prioriza palavras e aceita PgUp/PgDn para ir ao primeiro ou último resultado. O histórico de transferências mostra o que falta confirmar e a média dos envios confirmados de cada lote, excluindo espera e pausas entre arquivos.
- Em Configuração, **Navegação** solicita 960 px, 24 FPS e 4 Mb/s. **Alta fluidez** solicita 1280 px, 90 FPS e 12 Mb/s. **Equilibrado** permanece o padrão. Ajuste a meta em MB para obter uma sugestão de taxa para o temporizador escolhido ou um minuto sem temporizador. A taxa só muda ao aplicar. A estimativa exclui áudio e outros dados e o consumo real pode ultrapassá-la.

![Grade para preparar um gesto na prévia de desenvolvimento](https://github.com/cjoaovictor955/VectraSCG/raw/main/docs/gestures.png)

## Celular limitado ou com tela danificada

O aparelho precisa iniciar e aceitar a conexão ADB. Se a depuração já estava ativa e o PC continua autorizado, o espelhamento pode funcionar. Se o Android solicitar uma confirmação e não houver como interagir com ele, o app não poderá aprovar pelo celular. Um monitor ou periférico externo compatível pode ajudar. Bloqueios, criptografia e conteúdo protegido continuam sujeitos às regras do Android. Veja os [limites de acesso](LIMITES.md).

1. Em **Configuração**, escolha **Mínimo** para reduzir o trabalho solicitado ao codificador. Para ler texto com mais detalhe e pouca animação, experimente **Leitura**. O cálculo em MB usa a taxa alvo de vídeo multiplicada pela duração. Serve de referência, sem medir o tráfego real ou o consumo de energia.
2. Para espelhar com o painel físico apagado, selecione **Poupar bateria · só no PC** em Configuração ou na autorização de controle. Esse botão aplica Mínimo e H.264, desativa o áudio, desmarca manter acordado, solicita apagar a tela física e evita o pedido inicial para acordar. **Restaurar energia padrão** desmarca somente as três opções de energia. Se mudar uma opção após aceitar os limites, confira e confirme de novo.
3. Com o vídeo em foco, use **Alt esquerdo + O** para apagar a tela física ou **Alt esquerdo + Shift + O** para acendê-la. O aparelho pode bloquear ou suspender o vídeo. Se estiver dormindo, pode ser necessário acordá-lo e autorizar o PC no próprio Android. Se a tela nunca puder acender, não dependa disso como garantia. **Somente visualizar** preserva o bloqueio dos comandos de energia.
4. Na **Central do Android**, clique em **Atualizar informações**. A última consulta pode sugerir ações para bateria abaixo de 20% sem carregamento confirmado, menos de 512 MiB de RAM disponível ou menos de 1 GiB de armazenamento livre. São orientações locais, sem ajustes automáticos.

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

### Controle negado com INJECT_EVENTS

Essa é uma restrição do Android/fabricante, distinta da autorização ADB e da conexão Wi-Fi. O modo padrão UHID oferece uma rota de mouse/teclado físicos e navegação por periférico HID quando o aparelho permite. Clique na imagem para capturar o mouse e pressione e solte Alt esquerdo para soltá-lo. Ctrl+Alt+F8 devolve o foco ao PC. Os botões de navegação usam relatórios HID no modo UHID.

Para usar **Toque direto**, no Xiaomi/Redmi/POCO habilite manualmente **Opções do desenvolvedor > Depuração USB (configurações de segurança)**, confirme no aparelho e reinicie-o. A opção é diferente de Depuração USB e também pode afetar a conexão Wi-Fi. Depois reconecte e autorize a sessão. O VectraSCG não concede essa permissão pelo PC. Leia os [requisitos oficiais](https://github.com/Genymobile/scrcpy/blob/v5.0.1/README.md#prerequisites).

No UHID, todos os botões do mouse são encaminhados ao Android. Atalhos internos do scrcpy que simulam teclas SDK ainda podem exigir `INJECT_EVENTS`; prefira os botões laterais do VectraSCG. O layout do teclado físico é configurado no Android. Alguns gestos de toque, como multitouch, não são equivalentes ao mouse físico.

O erro de injeção agora apresenta orientação em português e não cancela a sessão de vídeo. Se o fabricante não disponibilizar UHID e não permitir a autorização adicional, somente visualização continua disponível.

## Privacidade e integrações opcionais

Áudio e sincronização automática da área de transferência começam desativados. A [Central de IA](IA.md) pode enviar mensagens e resultados autorizados ao provedor escolhido. Confira o endereço e os custos antes de usar. Nunca exponha o ADB à internet.

O ZIP público inclui apenas a edição comum. O [MCP de desenvolvimento](https://github.com/cjoaovictor955/VectraSCG/blob/main/MCP.md) exige uma compilação separada. Use apenas clientes e projetos confiáveis. O MCP pode editar fontes e executar Cargo com suas permissões. O acesso ao Android continua exigindo autorização separada.

Se o cliente estava conectado a uma versão anterior à 0.15, reconecte o MCP uma vez para carregar a ponte. Depois de `cargo build --release --locked` em um workspace confiável, a ponte troca o supervisor e a interface assim que não houver sessão ou operação que impeça a troca. O painel MCP mostra a versão e a contagem de trocas. A janela fechada continua fechada. Veja [como conferir e resolver uma atualização pendente](https://github.com/cjoaovictor955/VectraSCG/blob/main/MCP.md).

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
.\scripts\Build-Portable.ps1
```

`Build-Portable.ps1` verifica, compila e cria uma nova pasta e ZIP em `dist/`, sem sobrescrever pacotes anteriores. Não execute o aplicativo como administrador sem necessidade; a interface e o scrcpy precisam estar no mesmo nível de privilégio.

Use `-Developer` somente para uma compilação local de desenvolvimento. Consulte o [mapa do projeto](README.md#project-map) e os [avisos de terceiros](THIRD-PARTY-NOTICES.md).

