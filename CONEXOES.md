# Conexões — VectraSCG

## Confirmação do destino (0.11.2)

O programa confere endereço/porta nas respostas de pareamento e conexão e o transporte selecionado na desconexão; uma mensagem de sucesso para outro destino não é aceita. IPv6 com grafias equivalentes é comparado como endereço. O prompt nativo Enter pairing code: é reconhecido; código continua somente em stdin e omitido de erros. Não houve homologação física nova: a correção foi coberta com fixtures e respostas inválidas, sem reconexão automática nem troca de aparelho.

| Transporte | Preparação | Limite principal |
|---|---|---|
| USB | Cabo de dados, depuração USB e confiança RSA no Android | Não concede autorização sozinho |
| Wi-Fi moderno | Android 11+, mesma rede, depuração sem fio e pareamento por código | Código expira; portas de pareamento/conexão podem diferir e mudar |
| Wi-Fi legado | Android previamente autorizado por USB; ativação explícita de ADB TCP/IP | Não garante TLS e pode permanecer ativo após fechar o app |
| Bluetooth PAN experimental | Pareamento nos sistemas, compartilhamento Bluetooth/PAN e ADB TCP/IP acessível no IP PAN do celular | Bluetooth comum não espelha; depende de hardware/fabricante e pode ser lento ou inviável |

## Wi-Fi recomendado: pareamento Android 11+

1. Mantenha PC e celular na mesma rede local confiável.
2. No Android, habilite Opções do desenvolvedor > Depuração sem fio. Autorize a rede quando solicitado pelo Android.
3. Abra Parear dispositivo com código de pareamento no celular e deixe o diálogo aberto.
4. Em **Conexões** no VectraSCG, selecione Wi-Fi. Preencha o **IP:porta de pareamento** e os 6 dígitos. Clique Parear este PC.
5. Na tela principal de Depuração sem fio do Android, copie o **IP:porta de conexão**. Se o IP for o mesmo, deixe o campo de conexão vazio, clique em **Usar IP do pareamento** e digite a porta indicada. Se repetir o endereço completo, o painel avisa para conferir a porta.
6. Clique Conectar transporte. Depois selecione o aparelho e clique Autorizar sessão.

O código exige exatamente seis dígitos. Um erro no endereço de pareamento permite corrigi-lo antes de consumir o código. Para IPv6 com índice de interface, a comparação preserva o índice, por exemplo `[fe80::1%3]:37123`.

O pareamento moderno usa o mecanismo seguro do Android. O código vai pelo stdin do ADB, não pela linha de comando, e não é persistido pelo aplicativo. Parear cria confiança persistente no Android e pode fazer o próprio ADB descobrir/conectar transportes conhecidos, mesmo sem iniciar uma sessão VectraSCG.

Rede de convidados, VPN, firewall e isolamento de clientes podem impedir comunicação. O PC pode estar por Ethernet, desde que alcance o celular na mesma rede. O programa não abre portas no roteador e não configura firewall.

## Reutilizar um endereço confirmado

O painel confere o formato antes de enviar ao ADB. Cole o endereço completo com a porta. Em IPv6, use colchetes e mantenha o índice da interface quando necessário. Uma entrada longa demais é recusada mesmo que o início pareça válido. O aviso de IP ou interface divergente ajuda a conferir se os campos apontam para o mesmo aparelho.

Use **Alterar porta** para substituir a porta de conexão. Os controles de reaproveitamento de IP funcionam nos dois sentidos entre pareamento e conexão. Confira a porta de cada etapa no Android. Remover um item recente só altera a lista local, sem desconectar o transporte nem revogar a chave.

**Conexões recentes** lista até seis destinos que o ADB confirmou nesta execução. Escolha um endereço para preencher o IP, a porta e o tipo de rede. Confira a porta atual do Android antes de clicar **Conectar transporte** ou pressionar Enter no campo de conexão. A lista pode ser limpa ali mesmo e fica apenas em memória. Ela inclui endereço e tipo de rede. O código de pareamento continua fora do histórico.

Ao conectar, o endereço pode ser selecionado quando aparecer na descoberta nos próximos oito segundos. Selecionar outro dispositivo ou iniciar outra operação de rede cancela essa seleção pendente. Para espelhar, confirme o aparelho no diálogo de autorização.

## Compatibilidade: preparar ADB TCP/IP com USB

1. Conecte por USB, ative depuração e autorize este PC no Android.
2. Encerre qualquer sessão de espelhamento. Em Conexões, selecione o aparelho USB na lista.
3. Leia o aviso e marque a autorização para alterar o ADB do aparelho.
4. Clique Ativar ADB TCP/IP por USB. Isso solicita `adb -s SERIAL tcpip 5555`, podendo reiniciar o transporte USB.
5. Informe o IP do **celular** na rede escolhida, com porta 5555, e conecte o transporte.
6. Autorize uma sessão separadamente.

**Esse modo não garante criptografia TLS e pode expor depuração em outras interfaces do celular.** Use somente uma rede confiável. Não encaminhe a porta para a internet. Autorizações ADB continuam necessárias.

Ao terminar, encerre a sessão e clique **Desativar ADB TCP/IP** com o aparelho selecionado. Isso solicita retorno do ADB legado ao modo USB e pode derrubar a conexão de rede. Se perdeu a conexão, use USB novamente ou reinicie o Android. A depuração sem fio moderna é desligada separadamente no Android.

## Bluetooth: somente rede PAN, de forma experimental

ADB/scrcpy não fornecem um transporte de espelhamento Bluetooth direto. O suporte implementado é **IP sobre Bluetooth PAN**, aproveitando a rede criada pelos sistemas. Não há aplicativo acompanhante Android nem perfil Bluetooth de vídeo próprio.

1. Pareie PC e celular pelo Bluetooth nas configurações dos sistemas.
2. No Android, habilite compartilhamento de conexão por Bluetooth, se o fabricante oferecer essa opção.
3. No Windows, conecte o PC à rede pessoal/PAN do celular. Consulte o [guia da Microsoft](https://support.microsoft.com/en-us/windows/hardware/bluetooth/connect-to-a-bluetooth-network-in-windows).
4. Prepare o ADB TCP/IP usando um USB já autorizado, conforme a seção anterior.
5. Selecione Bluetooth PAN no VectraSCG e informe o IP do **celular na interface PAN**, com porta 5555. O IP do PC não é o destino. O endereço varia e não é universal.
6. Conecte o transporte, selecione o aparelho e autorize a sessão. Em Conexões, escolha **Mínimo** (480 px, 15 FPS, 1 Mb/s) ou **Econômico** (720 px, 30 FPS, 2 Mb/s) para a próxima sessão. Ambos usam buffer imediato. Confira o áudio separadamente em Configuração.

O rótulo Bluetooth PAN é escolhido pelo usuário. O Windows determina a rota IP; o VectraSCG não inspeciona ou garante a interface física. Se também houver Wi-Fi e o endereço fornecido for o do Wi-Fi, o tráfego pode seguir por Wi-Fi. Use o IP da interface PAN e confira a conexão PAN nos sistemas.

É uma possibilidade de uso da conectividade IP, **não uma garantia de compatibilidade**: alguns fabricantes/operadoras não oferecem PAN ou bloqueiam ADB nessa interface. O programa não força acesso quando isso ocorre. Baixa largura de banda pode produzir atraso, perda de áudio, falhas ou vídeo inutilizável. Bluetooth PAN não foi homologado em hardware nesta entrega.

## Tela quebrada e encerramento

Wi-Fi/PAN só ajudam se o Android inicia e o transporte pode ser preparado/autorizado, ou já estava pronto. **Não é possível ler um código que não aparece, aceitar RSA, ativar depuração ou parear Bluetooth remotamente sem acesso prévio.** Uma porta USB danificada pode deixar de ser impedimento se Wi-Fi já estiver configurado e autorizado; PAN normalmente exige preparação anterior por USB.

Encerrar sessão fecha o vídeo e invalida comandos pendentes, mas não apaga confiança, pareamento ou configuração TCP/IP. Desconectar transporte envia `adb disconnect` somente para o destino selecionado, sem derrubar outras conexões. Descoberta do ADB pode conectar dispositivos pareados novamente; o VectraSCG não autoriza nem reinicia o espelhamento automaticamente.

Para revogar de fato: esqueça o PC em Depuração sem fio, revogue autorizações USB/desligue depuração e, para PAN, desligue o compartilhamento Bluetooth nos sistemas. Desativar o ADB legado não apaga pareamento Bluetooth nem pareamento Wi-Fi moderno.

Fontes: [Android ADB](https://developer.android.com/tools/adb), [arquitetura oficial ADB Wi-Fi](https://android.googlesource.com/platform/packages/modules/adb/+/refs/heads/main/docs/dev/adb_wifi.md), [conexões scrcpy](https://github.com/Genymobile/scrcpy/blob/v5.0.1/doc/connection.md).
