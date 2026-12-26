# Security policy

Use the latest stable [release](https://github.com/cjoaovictor955/VectraSCG/releases). The supported desktop target is Windows x64. Only connect a device you own or are explicitly authorized to manage.

## Report a security concern

Use [GitHub's private reporting form](https://github.com/cjoaovictor955/VectraSCG/security/advisories/new) when available. If the form is unavailable, open an issue requesting a private contact channel without describing the sensitive details. Include the affected version, expected behavior and impact in the private report. Redact credentials, device identifiers, network addresses and personal data. Never attach real keys, phone captures, malware or working exploits.

## Trust boundaries

- Download the portable app from this repository's Releases. Check SHA-256, keep Windows protections enabled and use a fresh folder. Checksums detect differences. A compromised release account could replace both files. The Windows package has no publisher signature.
- On Windows the app checks the files of the official scrcpy 5.0.1 bundle against its embedded manifest during discovery and before mirroring. These checks cannot protect a computer already controlled by another process, or prevent every change after verification. Keep the installation directory private.
- Use a private network for wireless debugging. Never expose ADB to the public internet. Review Android's paired computers and revoke obsolete authorizations. Prefer USB when possible.
- A developer MCP connection grants workspace capabilities, including code execution through Cargo. Only configure it in clients and projects you trust. The client name is informational. The public ZIP does not include the developer server.
- The AI integration is optional. Use a trusted endpoint and review each proposed action. Data already sent cannot be recalled. Clear credentials before sharing your session.
- The website serves static pages. It has no app sign-in, API key input, analytics scripts or server-side forms. Hosting and release downloads use GitHub infrastructure. Availability and rate limiting depend on the provider.

## Maintainer checklist

Protect the publishing account with phishing-resistant MFA and recovery options. Review changes to the lockfile, build scripts, tool manifest and website links. Keep releases separate from developer builds. Never publish local logs, backups, machine-specific configuration or the private validation journal. If an artifact is suspect, stop distributing it, preserve evidence privately and publish a replacement under a new version after review.
