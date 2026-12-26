# Componentes de terceiros

O código do VectraSCG é distribuído sob MIT. As dependências Rust mantêm suas próprias licenças, registradas nos respectivos pacotes do Cargo e fixadas em Cargo.lock. Principais bibliotecas: eframe/egui (MIT ou Apache-2.0), raw-window-handle (MIT ou Apache-2.0) e windows-sys (MIT ou Apache-2.0).

O suporte de desenvolvimento MCP usa também serde_json, base64 e sha2 (MIT ou Apache-2.0) e png (MIT ou Apache-2.0). Os textos aplicáveis, inclusive dependências transitivas, acompanham o pacote em `THIRD-PARTY-LICENSES`; consulte Cargo.lock para as versões fixadas.

A integração opcional de IA usa reqwest 0.12.28 (MIT ou Apache-2.0), rustls/webpki e dependências de HTTP/TLS. Suas licenças acompanham o mesmo diretório THIRD-PARTY-LICENSES; Cargo.lock fixa as versões transitivas. Provedores de IA são serviços externos opcionais e não fazem parte da distribuição.

A edição portátil inclui, sem modificar, a distribuição oficial **scrcpy 5.0.1 Windows x64**, publicada por Genymobile:

- Origem: https://github.com/Genymobile/scrcpy/releases/tag/v5.0.1
- Pacote: scrcpy-win64-v5.0.1.zip
- SHA-256: b12a2c4ee8be317422451fc7dcf8ee20a71b5ea7ef9ad73ddd825a25316227a5
- Código-fonte e licença do scrcpy (Apache-2.0): https://github.com/Genymobile/scrcpy/tree/v5.0.1
- ADB / Android platform tools: https://android.googlesource.com/platform/packages/modules/adb/
- SDL: https://www.libsdl.org/
- FFmpeg: https://ffmpeg.org/

O diretório tools/scrcpy conserva os avisos e licenças do arquivo oficial. As licenças aplicáveis a ADB, SDL, FFmpeg e demais bibliotecas não são substituídas pela licença MIT do VectraSCG. Consulte os textos incluídos na distribuição.
