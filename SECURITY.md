# Security policy

Wrapper gives access to live terminal sessions. Please report vulnerabilities
privately so they can be fixed before they are public.

## Report a vulnerability

Do not open a public issue or pull request. Instead:

- email [can@wrapper.sh](mailto:can@wrapper.sh), or
- open a
  [private security advisory](https://github.com/heycupola/wrapper/security/advisories/new)
  on GitHub.

Include:

- the Wrapper version (`wrapper --version`) and your operating system;
- what an attacker can do, and what they need first;
- steps to reproduce with test data;
- logs with tokens, pairing codes, pairing links, and terminal content removed;
- a safe proof of concept, if you have one.

Test only against sessions and devices you own. We will acknowledge valid
reports as soon as we can and agree on a disclosure date with you.

## In scope

- the `wrapper` CLI, session host, and gateway in this repository;
- the gateway protocol in
  [`packages/protocol/GATEWAY.md`](./packages/protocol/GATEWAY.md);
- the Bash and PowerShell installers and published release artifacts.

The iOS viewer is developed in a separate private repository.
Report issues with it through the same private channels.

## Security model

- A session is reachable only by your own user account, on `127.0.0.1` with a
  per-session token, until you share it.
- The gateway listens on the network only while a session is shared, a pairing
  window is open, or a device is connected, and it exposes shared sessions only.
- Device traffic is encrypted end to end with
  `Noise_NK_25519_ChaChaPoly_SHA256`. The network path, including an optional
  Cloudflare quick tunnel, sees ciphertext and connection metadata only.
- Pairing codes last 5 minutes and work once. The gateway stores only a SHA-256
  hash of each device token.
- A paired owner device can type in every shared session. A view-only device can
  type only while guest typing is on.
- An owner device can answer an agent's question by its number. The session host
  types the answer only while that same question is on the screen.
- Programs running as your operating-system user, and root, are inside the
  trust boundary.
- There are no accounts and no servers run by the maintainers, so there is no
  hosted user data to leak.

Details: [Security and privacy](https://docs.wrapper.sh/configuration/security.html).
