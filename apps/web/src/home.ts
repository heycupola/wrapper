import { copy } from "./i18n/copy";
import type { LocaleId } from "./i18n/locales";
import { viewerOffer } from "./i18n/viewer";
import { docs, site } from "./site";

/**
 * The landing page's copy, shared by the home pages and their Markdown twins.
 * Running text may use `code` and [links](href); `inline` turns those into HTML.
 */
export function homeFor(locale: LocaleId = "en") {
  const text = copy(locale);
  const offer = viewerOffer(locale);
  const guides = [
    `${docs}/guides/remote-share.html#pair-another-computer`,
    `${docs}/guides/linux-remote.html`,
    "#viewer",
  ];
  const commands = [
    ["wrapper remote add - --name work", "wrapper attach --remote work"],
    ["ssh devbox", "wrapper share -- claude"],
    ["wrapper pair", "wrapper share -- codex"],
  ];
  return {
    title: text.title,
    lead: text.lead,
    connect: {
      title: text.connectTitle,
      lead: text.connectLead,
      paths: text.paths.map((path, index) => ({
        ...path,
        commands: commands[index],
        href: guides[index],
      })),
    },
    access: {
      title: text.accessTitle,
      text: text.accessText,
      guides: [
        { label: text.pairingGuide, href: `${docs}/guides/mobile-viewer.html` },
        { label: text.aiGuide, href: `${docs}/guides/ai-coding.html` },
      ],
      shortcuts: [
        ["s", text.shortcuts[0]],
        ["w", text.shortcuts[1]],
        ["u", text.shortcuts[2]],
      ] as const,
    },
    viewer: {
      title: offer.title,
      lead: offer.lead,
      hero: offer.hero,
      app: offer.app,
      free: offer.free,
      price: offer.price,
      status: offer.status,
      terms: offer.terms,
      pairing: offer.pairing,
      guide: { label: text.pairingGuide, href: `${docs}/guides/mobile-viewer.html` },
      store: { name: offer.button, detail: offer.detail, href: site.appStore || site.testflight },
    },
    questions: { title: text.questionsTitle, support: { label: text.supportLink, href: "/support/" } },
  };
}

export const home = homeFor("en");

const escape = (text: string) => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

/** HTML for running text that uses `code` and [links](href). */
export const inline = (text: string) =>
  escape(text)
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, label, href) => `<a href="${href.replaceAll('"', "&quot;")}">${label}</a>`);
