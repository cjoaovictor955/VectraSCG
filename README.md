# VectraSCG

**Security Control Gateway** · Android to Windows · Open source under MIT

**Mirror and control your Android device from Windows.** Connect over USB or a trusted Wi-Fi network, choose what the session can do, then use your mouse and keyboard or keep a small view-only window next to your work.

[**Download 0.16.0 for Windows x64**](https://github.com/cjoaovictor955/VectraSCG/releases/download/v0.16.0/VectraSCG-0.16.0-windows-x64.zip) · [SHA-256](https://github.com/cjoaovictor955/VectraSCG/releases/download/v0.16.0/VectraSCG-0.16.0-windows-x64.zip.sha256) · [Release notes](https://github.com/cjoaovictor955/VectraSCG/releases/tag/v0.16.0)

[Website](https://cjoaovictor955.github.io/VectraSCG/) · [Guia em português](README.pt-BR.md) · [Security](SECURITY.md) · [MIT license](LICENSE)

![Developer preview of the VectraSCG mirroring workspace waiting for an authorized phone, shown in Brazilian Portuguese](https://github.com/cjoaovictor955/VectraSCG/raw/main/docs/workspace.png)

VectraSCG is a portable Rust desktop application built with egui, ADB and scrcpy. The app interface is in **Brazilian Portuguese**. The website is available in English, Portuguese and Spanish. Basic mirroring works without an account or an AI provider.

## Get started

1. Download the **Windows x64 ZIP** and its matching `.sha256` file from [Releases](https://github.com/cjoaovictor955/VectraSCG/releases). GitHub's automatic source archives contain code only.
2. Verify the ZIP before opening it. In PowerShell, run `Get-FileHash -Algorithm SHA256 .\VectraSCG-0.16.0-windows-x64.zip` in your download folder. Compare all 64 characters with the published checksum. Stop if they differ. This build is unsigned.
3. Extract the entire ZIP into a new folder. Keep the `tools` folder next to `VectraSCG.exe`. Run the app as a standard Windows user.
4. For USB, enable **USB debugging** on an Android device you own or may administer. Use a data cable, unlock the phone and approve the computer on Android. For wireless debugging, open **Conexões** and pair on a private network. The pairing and connection ports can differ.
5. Select the device, review **Autorizar e conectar** and choose the permissions you need. Start with **Somente visualizar** for a read-only session. Closing the session ends app control. Revoke the PC separately in Android's developer settings when appropriate.

**Missing tools?** In the main Windows app, choose **Instalar / Baixar automaticamente** under **Ferramentas ausentes** or in **Configuração**. Windows PowerShell downloads the official scrcpy 5.0.1 x64 bundle, including ADB. The app checks the archive and files, installs them in `tools/scrcpy` beside the executable and rescans for devices. Downloading requires a click and a writable app folder. Android authorization is still required.

If the folder contains unverified files, preserve it and extract the full portable ZIP in a clean folder. Use the same fallback if PowerShell is restricted. A custom `VECTRA_TOOL_DIR` takes precedence. The MCP preview cannot start the installer.

> **Need your mouse back?** Press **Ctrl + Alt + F8**. In physical mouse mode, tapping left Alt also toggles capture.

## Using a low-end phone or a damaged display

- Choose **Mínimo** in **Configuração** for a 480 px longest edge, 15 FPS and a 1 Mb/s target. For static text, **Leitura** keeps 720 px at 5 FPS and 2 Mb/s. Estimated video traffic assumes the selected bitrate throughout the session. Actual usage varies.
- In a control session, **Poupar bateria · só no PC** selects Mínimo and H.264, disables audio and stay-awake, skips the wake request and asks Android to turn off the physical display. **Restaurar energia padrão** resets only the three power options. Review the settings and authorize the session.
- With the mirror focused, press **Left Alt + O** to turn off the phone display or **Left Alt + Shift + O** to turn it on. Device policies can still wake, lock or suspend the phone. A sleeping device may require a manual wake. View-only mode blocks power controls.
- **Central do Android → Atualizar informações** checks available RAM, storage and battery on demand. Low readings show suggestions. Nothing changes automatically.

## Everyday controls

| Goal | Where to go |
| --- | --- |
| Keep just the phone on screen | **Só tela** switches to a compact window with an optional always-on-top mode. |
| Use less bandwidth | **Configuração** lets you select resolution, bitrate and FPS before connecting. Start with H.264. Other codecs depend on the device. |
| Check frame delivery | Enable **Mostrar FPS** and open **Central do Android** to see the last 30 samples. A static screen can report zero FPS. |
| Send files | Use **Transferências** to queue, pause or cancel copies. A running ADB operation may finish after a pause. Dropping APKs directly onto the mirror can request installation. |
| Find an action | Press **Ctrl + K**, type a keyword, then use the arrow keys and Enter. |
| Connect without a cable | Use Android wireless debugging. Bluetooth requires a preconfigured PAN network. |

### Precision controls in 0.16.0

- In **Espelhamento**, choose **Direcional** to move focus, confirm or edit text. In **Só tela**, open **Mais** for navigation, system and media controls. App support for individual keys varies.
- For touch gestures, start a control session using **Toque direto (SDK)**. Open **Ações rápidas → Gestos de precisão → Atualizar informações**. Click to place a point or choose **Deslizar** and drag from start to end. Fine-tune X, Y and duration, then select **Conferir no espelhamento** to check the target before clicking **Enviar gesto**. Preparing a gesture sends no input.
- The grid contains no screenshot. It uses Android display dimensions and follows the orientation of the video. Without compatible measurements it stays in demo mode. Refresh after a display change. Android may deny input even after ADB authorization.
- In **Central do Android**, filter activities by multiple words or mark session favorites. **Transferências** reports the average for confirmed file pushes. **Configuração** estimates an integer video bitrate for a target in MB. Actual traffic can exceed this estimate.
- **Navegação** requests 960 px, 24 FPS and 4 Mb/s. **Alta fluidez** requests 1280 px, 90 FPS and 12 Mb/s. The default remains **Equilibrado**. Choose a lower limit when the encoder or network cannot keep up.

![Precision gesture grid in the developer preview](https://github.com/cjoaovictor955/VectraSCG/raw/main/docs/gestures.png)

## Can I use a phone with a broken screen?

The phone must boot and allow an authorized ADB connection. An already trusted computer can help if debugging is still enabled. If Android asks you to confirm a new key and you cannot interact with the phone, VectraSCG cannot approve it for you. A supported external display or input device may help. The app cannot bypass screen locks, device encryption, DRM or manufacturer restrictions.

## Privacy and optional integrations

- Each session requires local approval. Audio and automatic clipboard synchronization start disabled.
- The optional **AI center** can send prompts and approved results to a provider you choose. Check the endpoint and possible costs first. Changing the provider clears the previous credentials and draft. [AI guide in Portuguese](IA.md)
- The public ZIP omits the developer MCP executable. Its 26 tools include paginated workspace browsing and line-range reads with optional revision checks. Building the developer edition gives trusted local clients access to source files and Cargo inside an explicit workspace. Cargo can run code with your privileges. Android access requires separate approval. [Developer guide in Portuguese](https://github.com/cjoaovictor955/VectraSCG/blob/main/MCP.md)

### Developer MCP updates

Reconnect MCP sessions started before version 0.15 once to load the stdio bridge. After that, run `cargo build --release --locked` in a trusted workspace. The bridge automatically switches supervisors when the connection is idle and the session is safe to close. Check `vectra_dev_runtime` for a stable `transport_pid`, a changed `supervisor_pid` and an increasing `supervisor_updates` count. A closed preview stays closed. Only use builds you trust. No updates are downloaded.

## Build on Windows

Use Rust 1.88 or newer, PowerShell and the linker matching your Windows x64 Rust toolchain. The tested GNU setup uses MinGW-w64 with GCC and windres on PATH. The tool installer downloads the pinned official scrcpy archive and checks its SHA-256.

```powershell
git clone https://github.com/cjoaovictor955/VectraSCG.git
Set-Location VectraSCG
.\scripts\Install-Tools.ps1
cargo run --locked
```

Run `cargo fmt --check`, `cargo test --locked` and `cargo clippy --locked --all-targets -- -D warnings`. Tests use simulated devices by default. Hardware tests require explicit setup and authorization.

To build a portable ZIP, run `.\scripts\Build-Portable.ps1`. Add `-Developer` only for a trusted development environment. Release outputs go into `dist/`. For a local setup, `VECTRA_TOOL_DIR` must be an absolute path to a clean, complete copy of the pinned Windows bundle.

## Project map

| Path | Purpose |
| --- | --- |
| `src/app.rs`, `src/app/` | Native UI, consent, device and transfer panels |
| `src/bridge.rs`, `src/process.rs`, `src/tool_integrity.rs`, `src/tool_install.rs` | Session lifecycle, child processes and tool verification |
| `src/input.rs`, `src/native.rs`, `src/video.rs` | Keyboard and mouse control, embedded video and frame samples |
| `src/ai.rs`, `src/mcp.rs`, `src/supervisor.rs` | Optional AI providers and the separate developer server |
| `tests/fixtures/`, `scripts/`, `docs/` | Simulated Android tools, release scripts and the static website |

## Contributing and licensing

Please include a repeatable test or a short verification procedure with changes. Keep device serials, pairing codes, API keys and real screenshots out of issues and pull requests. Read the [security policy](SECURITY.md) before reporting sensitive behavior.

VectraSCG is licensed under the [MIT License](LICENSE). [scrcpy](https://github.com/Genymobile/scrcpy), ADB and other dependencies retain their [respective licenses](THIRD-PARTY-NOTICES.md).

