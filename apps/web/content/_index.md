+++
title = "Your terminal, on your phone."

[[extra.questions]]
title = "Is the iPhone app available?"
answer = "The native iPhone and iPad viewer is in private development. It’s not on the App Store yet. Today you can pair two computers using the CLI."

[[extra.questions]]
title = "Do I need an account or a subscription?"
answer = "No. The CLI is free and MIT licensed. Pair devices directly with your computer. There’s no Wrapper sign-in, trial or subscription."

[[extra.questions]]
title = "Can I connect away from home?"
answer = "Use a private network such as Tailscale, a configured host, or opt in to a temporary Cloudflare tunnel. Its address can change and availability isn’t guaranteed."

[[extra.questions]]
title = "Who can see my terminal?"
answer = "Only devices you pair can open shared sessions. Noise encrypts terminal content between devices. A tunnel provider can still see connection metadata, including IP addresses and timing."

[[extra.questions]]
title = "Can someone else type?"
answer = "An owner can type in every shared session. For watch-only access, use wrapper pair --view-only. You can allow typing for a session with Ctrl+\\ then w."

[[extra.questions]]
title = "What happens if I close the laptop?"
answer = "Your machine runs the shell. It needs to stay awake and reachable. Leaving the viewer keeps the session going; exiting the host terminal ends it."
+++
