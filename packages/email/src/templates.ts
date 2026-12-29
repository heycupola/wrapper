import { type Email, type MailingList, renderEmail } from "./layout.js";

/** Someone signed up on the site. Nothing else is sent until they confirm. */
export function confirmAddress(input: { confirmUrl: string }): Email {
  return renderEmail({
    subject: "Confirm your email address",
    preview: "Then we'll write when the app is out and when there's a new release.",
    heading: "Confirm your email address",
    blocks: [
      { type: "text", text: "You signed up for Wrapper news. Confirm this address, and we'll write when the iPhone and iPad app is out and when there's a new release." },
      { type: "button", label: "Confirm address", href: input.confirmUrl },
      { type: "note", text: "The link works for 48 hours. If you didn't sign up, ignore this email. We only keep your address if you confirm it." },
    ],
  });
}

/** Sent once, when the address is confirmed. */
export function welcome(input: { list: MailingList }): Email {
  return renderEmail({
    subject: "Welcome to Wrapper",
    preview: "Share a terminal and open it on another device.",
    heading: "Welcome to Wrapper",
    blocks: [
      { type: "text", text: "Install Wrapper on the Mac, Linux or WSL 2 computer that runs your terminal, then share a session:" },
      { type: "commands", lines: ["curl -fsSL https://wrapper.sh/install | bash", "wrapper share"] },
      { type: "text", text: "Pair another device, then start Claude Code, Codex or any other program in that shell. You'll see the same session on both screens." },
      { type: "button", label: "Open the quick start", href: "https://docs.wrapper.sh/" },
      { type: "shelly", text: "Stuck? Write to support@wrapper.sh." },
    ],
    list: input.list,
  });
}

/** Sent once, when the App Store version is on sale. `price` is for one year, such as "$19.99". */
export function appAvailable(input: { appStoreUrl: string; price: string; list: MailingList }): Email {
  return renderEmail({
    subject: "Wrapper for iPhone and iPad is out",
    preview: "Open your computer's terminal sessions on your phone.",
    heading: "The iPhone and iPad app is out",
    blocks: [
      { type: "text", text: "Follow a coding agent from your phone and answer its next prompt. Your computer keeps running the session." },
      { type: "button", label: "Get it on the App Store", href: input.appStoreUrl },
      { type: "text", text: "To pair, run this on your computer and scan the QR code in the app:" },
      { type: "commands", lines: ["wrapper share"] },
      { type: "note", text: `The app costs ${input.price} a year in the US. The CLI stays free.` },
    ],
    list: input.list,
  });
}

/** One per release. `changes` comes from CHANGELOG.md. */
export function release(input: { version: string; summary: string; changes: string[]; url: string; list: MailingList }): Email {
  return renderEmail({
    subject: `Wrapper ${input.version}`,
    preview: input.summary,
    heading: `Wrapper ${input.version}`,
    blocks: [
      { type: "text", text: input.summary },
      { type: "list", items: input.changes },
      { type: "button", label: "Read the release notes", href: input.url },
    ],
    list: input.list,
  });
}

/** The last email an address gets. */
export function addressRemoved(input: { signUpUrl: string }): Email {
  return renderEmail({
    subject: "You're unsubscribed from Wrapper",
    preview: "We deleted your address.",
    heading: "You're unsubscribed",
    blocks: [
      { type: "shelly", text: "We deleted your address. This is the last email you'll get from us." },
      { type: "note", text: "Left by mistake?", link: { label: "Sign up again", href: input.signUpUrl } },
    ],
  });
}
