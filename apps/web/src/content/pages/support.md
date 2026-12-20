---
title: "Support"
description: "Get help with Wrapper, report a bug on GitHub, or contact the maintainers privately."
---

Start with the [documentation](https://docs.wrapper.sh/) or
[troubleshooting guide](https://docs.wrapper.sh/troubleshooting.html).
If your CLI asks you to sign in, see [Wrapper Classic](/classic/) for
the original release and migration instructions.
For other questions, email [support@wrapper.sh](mailto:support@wrapper.sh).

## Connection help

- Run `wrapper gateway status` on the host to see its addresses and connected devices.
- Run `wrapper devices` to see which devices are paired.
- Check that both devices can reach each other over the
  [connection path](https://docs.wrapper.sh/reference/transports.html) you chose.
- On Windows, check [WSL 2 networking](https://docs.wrapper.sh/guides/windows.html#network).
  The phone cannot reach a WSL address behind the default NAT.

## Phone and tablet

[Open TestFlight](https://testflight.apple.com/join/EcExtPqx) on iPhone or
iPad. QR pairing needs viewer **0.2.0 or later**. If the build asks you to
sign in, it is the older beta and cannot pair with the local-first CLI.
[Request Android access](mailto:support@wrapper.sh?subject=Wrapper%20for%20Android%20early%20access)
by email. Include your Android version, never a pairing link.

See the [pairing guide](https://docs.wrapper.sh/guides/mobile-viewer.html)
or [pair a second computer](https://docs.wrapper.sh/guides/remote-share.html#pair-another-computer)
using the CLI.

## Report a bug

Search [GitHub Issues](https://github.com/heycupola/wrapper/issues) first.
If you open a new issue, include `wrapper --version`, your operating system,
the connection path and the smallest steps that reproduce the problem with test data.

Issues are public. **Never include pairing codes or links, QR codes, terminal
content, device credentials, environment files or raw logs.**

## Security reporting {#security}

Contact [can@wrapper.sh](mailto:can@wrapper.sh) or use the
[private GitHub advisory form](https://github.com/heycupola/wrapper/security/advisories/new).
Do not open a public issue or pull request. Include the affected versions,
impact and a safe way to reproduce the problem. Do not access anyone else's
terminal or keep their data. We will acknowledge valid reports as soon as
practical and coordinate disclosure when a fix is available.

## Cut off access

- Press Control and backslash (`\`), release both, then press `u` on the
  computer to stop sharing the current session.
- Run `wrapper devices revoke <id>` to disconnect and remove a device.
- Run `wrapper gateway stop` to drop all remote connections. The next share
  starts the gateway again. Revoke unwanted devices separately.
- Exit the shell on the host to end the session.

## Credits

[Git Logo by Jason Long](https://git-scm.com/community/logos)
([CC BY 3.0](https://creativecommons.org/licenses/by/3.0/)).
[Cargo illustration](https://github.com/rust-lang/cargo/blob/1861bcf4b3c6984593cb1405398abe7bb6b96efa/doc/book/src/images/Cargo-Logo-Small.png)
by the Cargo contributors ([MIT notice](/cargo-license.txt)).
Tux by Larry Ewing, created with GIMP.

The Android robot is reproduced or modified from work created and shared by
Google and used according to terms described in the
[Creative Commons 3.0 Attribution License](https://creativecommons.org/licenses/by/3.0/).
Third-party names and marks identify the tools and platforms shown.
They do not imply endorsement.
