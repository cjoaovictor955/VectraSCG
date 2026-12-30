# VectraSCG 0.16.0 for Windows x64

[Download the Windows x64 ZIP](https://github.com/cjoaovictor955/VectraSCG/releases/download/v0.16.0/VectraSCG-0.16.0-windows-x64.zip) · [SHA-256 file](https://github.com/cjoaovictor955/VectraSCG/releases/download/v0.16.0/VectraSCG-0.16.0-windows-x64.zip.sha256) · [Português](https://cjoaovictor955.github.io/VectraSCG/pt.html) · [Español](https://cjoaovictor955.github.io/VectraSCG/es.html)

## What's new since the last public release

- Use the directional pad, editing keys and compact media controls. Prepare a tap, hold or swipe on a coordinate grid. Check the target next to the mirror before sending. The grid requires a control session in SDK mode and compatible Android and video dimensions.
- Video edges now follow Windows scaling more closely. Hidden video stops periodic frame tracking. New navigation and high-motion profiles, seven sizes, eleven FPS limits and a video budget estimator give finer control over streaming.
- Save favorite launcher activities for the session, search by multiple terms and navigate quick search results with Page Up and Page Down. Transfer batches show average confirmed upload throughput.
- Wireless setup warns about differing hosts and lets you edit a port or forget a recent address independently. The AI panel offers editable prompt starters and faster browsing of large model lists.
- The developer MCP adds the gestures preview, reports natural display dimensions on request and keeps rejected-build diagnostics across worker restarts.

## Included changes from 0.15

- Secondary text and card outlines have more contrast. Keyboard focus is visible on navigation items and custom action buttons.
- The separate developer MCP keeps its stdio connection while updating the supervisor and backend from a trusted local release build. Reconnect sessions started before 0.15 once to load the bridge. Future compatible builds take over when idle. The MCP panel shows the active supervisor version and update count.
- The bridge checks the protocol and catalog before retiring the previous supervisor. A rejected build leaves the working supervisor available. A closed preview stays closed. Interrupted operations are never replayed.

## Install or update

1. Download `VectraSCG-0.16.0-windows-x64.zip`. The automatic GitHub source archives are for developers.
2. Run `Get-FileHash -Algorithm SHA256 .\VectraSCG-0.16.0-windows-x64.zip` in PowerShell. Compare all 64 characters with the checksum. Stop if they differ. This build is unsigned.
3. End any active session and close the previous app. Extract the full ZIP into a new folder, keep `tools` beside `VectraSCG.exe` and launch it as a standard user.

The portable app includes scrcpy 5.0.1 and ADB. The interface is in Brazilian Portuguese. The developer MCP executable is available only through a separate local build.

Use only authorized devices. Android sessions still require manual approval. No physical Android device was used to certify this build.
