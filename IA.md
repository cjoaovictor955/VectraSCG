# IA por API — VectraSCG 0.16.0

O filtro local de modelos aceita várias palavras em qualquer ordem. O contador indica quantos itens correspondem à busca e é possível limpar o filtro sem consultar novamente a API. A lista carrega visualmente apenas as linhas visíveis.

Com o rascunho vazio, escolha uma sugestão sobre USB, Wi-Fi ou vídeo. A sugestão só preenche o campo. Revise a pergunta e clique em **Enviar mensagem** para transmiti-la. O contador e **Limpar rascunho** funcionam localmente. Limpar o campo não desfaz um pedido já enviado. As confirmações das ações continuam separadas.

Quando o envio falha, o rascunho continua editável. Se a API falhar depois de concluir uma ação aprovada, **Retomar resposta** envia novamente o histórico e os resultados já obtidos. As ações locais aceitas não são executadas de novo. O provedor pode cobrar pelo novo pedido. Use **Copiar resposta exibida** para levar ao clipboard o texto mostrado na conversa.

## Como configurar

1. Abra **Configuração → Abrir central de IA → Configurar API**.
2. Escolha o provedor, confira a URL base e o protocolo e informe sua chave no campo protegido. Servidores locais podem dispensar chave.
3. Clique **Consultar modelos desta API**. Filtre e selecione um modelo, ou informe seu ID manualmente. Ajuste o limite de tokens de saída conforme o modelo e seu orçamento.
4. Abra **Conversa e ações**, marque a autorização de envio e escreva sua mensagem.
5. Para operar o aplicativo, habilite propostas de ações e os escopos necessários. Cada proposta mostra a função e seus argumentos e só executa após **Aprovar esta ação**.

A chave, conversa e permissões ficam apenas na memória deste processo; não são salvas pelo VectraSCG. Fechar a janela da central preserva esses dados em memória. **Desconectar / esquecer chave** limpa chave e conversa. Alterar endereço/protocolo/provedor também remove a chave; alterar chave/modelo limpa contexto e permissões. Não cole credenciais na conversa.

## Provedores e compatibilidade

| Provedor | Protocolo | URL base padrão |
|---|---|---|
| OpenAI | OpenAI compatível (Chat Completions) | https://api.openai.com/v1 |
| Groq | OpenAI compatível | https://api.groq.com/openai/v1 |
| xAI / Grok | OpenAI compatível | https://api.x.ai/v1 |
| Gemini | Gemini nativo (generateContent) | https://generativelanguage.googleapis.com/v1beta |
| Anthropic / Claude | Anthropic nativo (Messages) | https://api.anthropic.com/v1 |
| Servidor local | OpenAI compatível | http://127.0.0.1:1234/v1 (ajustável) |
| Personalizado | Um dos três protocolos acima | Informada pelo usuário |

Não existe protocolo universal para qualquer API. Serviços com autenticação OAuth, assinatura de requisições, Azure/Bedrock/Vertex ou formatos próprios podem exigir adaptadores adicionais. O endereço personalizado não implementa automaticamente um protocolo novo. Nem todo modelo de um provedor suporta Chat Completions, ferramentas ou imagens.

A listagem consulta o catálogo retornado pela API com sua credencial: **não garante acesso de inferência, quota, crédito ou suporte a ferramentas/imagens**. Modelos não são uma lista fixa embutida. Se o provedor restringir a listagem, use um ID válido manualmente. Uma recusa exige conferir protocolo, modelo, permissões e limites; o programa não repete pedidos automaticamente.

## Permissões e ações

- **Conversa:** texto e resultados aprovados são enviados ao endereço configurado. Provedores podem cobrar e aplicar suas próprias políticas de retenção. O programa não consulta contatos, clipboard ou conteúdo de apps automaticamente.
- **Aplicativo:** diagnóstico limitado e navegação por ferramentas tipadas existentes. Nenhum shell arbitrário é anunciado.
- **Android:** consulta/controle exige escopo na central e autorização humana de uma sessão no VectraSCG, além da confiança ADB no aparelho. O consentimento da sessão também precisa permitir automação por IA/MCP. Serial/endereço e informações autorizadas podem integrar resultados enviados à API.
- **Imagens:** exige escopo próprio; cada captura exige aprovação. Imagem do Android também depende da permissão de imagens da sessão. Captura da interface mostra egui, sem capturar o monitor ou o vídeo SDL sobreposto.
- **Arquivos:** cópias PC → Android precisam do escopo próprio e permissão de arquivos da sessão; destinos e validações continuam os da fila gerenciada.
- **Código:** somente na edição de desenvolvimento iniciada com workspace explícito. Permite leitura/edição revisada por SHA-256 e Cargo. Compilar/testar executa código com os privilégios do desenvolvedor; revise propostas e resultados antes de aprovar. A edição comum não ganha acesso às fontes.

**Somente visualizar** continua bloqueando entrada e cópias no backend. A IA não pode aprovar o consentimento Android, contornar senha, ADB, INJECT_EVENTS, DRM ou políticas do fabricante. Tela física quebrada não garante acesso: veja [LIMITES.md](LIMITES.md).

Revogar um escopo limpa a conversa e propostas para impedir reenvio de resultados antigos. Trocar/encerrar uma sessão Android também limpa o contexto que tinha acesso ao Android. Resultados de geração antiga são descartados.

**Parar IA** cancela propostas e envios seguintes. Uma requisição HTTP já em voo pode levar até 60 s para retornar; dados já enviados não podem ser recolhidos. Ações aceitas podem terminar e não são desfeitas. Cópias já enfileiradas devem ser canceladas em **Transferências**. Não há repetição automática de ações interrompidas.

## Limites técnicos e diagnóstico

- HTTPS para serviços remotos; HTTP somente loopback. URLs não aceitam credenciais, query ou fragmento. Redirecionamentos são recusados e a chave vai apenas em cabeçalhos. Conexão direta, sem proxy automático, certificado personalizado ou desativação de TLS.
- A conexão tem prazo de 10 s. Cada resposta de chat e a consulta completa do catálogo têm prazo de 60 s. Rede roda fora da UI. Sem streaming e sem retries automáticos.
- Catálogo: até 10 páginas / 1.000 modelos. Saída: 128–16.384 tokens, padrão 4.096; o provedor pode impor limites menores.
- Até quatro propostas por resposta e oito rodadas de ferramentas por mensagem. Contexto local: até 64 mensagens nativas / 24 MiB estimados; exceder limpa contexto e permissões. Requisição JSON até 32 MiB, resposta até 4 MiB. Histórico visível é abreviado e limitado a 32 entradas.
- A recarga do processo da interface fica bloqueada enquanto houver chave, conversa, rascunho ou operação IA ativa para evitar perda silenciosa. Desconecte a IA para liberar a atualização. O supervisor MCP mantém sua conexão.
- Chaves não integram diagnóstico/MCP, exemplos ou logs. A central não fornece ferramenta para clientes externos lerem/configurarem chaves. Memória do processo não é um cofre nem é isolada de um administrador/depurador local.
- Mensagens de erro HTTP são resumidas e omitem corpo bruto, endereço completo e cabeçalhos. Para erro de autenticação, confira a chave/projeto; para limite/quota, confira cobrança. Nenhum teste desta entrega consumiu uma API paga ou credencial real.

## Referências dos protocolos

[OpenAI Chat Completions](https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create), [Groq](https://console.groq.com/docs/tool-use/overview), [xAI](https://docs.x.ai/developers/model-capabilities/legacy/chat-completions), [Gemini — modelos](https://ai.google.dev/api/models), [Gemini — funções](https://ai.google.dev/gemini-api/docs/function-calling), [Claude — Messages](https://platform.claude.com/docs/en/api/messages/create), [Claude — modelos](https://platform.claude.com/docs/en/api/models/list). Compatibilidade foi verificada por contratos e servidores simulados; homologação com contas reais e aparelhos físicos permanece pendente.
