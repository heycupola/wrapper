/** The FAQ section and its FAQPage structured data share this list. */
export const questions = [
  {
    title: "Which tools can I use?",
    answer:
      "Anything you can run in your terminal. Follow an AI coding agent, edit a file in Vim or check a build. Wrapper shares the terminal itself, so there’s no plugin or supported-tools list.",
    guide: "ai-coding",
    link: "Use an agent remotely",
  },
  {
    title: "Do I need a Wrapper account?",
    answer:
      "No. With the local-first CLI, you pair directly with your computer using a single-use QR code or link. There’s no Wrapper server between you and your shell.",
  },
  {
    title: "Who can see my terminal?",
    answer:
      "Every paired device can open every session you share. Other sessions stay private. Wrapper encrypts terminal traffic end to end, even through a tunnel. Your coding agent still uses its own provider and privacy settings.",
  },
  {
    title: "Can I let someone watch without typing?",
    answer:
      "Yes. Run wrapper pair --view-only on your computer. To let a guest type in one shared session, press Ctrl and backslash together, release both, then press W. Repeat to turn typing off.",
  },
  {
    title: "Can I connect away from home?",
    answer:
      "Yes, if your computer is awake and reachable. For long runs, host sessions on an always-on Linux server or VPS instead. Use a private network like Tailscale, a configured host or an optional Cloudflare quick tunnel. Tunnel addresses are temporary.",
    guide: "linux-remote",
    link: "Use an always-on host",
  },
  {
    title: "What happens if I close the viewer?",
    answer:
      "Your command keeps running on your computer. Reopen the viewer to reconnect. If you exit the shell on the computer, the session ends.",
  },
  {
    title: "What does Wrapper cost?",
    answer:
      "The CLI is free for personal and unmodified internal use, including at work. You can’t sell Wrapper, charge for access or use a modified version commercially without permission. The iOS and Android viewers are separate apps, sold as a one-time purchase with no subscription. The TestFlight beta is free.",
  },
];
