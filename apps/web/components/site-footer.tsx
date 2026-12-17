import Link from "next/link";
import { IOS_APP } from "../lib/ios-app";
import { INSTALL_SCENE_ID, QUESTIONS_SECTION_ID } from "../lib/landing-scene";
import { ExternalLink } from "./external-link";

const GITHUB_URL = "https://github.com/heycupola/wrapper";

const FOOTER_GROUPS = [
  {
    title: "Product",
    links: [
      { href: `/#${INSTALL_SCENE_ID}`, label: "Install" },
      { href: "https://docs.wrapper.sh", label: "Docs", external: true },
      { href: IOS_APP.href, label: IOS_APP.navLabel, external: true },
      { href: `/#${QUESTIONS_SECTION_ID}`, label: "FAQ" },
      { href: GITHUB_URL, label: "GitHub", external: true },
    ],
  },
  {
    title: "Legal",
    links: [
      { href: "/privacy-policy", label: "Privacy Policy" },
      { href: "/terms-of-service", label: "Terms of Service" },
    ],
  },
  {
    title: "Support",
    links: [
      { href: "/support", label: "Help and Contact" },
      { href: "/support#security", label: "Report a Vulnerability" },
      { href: "https://x.com/heycupola", label: "Cupola on X", external: true },
    ],
  },
];

/* One flex item, so the sentence and the link never split across the gap. */
function Copyright() {
  return (
    <span>
      © {new Date().getFullYear()} Wrapper by{" "}
      <ExternalLink href="https://cupo.la">Cupola</ExternalLink>
    </span>
  );
}

/**
 * The compact variant is a short column of links beside the FAQ in the last
 * horizontal scene; the full variant closes the stacked page.
 */
export function SiteFooter({ compact = false }: { compact?: boolean }) {
  if (compact) {
    return (
      <footer className="landingFinalFooter">
        <div className="landingFinalFooterMeta">
          <Copyright />
        </div>
        <nav aria-label="Footer">
          <ul>
            <li>
              <ExternalLink href="https://docs.wrapper.sh">Docs</ExternalLink>
            </li>
            <li>
              <ExternalLink href={IOS_APP.href}>{IOS_APP.navLabel}</ExternalLink>
            </li>
            <li>
              <ExternalLink href={GITHUB_URL}>GitHub</ExternalLink>
            </li>
            <li>
              <Link href="/support">Support</Link>
            </li>
            <li>
              <Link href="/privacy-policy">Privacy</Link>
            </li>
            <li>
              <Link href="/terms-of-service">Terms</Link>
            </li>
          </ul>
        </nav>
        <p className="landingFinalFooterNote">Terminal sharing is always opt-in.</p>
      </footer>
    );
  }

  return (
    <footer className="siteFooter">
      <div className="siteFooterGrid">
        {FOOTER_GROUPS.map((group) => (
          <div key={group.title} className="siteFooterGroup">
            <h2>{group.title}</h2>
            <nav aria-label={`${group.title} links`}>
              <ul>
                {group.links.map((link) => (
                  <li key={link.href}>
                    {link.external ? (
                      <ExternalLink href={link.href}>{link.label}</ExternalLink>
                    ) : (
                      <Link href={link.href}>{link.label}</Link>
                    )}
                  </li>
                ))}
              </ul>
            </nav>
          </div>
        ))}
      </div>
      <div className="siteFooterMeta">
        <div className="landingFooterMeta">
          <Copyright />
        </div>
        <p className="siteFooterNote">Terminal sharing is always opt-in.</p>
      </div>
    </footer>
  );
}
