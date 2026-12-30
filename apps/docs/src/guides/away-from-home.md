# Use Wrapper away from home

Leave a coding agent or any other program running at home or on a VPS, and
open its terminal on your phone over cellular data or another Wi-Fi network.
Setup takes one visit to the computer. After that, you open the viewer and
pick up the session.

You need:

- **A computer that stays on:** your [Mac, Linux](installation.md), or
  [Windows](windows.md) computer, or a Linux VPS. This is the **host**.
- **Your phone:** the [Wrapper viewer](mobile-viewer.md#availability) on an
  iPhone or iPad. A [second computer](remote-share.md) works too.
- **A private network between them:** this guide uses Tailscale. You don't
  open router ports or put the host on the public internet. If you can't
  install it, use a [temporary tunnel](#without-tailscale) instead.

## 1. Connect both devices with Tailscale

[Install Tailscale](https://tailscale.com/download) on the host and on the
phone, and sign in to the same account on both. On a Linux host or VPS:

```bash
curl -fsSL https://tailscale.com/install.sh | sh
sudo tailscale up
```

On Windows, run these commands **inside WSL**. Tailscale for Windows doesn't
[forward the connection into WSL](windows.md#network).

By default, a Tailscale sign-in expires after 180 days and the connection
stops. For a host you can't easily get to, open the
[Machines page](https://login.tailscale.com/admin/machines) and choose
**Disable key expiry** in that machine's menu.

## 2. Set up the host

Follow the part for your own computer or for a VPS.

### On your own computer

1. [Install Wrapper](installation.md), if you haven't yet:

   ```bash
   curl -fsSL https://wrapper.sh/install | bash
   ```

2. Stop the computer from sleeping. A sleeping computer can't be reached.
   - **Mac laptop:** keep it plugged in with the lid open. In System Settings,
     open **Battery**, then **Options**, and turn on **Prevent automatic
     sleeping on power adapter when the display is off**.
   - **Desktop Mac:** in System Settings, open **Energy** and turn on
     **Prevent automatic sleeping when the display is off**.
   - **Linux or Windows:** turn off automatic suspend or sleep in the power
     settings.
3. Open a new terminal in your project directory and start a shared shell:

   ```bash
   wrapper share
   ```

   Press Enter to decline the Cloudflare tunnel. Tailscale replaces it.
   If macOS asks whether `wrapper` can accept incoming connections, allow it.

Keep this terminal window open. Closing it ends the session.

### On a VPS

1. Connect over SSH as the user who owns the project. Install Wrapper and
   tmux. On Ubuntu or Debian:

   ```bash
   curl -fsSL https://wrapper.sh/install | bash
   sudo apt install tmux
   ```

2. Make Wrapper listen only on the server's Tailscale address, so its port
   isn't open to the internet. This also turns off the tunnel prompt:

   ```bash
   mkdir -p ~/.config/wrapper
   chmod 700 ~/.config/wrapper
   (umask 077; set -C; cat > ~/.config/wrapper/config.json) <<EOF
   { "remote": "off", "gateway": { "bind": "$(tailscale ip -4)" } }
   EOF
   ```

   If the file already exists, this command leaves it alone. Add the two
   settings to it [by hand](../configuration/environment.md#settings-file).
3. If the server uses the `ufw` firewall, allow connections from Tailscale:

   ```bash
   sudo ufw allow in on tailscale0
   ```

4. Open a new SSH connection. In your project directory, start tmux, which
   keeps the session running after you log out:

   ```bash
   tmux new -s work
   ```

5. Inside tmux, start a shared shell:

   ```bash
   wrapper share
   ```

Your project and [coding agent](ai-coding.md) must be installed on the
server too. See [Linux servers and SSH](linux-remote.md) for more about tmux
and the server's settings.

## 3. Pair the phone

1. Turn on Tailscale on the phone.
2. In the Wrapper viewer, scan the QR code in the host's terminal. If the
   shell started without a QR code, another device is already paired. Run
   `wrapper pair` in a second, private terminal.
3. Check that the code on the phone matches the one in the terminal, then
   confirm.
4. Open the session on the phone and type `pwd`. The phone and the host both
   show your project directory.

On a VPS, press `Ctrl+b`, release, then press `d` to leave tmux. You can now
log out of SSH.

## 4. Test it before you leave

1. Run `wrapper gateway status` in a second terminal on the host. Look for an
   address that starts with `ws://100.`, which is the Tailscale address.
2. Turn off Wi-Fi on the phone and keep Tailscale on.
3. Close the session in the viewer and open it again.

If the same terminal appears, you're ready to go. Start your work in it, for
example `claude`, `codex`, or a build.

## When you're out

Check that Tailscale is on, open the viewer, and choose the computer. You
don't need a new QR code. Closing the viewer leaves the program running.
With [notifications](ai-coding.md#get-a-notification-on-your-phone) on, the
phone tells you when an agent waits. Without them, check back when you expect
a prompt.

On a train or in a basement the connection may drop. The viewer reconnects by
itself. With v0.5.0 on the host and version 0.3.0 of the app, it also skips
what it can't show in time, so
[a slow network doesn't leave it behind](../reference/transports.md#slow-and-unreliable-networks).

**Don't type `exit` in the shared shell.** That ends the session, and you
can't start another one from the viewer. To run something else, quit the
program and use the same shell.

After the host restarts, start `wrapper share` again. The phone stays paired.
On a VPS you can do this over SSH, even from the phone with an SSH app.

## Without Tailscale

A Cloudflare quick tunnel needs no account and nothing extra on the phone.
Its address changes when the tunnel restarts, and then the phone can't
reconnect until you're back at the host. Use it for a short trip.

Follow the steps above, with these changes:

1. Skip Tailscale. On a VPS, use `127.0.0.1` in place of
   `$(tailscale ip -4)` and leave out `"remote": "off"`.
2. Before `wrapper share`, turn on the tunnel and confirm the prompt:

   ```bash
   wrapper remote on
   ```

3. After you run `wrapper share`, run `wrapper remote status` in a second
   terminal until it shows `Tunnel: connected` and a `wss://` address. The QR
   code on screen can be older than that address. Press `Ctrl+C` in the first
   terminal, run `wrapper share` again, and scan the new code. If
   `wrapper share` stopped with `no usable address yet`, run it again too.
4. Test it with Wi-Fi off, as in [step 4](#4-test-it-before-you-leave).

Cloudflare sees connection details such as IP addresses and timing, but not
the terminal. See [Networks and tunnels](../reference/transports.md#cloudflare-quick-tunnel).

## If the phone can't connect

- **Works on Wi-Fi only:** Tailscale is off on the phone, or another VPN
  replaced it. iOS runs one VPN at a time.
- **Stopped working after a while:** the host is asleep, restarted, or signed
  out of Tailscale. The Machines page shows whether it's connected.
- **`gateway did not start` on a VPS:** Tailscale wasn't running, so its
  address didn't exist yet. Run `sudo tailscale up`, then press `Ctrl+\`,
  release both keys, and press `s` in the Wrapper session.
- **The computer has no sessions:** the shared shell ended. Start
  `wrapper share` again on the host.

If you lose the phone, [revoke it](devices.md#revoke-a-device) on the host.
For anything else, see [Troubleshooting](../troubleshooting.md#a-device-cannot-connect).
