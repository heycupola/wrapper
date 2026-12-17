import { FAQ_ITEMS, plainAnswer } from "../lib/faq-content";
import { INSTALL_SCENE_ID, QUESTIONS_SECTION_ID } from "../lib/landing-scene";
import { ArtDefs, RevokeArt, ShareArt, ShellArt, WatchArt } from "./card-art";
import { ConnectionFlow } from "./connection-flow";
import { FaqAccordion } from "./faq/faq-accordion";
import { HorizontalScroll } from "./horizontal-scroll";
import { InstallCta } from "./install-cta";
import { IosViewerCta } from "./ios-viewer-cta";
import { LandingHeader } from "./landing-header";
import { PairingCodeArt } from "./pairing-code-art";
import { ProductDemo } from "./product-demo";
import { SiteFooter } from "./site-footer";
import { Button } from "./ui/button";

const storySectionIds = [
  INSTALL_SCENE_ID,
  "connection",
  "trust",
  "open-source",
  QUESTIONS_SECTION_ID,
] as const;

const INSTALL_HREF = `#${INSTALL_SCENE_ID}`;
const GITHUB_URL = "https://github.com/heycupola/wrapper";

/* Module scoped so the JSON is built once, not per render. */
const FAQ_JSON_LD = {
  __html: JSON.stringify({
    "@context": "https://schema.org",
    "@type": "FAQPage",
    mainEntity: FAQ_ITEMS.map((item) => ({
      "@type": "Question",
      name: item.question,
      acceptedAnswer: { "@type": "Answer", text: plainAnswer(item.answer) },
    })),
  }),
};

export function HorizontalLanding() {
  return (
    <div className="landingPage">
      <ArtDefs />
      <LandingHeader />

      <HorizontalScroll sectionIds={storySectionIds}>
        <section
          id={INSTALL_SCENE_ID}
          className="landingSection landingHero"
          aria-labelledby="intro-title"
        >
          <div className="landingSectionInner landingHeroInner">
            <div className="landingHeroMedia revealItem">
              <ProductDemo />
            </div>

            <div className="landingHeroCopy revealStack">
              <h1 id="intro-title" className="landingHeroTitle revealItem">
                Your terminal.
                <br />
                On your phone.
                <br />
                Only when you <span className="noWrap">share.</span>
              </h1>
              <p className="landingLead revealItem">
                The terminal stays on your computer. Pair your phone once with a QR code, then open
                the session from it when you share. No account, no server of ours in between.
              </p>
              <div className="landingHeroInstall revealItem">
                <InstallCta />
                <p className="landingMicrocopy">
                  Then <code>wrapper share</code>, and <code>wrapper pair</code> once to scan the QR
                  code with your phone. Works with Claude, Codex, vim, or whatever is running.
                </p>
              </div>
              <div className="landingActions revealItem">
                <IosViewerCta className="landingHeroViewer" />
                <Button variant="link" href="https://docs.wrapper.sh/guides/installation" external>
                  Other ways to install
                </Button>
              </div>
            </div>
          </div>
        </section>

        <section
          id="connection"
          className="landingSection landingConnection"
          aria-labelledby="connection-title"
        >
          <div className="landingSectionInner landingSplit">
            <div className="landingSectionCopy revealStack">
              <h2 id="connection-title" className="landingSectionTitle revealItem">
                Direct when possible.
                <br />
                Available when not.
              </h2>
              <p className="landingBody revealItem">
                Your phone connects to your computer, end-to-end encrypted. Nothing is stored on, or
                passes through, a server of ours.
              </p>
              {/* The bullets follow the diagram's story (landing.css, --conn-story). */}
              <ol className="connectionSteps revealItem" data-live>
                <li>
                  <span />
                  <div>
                    <strong>Pair once</strong>
                    <small>
                      The QR code from <code>wrapper pair</code> carries your computer&apos;s key.
                    </small>
                  </div>
                </li>
                <li>
                  <span />
                  <div>
                    <strong>Connect directly</strong>
                    <small>Same Wi-Fi, or Tailscale if you use it.</small>
                  </div>
                </li>
                <li>
                  <span />
                  <div>
                    <strong>Tunnel when away</strong>
                    <small>
                      An automatic tunnel that sees only ciphertext. You can turn it off.
                    </small>
                  </div>
                </li>
              </ol>
              <Button variant="link" href="/privacy-policy" className="landingTextLink revealItem">
                Read the data-flow details
              </Button>
            </div>

            <div className="landingConnectionVisual revealItem">
              <ConnectionFlow />
            </div>
          </div>
        </section>

        <section id="trust" className="landingSection landingTrust" aria-labelledby="trust-title">
          <div className="landingSectionInner landingTrustInner">
            <div className="landingSectionCopy revealStack">
              <h2 id="trust-title" className="landingSectionTitle revealItem">
                Nothing leaves
                <br />
                until you say so.
              </h2>
              <p className="landingBody revealItem">
                Your process, filesystem, credentials, and history stay on your computer. Sharing
                takes two keys and ends with two more.
              </p>
              <Button variant="link" href="/privacy-policy" className="landingTextLink revealItem">
                How terminal data moves
              </Button>
            </div>

            <div className="landingTrustGrid">
              <article className="landingFeatureCard">
                <WatchArt />
                <div>
                  <h3>Watch, don&apos;t type</h3>
                  <p>
                    A device paired with <code>--view-only</code> sees the screen. It types only
                    when you turn on guest typing.
                  </p>
                </div>
              </article>
              <article className="landingFeatureCard">
                <ShareArt />
                <div>
                  <h3>Two keys to share</h3>
                  <p>
                    <code>Ctrl+\</code> then <code>s</code> shares this terminal with your paired
                    devices.
                  </p>
                </div>
              </article>
              <article className="landingFeatureCard">
                <RevokeArt />
                <div>
                  <h3>Unshare or revoke</h3>
                  <p>
                    <code>Ctrl+\</code> then <code>u</code> stops sharing.{" "}
                    <code>wrapper devices</code> revokes a device.
                  </p>
                </div>
              </article>
              <article className="landingFeatureCard">
                <PairingCodeArt />
                <div>
                  <h3>Paired by QR code</h3>
                  <p>
                    No account and no sign-in. A pairing code works once and expires in five
                    minutes.
                  </p>
                </div>
              </article>
              <article className="landingFeatureCard landingFeatureCardWide">
                <ShellArt />
                <div>
                  <h3>Your shell, unchanged</h3>
                  <p>Dotfiles, prompt, plugins, and history behave exactly as before.</p>
                </div>
              </article>
            </div>
          </div>
        </section>

        <section
          id="open-source"
          className="landingSection landingOpenSource"
          aria-labelledby="open-source-title"
        >
          <div className="landingSectionInner landingSplit">
            <div className="landingSectionCopy revealStack">
              <h2 id="open-source-title" className="landingSectionTitle revealItem">
                Free.
                <br />
                Open source.
              </h2>
              <p className="landingBody revealItem">
                Wrapper is MIT licensed. There is no account and no paid plan. It runs on your
                computer, and your computer is the server.
              </p>
              <Button
                variant="link"
                href={`${GITHUB_URL}/blob/main/LICENSE`}
                external
                className="landingTextLink revealItem"
              >
                Read the license
              </Button>
            </div>

            <div className="landingFreeGrid">
              <article className="landingFreeCard" aria-labelledby="free-card-title">
                <header>
                  <h3 id="free-card-title">
                    Wrapper <small>MIT</small>
                  </h3>
                  <p className="landingFreeLead">The whole tool, free, on your own machine.</p>
                </header>
                <ul>
                  <li>No account and no sign-in</li>
                  <li>No paid plan</li>
                  <li>Runs on your computer, not on our servers</li>
                  <li>No telemetry</li>
                </ul>
                <div className="landingFreeActions">
                  <Button variant="primary" size="lg" block href={INSTALL_HREF}>
                    Install Wrapper
                  </Button>
                  <Button variant="secondary" size="lg" block href={GITHUB_URL} external>
                    View on GitHub
                  </Button>
                </div>
              </article>
            </div>
          </div>
        </section>

        <section
          id={QUESTIONS_SECTION_ID}
          className="landingSection landingQuestions"
          aria-labelledby="questions-title"
        >
          <div className="landingSectionInner landingQuestionsInner">
            <div className="landingQuestionsMain revealStack">
              <h2 id="questions-title" className="landingSectionTitle revealItem">
                Questions,
                <br />
                answered plainly.
              </h2>
              <FaqAccordion className="revealItem" />
              <Button
                variant="link"
                href="https://docs.wrapper.sh"
                external
                className="landingTextLink revealItem"
              >
                More answers in the docs
              </Button>
            </div>

            <div className="landingQuestionsAside revealItem">
              <SiteFooter compact />
            </div>
          </div>
        </section>
      </HorizontalScroll>

      <div className="landingMobileFooter">
        <SiteFooter />
      </div>

      <script type="application/ld+json" dangerouslySetInnerHTML={FAQ_JSON_LD} />
    </div>
  );
}
