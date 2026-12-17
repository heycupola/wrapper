+++
title = "Support"
description = "Get help with Wrapper, report a bug on GitHub, or contact the maintainers privately."
+++

Start with the [documentation](https://docs.wrapper.sh/) or
[troubleshooting guide](https://docs.wrapper.sh/troubleshooting.html).
For other questions, email [support@wrapper.sh](mailto:support@wrapper.sh).

## Connection help

- Run `wrapper gateway status` on the host to see its addresses and connected devices.
- Run `wrapper devices` to see which devices are paired.
- Check that both devices can reach each other over the
  [connection path](https://docs.wrapper.sh/reference/transports.html) you chose.
- The [iOS viewer](https://docs.wrapper.sh/guides/mobile-viewer.html) is in
  private development. You can [pair a second computer](https://docs.wrapper.sh/guides/remote-share.html#pair-another-computer) today.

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

- Press `Ctrl+\` then `u` in the host terminal to unshare a session.
- Run `wrapper devices revoke <id>` to disconnect and remove a device.
- Run `wrapper gateway stop` to drop all remote connections. The next share
  starts the gateway again. Revoke unwanted devices separately.
- Exit the shell on the host to end the session.
