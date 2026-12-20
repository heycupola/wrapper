import { docs, site } from "./site";

const android =
  site.androidStore || "mailto:support@wrapper.sh?subject=Wrapper%20for%20Android%20%E2%80%94%20early%20access";

/**
 * The landing page's copy, shared by `pages/index.astro` and its Markdown
 * twin at `/index.md`. Running text may use `code` and [links](href);
 * `inline` turns those into HTML for the page.
 */
export const home = {
  title: ["Start here.", "Pick up anywhere."],
  lead: "Run Claude Code, Codex or any terminal command on your Mac, Linux box or VPS. Rejoin the same live session from another laptop or your phone. No Wrapper account in between.",
  connect: {
    title: "One session. Three ways back in.",
    lead: "The session keeps running where you started it. Each device pairs once with a code you confirm, and the terminal traffic is end-to-end encrypted.",
    paths: [
      {
        device: "Another laptop",
        title: "Rejoin from any computer.",
        text: "Pair it once with a private link. Attach from its terminal, detach when you’re done, and the session keeps running.",
        commands: ["wrapper remote add - --name work", "wrapper attach --remote work"],
        href: `${docs}/guides/remote-share.html#pair-another-computer`,
        link: "Pair another computer",
      },
      {
        device: "A server or VPS",
        title: "Let agents run while your laptop sleeps.",
        text: "Install Wrapper on a Linux host and share over SSH. Reach it through Tailscale, your own VPN or a quick tunnel.",
        commands: ["ssh devbox", "wrapper share -- claude"],
        href: `${docs}/guides/linux-remote.html`,
        link: "Always-on Linux host",
      },
      {
        device: "Your phone",
        title: "Answer prompts away from your desk.",
        text: "Scan the QR code in the iOS or Android viewer. Watch the run, approve the edit and type when you need to.",
        commands: ["wrapper pair", "wrapper share -- codex"],
        href: "#viewer",
        link: "Get a viewer app",
      },
    ],
  },
  access: {
    title: "Share a terminal.",
    text: [
      "Run `wrapper share` on your computer or server. Scan the QR code in a [viewer app](#viewer), or paste the link on another computer, then confirm the matching code.",
      "Your own devices can type right away. For a guest, use `wrapper pair --view-only`. You decide when they can type.",
    ],
    guides: [
      { label: "Pairing guide", href: `${docs}/guides/mobile-viewer.html` },
      { label: "AI coding guide", href: `${docs}/guides/ai-coding.html` },
    ],
    /** In-session shortcuts: Ctrl + \, release both, then the key. */
    shortcuts: [
      ["s", "Share session"],
      ["w", "Allow typing"],
      ["u", "Stop sharing"],
    ],
  },
  viewers: {
    title: "The viewer apps.",
    text: [
      "Native viewers for iPhone and Android. Pair with a QR code, then follow long runs, approve edits and type from your phone.",
      "The CLI on your computer stays free. The viewers are a one-time purchase in the App Store and Google Play. No subscription and no Wrapper account.",
    ],
    guide: { label: "Pairing guide", href: `${docs}/guides/mobile-viewer.html` },
    stores: [
      { os: "apple", name: "iPhone", detail: "TestFlight beta · free · iOS 18+", href: site.testflight },
      {
        os: "android",
        name: "Android",
        detail: site.androidStore ? "Google Play · Android 9+" : "Request early access · Android 9+",
        href: android,
      },
    ],
    note: `The viewers open sessions on computers you pair. Nothing runs on the phone itself.${
      site.testflightPairing ? "" : " QR pairing needs viewer 0.2.0 or later."
    }`,
  },
  questions: { title: "Questions?", support: { label: "Get support", href: "/support/" } },
} as const;

const escape = (text: string) => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

/** HTML for running text that uses `code` and [links](href). */
export const inline = (text: string) =>
  escape(text)
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, label, href) => `<a href="${href.replaceAll('"', "&quot;")}">${label}</a>`);
