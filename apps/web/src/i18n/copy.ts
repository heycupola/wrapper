import { site, viewerCost } from "../site";
import { localeIds, type LocaleId } from "./locales";
import { translations } from "./translations";

export type Copy = {
  description: string;
  headline: string;
  title: [string, string];
  lead: string;
  nav: {
    skip: string;
    how: string;
    install: string;
    app: string;
    docs: string;
    home: string;
    github: string;
    star: string;
    stars: string;
    faq: string;
    guides: string;
    classic: string;
    support: string;
    license: string;
    privacy: string;
    terms: string;
    language: string;
    markdownLead: string;
    markdownView: string;
    viewPerson: string;
    viewPersonTitle: string;
    viewMarkdown: string;
    viewMarkdownTitle: string;
  };
  connectTitle: string;
  connectLead: string;
  paths: { device: string; title: string; text: string; link: string }[];
  accessTitle: string;
  accessText: [string, string];
  pairingGuide: string;
  aiGuide: string;
  shortcuts: [string, string, string];
  keyboardLink: string;
  viewerTitle: string;
  viewerText: [string, string];
  storeName: string;
  storeDetail: string;
  viewerNote: string;
  questionsTitle: string;
  supportLink: string;
  questions: { title: string; answer: string; link?: string }[];
  install: {
    label: string;
    legend: string;
    ways: string;
    agent: string;
    terminal: string;
    prompt: string;
    promptNote: string;
    promptGuide: string;
    copyPrompt: string;
    script: string;
    powershell: string;
    wslOnly: string;
    source: string;
    fromCheckout: string;
    setupWsl: string;
    homebrew: string;
    brewGuide: string;
    package: string;
    packageLegend: string;
    binary: string;
    archLegend: string;
    packages: string;
    binaries: string;
    guide: string;
    wslGuide: string;
    unsigned: string;
    buildToday: string;
    copy: string;
    aptGuide: string;
    dnfGuide: string;
    brewLinux: string;
    downloadPackage: string;
    downloadBinary: string;
  };
  demo: {
    figure: string;
    terminals: string;
    localNetwork: string;
    noSessions: string;
    shareToSee: string;
    viewOnly: string;
    space: string;
    returnKey: string;
    transcript: string;
    examples: string;
    play: string;
    pause: string;
    again: string;
    showOutcome: string;
    showPrompt: string;
    previous: string;
    next: string;
    back: string;
    captions: [string, string, string];
    practice: string;
    practiceTitle: string;
    reset: string;
    keyHelp: string;
    board: string;
    then: string;
    privateTitle: string;
    watchTitle: string;
    typeTitle: string;
    viewOnlyTitle: string;
    stoppedTitle: string;
    stopped: string;
    dirPrivate: string;
    dirPrivateTouch: string;
    dirWatch: string;
    dirWatchTouch: string;
    dirType: string;
    already: string;
    notYet: string;
    releaseShare: string;
    tapShare: string;
    releaseChoice: string;
    tapChoice: string;
    allowTyping: string;
    returnView: string;
    slash: string;
    ctrlHeld: string;
    canceled: string;
    startChord: string;
    copied: string;
    selected: string;
    keyboard: string;
    computers: { mac: string; win: string; linux: string };
  };
  notFoundTitle: string;
  notFound: string;
  backHome: string;
  markdownInstall: string;
  markdownQuestions: string;
  markdownMore: string;
  markdownDocs: string;
  markdownSource: string;
};

const storeDetail = site.appStore
  ? `App Store · ${site.viewerPrice} · iOS 18+`
  : "TestFlight beta · free · iOS 18+";

export const en: Copy = {
  description:
    "Run Claude Code, Codex or any terminal session on your Mac, Linux box, VPS or Windows (WSL 2). Rejoin it live from your phone or another computer. No Wrapper account.",
  headline: "Wrapper — Claude Code, Codex and any terminal from your phone",
  title: ["Start here.", "Pick up anywhere."],
  lead: "Run Claude Code, Codex or any terminal command on your Mac, Linux box or VPS. Rejoin the same live session from another laptop or your phone. No Wrapper account in between.",
  nav: {
    skip: "Skip to content",
    how: "How it works",
    install: "Install",
    app: "App",
    docs: "Docs",
    home: "Wrapper home",
    github: "Wrapper on GitHub, {n} {stars}",
    star: "star",
    stars: "stars",
    faq: "FAQ",
    guides: "Guides",
    classic: "Classic",
    support: "Support",
    license: "License",
    privacy: "Privacy",
    terms: "Terms",
    language: "Language",
    markdownLead: "This page as language models read it:",
    markdownView: "This page as Markdown",
    viewPerson: "View this page as a person",
    viewPersonTitle: "View as a person",
    viewMarkdown: "View this page as Markdown",
    viewMarkdownTitle: "View as Markdown, the way language models read it",
  },
  connectTitle: "One session. Three ways back in.",
  connectLead:
    "The session keeps running where you started it. Each device pairs once with a code you confirm, and the terminal traffic is end-to-end encrypted.",
  paths: [
    {
      device: "Another laptop",
      title: "Rejoin from any computer.",
      text: "Pair it once with a private link. Attach from its terminal, detach when you’re done, and the session keeps running.",
      link: "Pair another computer",
    },
    {
      device: "A server or VPS",
      title: "Let agents run while your laptop sleeps.",
      text: "Install Wrapper on a Linux host and share over SSH. Reach it through Tailscale, your own VPN or a quick tunnel.",
      link: "Always-on Linux host",
    },
    {
      device: "Your phone",
      title: "Answer prompts away from your desk.",
      text: "Scan the QR code in the iOS viewer. Watch the run, approve the edit and type when you need to.",
      link: "Get the viewer app",
    },
  ],
  accessTitle: "Share a terminal.",
  accessText: [
    "Run `wrapper share` on your computer or server. Scan the QR code in the [viewer app](#viewer), or paste the link on another computer, then confirm the matching code.",
    "Your own devices can type right away. For a guest, use `wrapper pair --view-only`. You decide when they can type.",
  ],
  pairingGuide: "Pairing guide",
  aiGuide: "AI coding guide",
  shortcuts: ["Share session", "Allow typing", "Stop sharing"],
  keyboardLink: "Keyboard shortcuts",
  viewerTitle: "The viewer app.",
  viewerText: [
    "A native viewer for iPhone and iPad. Pair with a QR code, then follow long runs, approve edits and type from your phone.",
    `The CLI on your computer stays free. The viewer ${viewerCost} No Wrapper account.`,
  ],
  storeName: "iPhone and iPad",
  storeDetail,
  viewerNote: `The viewer opens sessions on computers you pair. Nothing runs on the phone itself.${
    site.appStore || site.testflightPairing ? "" : " QR pairing needs viewer 0.2.0 or later."
  }`,
  questionsTitle: "Questions?",
  supportLink: "Get support",
  questions: [
    {
      title: "Which tools can I use?",
      answer:
        "Anything you can run in your terminal. Follow an AI coding agent, edit a file in Vim or check a build. Wrapper shares the terminal itself, so there’s no plugin or supported-tools list.",
      link: "Use an agent remotely",
    },
    {
      title: "How is Wrapper different from Claude Code Remote Control?",
      answer:
        "Remote Control is part of Claude Code and goes through Anthropic’s servers. Wrapper shares the terminal itself, so one app follows Claude Code, Codex, a shell or a build. Your devices connect to your own computer, with no Wrapper account.",
      link: "Compare the options",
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
      link: "Use an always-on host",
    },
    {
      title: "What happens if I close the viewer?",
      answer:
        "Your command keeps running on your computer. Reopen the viewer to reconnect. If you exit the shell on the computer, the session ends.",
    },
    {
      title: "What does Wrapper cost?",
      answer: `The CLI is free for personal and unmodified internal use, including at work. You can’t sell Wrapper, charge for access or use a modified version commercially without permission. The iOS viewer is a separate app. It ${viewerCost}`,
    },
  ],
  install: {
    label: "Install the Wrapper CLI",
    legend: "Choose the computer that runs your sessions",
    ways: "Choose how to install",
    agent: "Agent",
    terminal: "Terminal",
    prompt: "Install Wrapper on this computer. Instructions: {url}",
    promptNote: "Paste this into Claude Code, Codex or another coding agent on the computer that runs your sessions.",
    promptGuide: "What the agent reads ↗",
    copyPrompt: "Copy the prompt for your agent",
    script: "Script",
    powershell: "PowerShell",
    wslOnly: "WSL 2 only",
    source: "Source",
    fromCheckout: "From checkout",
    setupWsl: "Set up WSL 2",
    homebrew: "Homebrew",
    brewGuide: "Brew guide ↗",
    package: "Package",
    packageLegend: "Linux package manager",
    binary: "Binary",
    archLegend: "Architecture for both Linux package and binary",
    packages: "Packages",
    binaries: "Binaries",
    guide: "Install guide ↗",
    wslGuide: "Install in WSL 2 ↗",
    unsigned: "Unsigned preview",
    buildToday: "Free CLI · Rust 1.89+ to build today",
    copy: "Copy {label} command",
    aptGuide: "APT guide ↗",
    dnfGuide: "DNF guide ↗",
    brewLinux: "Homebrew on Linux",
    downloadPackage: "Download {title} package for {arch} (.{ext})",
    downloadBinary: "Download Wrapper for Linux {arch} (.tar.gz)",
  },
  demo: {
    figure: "Simulated terminal on a computer and a paired phone",
    terminals: "Terminals",
    localNetwork: "Local network",
    noSessions: "No shared sessions",
    shareToSee: "Share a terminal from your computer to see it here.",
    viewOnly: "View only",
    space: "space",
    returnKey: "return",
    transcript: "Claude Code asks to edit checkout.ts. The same prompt appears on the phone.",
    examples: "Terminal examples",
    play: "Play examples",
    pause: "Pause examples",
    again: "Replay example",
    showOutcome: "Show outcome",
    showPrompt: "Show prompt",
    previous: "Previous example",
    next: "Next example",
    back: "Back to examples",
    captions: [
      "Approve a checkout fix in Claude Code",
      "Tell Codex which fields to export",
      "Watch a deploy on the way home",
    ],
    practice: "Practice in-session shortcuts",
    practiceTitle: "Practice guest shortcuts",
    reset: "Reset",
    keyHelp:
      "Tap the keys in order, or use your keyboard. Use the left and right arrows to move between keys. Escape cancels.",
    board: "Practice Wrapper shortcuts",
    then: "then",
    privateTitle: "This session is private.",
    watchTitle: "Your guest can watch.",
    typeTitle: "Your guest can type.",
    viewOnlyTitle: "Back to view only.",
    stoppedTitle: "Sharing stopped.",
    stopped: "Your guest is disconnected. The terminal keeps running on your computer.",
    dirPrivate: "Hold Ctrl and press \\ (backslash). Release both keys, then press S to share with a guest.",
    dirPrivateTouch: "Tap Ctrl, then \\ (backslash), then S to share with a guest.",
    dirWatch: "Press Ctrl + \\, release both keys, then press W to let your guest type.",
    dirWatchTouch: "Tap Ctrl, then \\ and then W to let your guest type.",
    dirType: "Use Ctrl + \\ then W for view only, or Ctrl + \\ then U to stop sharing.",
    already: "Already shared. Press Ctrl + \\ then U to disconnect your guest.",
    notYet: "Nothing is shared yet. Start with Ctrl + \\ then S.",
    releaseShare: "Release both keys. Press S to share with your guest.",
    tapShare: "Now tap S to share with your guest.",
    releaseChoice: "Release both keys. Press W to {action}, or U to stop sharing.",
    tapChoice: "Now tap W to {action}, or U to stop sharing.",
    allowTyping: "allow typing",
    returnView: "return to view only",
    slash: "That’s a forward slash (/). Press Ctrl with backslash (\\), then release both.",
    ctrlHeld: "Ctrl is held. Press the backslash key (\\) next.",
    canceled: "Shortcut canceled. Press Ctrl + \\ to try again.",
    startChord: "Start with Ctrl + \\ (backslash). Release both keys before pressing the letter.",
    copied: "Copied",
    selected: "Selected · {keys} to copy",
    keyboard: " · {name} keyboard",
    computers: { mac: "MacBook Pro", win: "Windows · WSL 2", linux: "Linux laptop" },
  },
  notFoundTitle: "Page not found",
  notFound: "Page not found.",
  backHome: "Back to Wrapper",
  markdownInstall: "Install",
  markdownQuestions: "Questions",
  markdownMore: "More",
  markdownDocs: "Documentation",
  markdownSource: "Source on GitHub",
};

export function copy(locale: LocaleId = "en"): Copy {
  if (locale === "en") return en;
  const translated = translations[locale];
  if (!translated) throw new Error(`missing copy for ${locale}`);
  return translated;
}

export function readyLocales(): LocaleId[] {
  return localeIds.filter((id) => id === "en" || id in translations);
}

export function fill(template: string, values: Record<string, string>) {
  return template.replace(/\{(\w+)\}/g, (_, key: string) => values[key] ?? "");
}
