<!-- title: Share a terminal view-only and manage devices -->
<!-- description: Let someone watch your terminal without typing, choose owners and guests, and revoke a paired phone or computer. -->

# Devices and guests

Every paired device can open **all the sessions you share** on this host,
including sessions you share later. Pairing doesn't grant access to
unshared sessions.

## Choose a role

- **Owner** — `wrapper pair` lets your device type in every shared session.
- **Viewer** — `wrapper pair --view-only` lets a guest watch. They can type
  only in sessions where you [enable guest typing](#allow-typing-for-one-session).

The first pairing offered by `wrapper share` creates an owner. Reserve
that role for your own devices. Anyone who can type at a shell prompt can
run commands as you.

## Let someone watch

To show a teammate a test run, start a fresh session so they don't see
earlier terminal output.

1. On the host, run `wrapper status`. In each session you don't want the
   guest to see, press `Ctrl+\`, release both keys, then press `u`. Leave
   those sessions unshared until you revoke the guest.
2. In a **private terminal** on the host, create the guest invitation:

   ```bash
   wrapper pair --view-only
   ```

3. Have the guest [scan the QR code](mobile-viewer.md#how-the-viewer-connects)
   or [enter the private link on another computer](remote-share.md#pair-another-computer).
   Wait for `Paired` on the host. Run `wrapper devices` and check the
   device name and `viewer` role.
4. Start `wrapper share` in the project directory. Run your tests in that
   shell. The guest can now open it. To share an existing Wrapper session,
   press `Ctrl+\` then `s` in its original terminal instead.

> [!IMPORTANT]
> The invitation expires after five minutes or one use. **The pairing lasts
> until you revoke it.** Remove the guest device when the visit is over.

If you see the wrong name or role, [revoke that device](#revoke-a-device)
before sharing. If the link is still unused, cancel with `Ctrl+C` in the
pairing terminal. Opening a new pairing window also cancels the previous one.

## Allow typing for one session

In the original host terminal of a shared session, press `Ctrl+\` then `w`.
All view-only devices can now type in **that session**. Repeat to turn guest
typing off. Check `wrapper status` on the host for `shared · guest typing`.

This switch never limits owners. It also doesn't isolate the guest's
keystrokes from yours. Take turns at the prompt.

`wrapper share --writable` enables guest typing each time you share that
session, even after unsharing. For a temporary handoff, start without
`--writable` and use the shortcut.

## Revoke a device

On the host, list the pairings, including offline devices:

```bash
wrapper devices
```

Match the name, role, and last-seen time. Copy the `dev_…` ID from the first
column, then run `wrapper devices revoke <device-id>` with that ID. Confirm
the prompt. The host disconnects that device and rejects its saved credential.
Run `wrapper devices` again to check that the entry is gone.

Revocation works even with the gateway stopped. To change a device's role,
revoke it first, then pair it again with the desired role. Giving a computer
a new local nickname does not remove its old access.

## Detach, unshare, or revoke

| Goal | Action |
| --- | --- |
| Leave one attached terminal | `Ctrl+\` then `d` there. Other viewers stay connected. |
| Keep working locally | `Ctrl+\` then `u` on the host. The session and pairings remain. |
| Remove one device | `wrapper devices revoke <device-id>`. Other devices keep their access. |
| Disconnect all remote devices now | `wrapper gateway stop`. Local work, pairings, and share flags remain. |
| End a session for everyone | Exit its shell or finish its command. Other sessions keep running. |

Sharing or pairing starts the gateway again. Previously shared sessions
become reachable again unless you unshared them. For a lost device,
**revoke it** even if you stopped the gateway or turned off the
[optional tunnel](../reference/transports.md#cloudflare-quick-tunnel).
