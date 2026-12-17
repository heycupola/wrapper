export type FaqItem = {
  id: string;
  question: string;
  /** Plain text. Blank lines split paragraphs; backticks mark inline code. */
  answer: string;
  link?: { href: string; label: string; external?: boolean };
};

/**
 * The landing FAQ, also emitted as FAQPage JSON-LD. Short answers; the docs
 * carry the long form. Keep each answer to two lines at 560px (about 180
 * characters) so any item can be open without the scene overflowing on a
 * 720px-tall viewport.
 */
export const FAQ_ITEMS: readonly FaqItem[] = [
  {
    id: "free",
    question: "Is Wrapper free?",
    answer:
      "Yes. Wrapper is open source under the MIT license. There is no paid plan and nothing to upgrade.",
    link: {
      href: "https://github.com/heycupola/wrapper",
      label: "Source on GitHub",
      external: true,
    },
  },
  {
    id: "account",
    question: "Do I need an account?",
    answer:
      "No. There is no sign-in anywhere. Run `wrapper pair` once and scan the QR code with your phone. That pairs the phone with your computer.",
  },
  {
    id: "data",
    question: "Where does my terminal data go?",
    answer:
      "Only between your computer and your paired devices, end-to-end encrypted. Nothing is stored on, or passes through, servers we run. There is no telemetry.",
    link: { href: "/privacy-policy", label: "Privacy policy" },
  },
  {
    id: "away",
    question: "How does my phone reach my computer away from home?",
    answer:
      "On the same Wi-Fi it connects directly. Away from home it uses Tailscale if you have it, or an automatic tunnel.",
  },
  {
    id: "tunnel",
    question: "What is the tunnel, and can I turn it off?",
    answer:
      "A free Cloudflare quick tunnel. Traffic is end-to-end encrypted with the Noise protocol, so the tunnel only sees ciphertext. You can turn remote access off.",
  },
  {
    id: "typing",
    question: "Who can type?",
    answer:
      "Your paired devices. A device paired with `wrapper pair --view-only` can only watch, unless you turn on guest typing with `Ctrl+\\` then `w`.",
  },
  {
    id: "revoke",
    question: "How do I remove a device?",
    answer:
      "`wrapper devices` lists your paired devices. `wrapper devices revoke <id>` removes one and disconnects it.",
  },
  {
    id: "ios",
    question: "Is the iOS app available?",
    answer:
      "Not yet. The iOS app is in development and is not on the App Store. You can watch and type from another computer with the Wrapper CLI.",
  },
];

/** Strip the inline-code markers for structured data and previews. */
export function plainAnswer(answer: string): string {
  return answer.replace(/`/g, "");
}
