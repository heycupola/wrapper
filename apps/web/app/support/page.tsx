import type { Metadata } from "next";
import { ExternalLink } from "../../components/external-link";
import { LegalPage, LegalSection } from "../../components/legal-page";

export const metadata: Metadata = {
  title: "Support",
  description:
    "Get help with Wrapper, report a bug on GitHub, or disclose a security issue privately.",
  alternates: { canonical: "/support" },
};

export default function SupportPage() {
  return (
    <LegalPage
      title="Support"
      introduction="Wrapper is open source and supported in public on GitHub. Start with the docs. Never put terminal content, pairing codes or QR codes, device credentials, environment files, or other secrets in a public issue."
    >
      <LegalSection title="Product help">
        <ul>
          <li>
            Read the{" "}
            <ExternalLink href="https://docs.wrapper.sh">Wrapper documentation</ExternalLink>.
          </li>
          <li>
            Search or open an issue on{" "}
            <ExternalLink href="https://github.com/heycupola/wrapper/issues">GitHub</ExternalLink>.
          </li>
          <li>
            Run <code>wrapper gateway status</code> to see whether the gateway is running, its
            addresses, and which devices are connected.
          </li>
          <li>
            Run <code>wrapper devices</code> to list the devices paired with this computer.
          </li>
          <li>
            The iOS app is in development and is not on the App Store yet. See the{" "}
            <ExternalLink href="https://docs.wrapper.sh/guides/mobile-viewer">
              mobile guide
            </ExternalLink>
            .
          </li>
        </ul>
      </LegalSection>

      <LegalSection title="Bug reports">
        <p>
          Report reproducible bugs through{" "}
          <ExternalLink href="https://github.com/heycupola/wrapper/issues">
            GitHub Issues
          </ExternalLink>
          . Include the Wrapper version, your operating system, how the device was connected (same
          Wi-Fi, Tailscale, or the tunnel), and minimal steps to reproduce it with test data.
        </p>
      </LegalSection>

      <LegalSection title="Security reporting" id="security">
        <p>
          Do not open a public issue or pull request for a suspected vulnerability. Email{" "}
          <a href="mailto:can@wrapper.sh">can@wrapper.sh</a> or use the repository&apos;s{" "}
          <ExternalLink href="https://github.com/heycupola/wrapper/security/advisories/new">
            private GitHub security advisory form
          </ExternalLink>
          .
        </p>
        <p>
          Include affected versions, impact, reproduction steps, and a safe proof of concept. Do not
          access another person&apos;s terminal or keep their data. We will acknowledge valid
          reports as soon as practical and coordinate disclosure once a fix is available.
        </p>
      </LegalSection>

      <LegalSection title="Cutting off access right away">
        <ul>
          <li>
            Press <code>Ctrl+\</code> then <code>u</code> in the session to stop sharing it.
          </li>
          <li>
            Run <code>wrapper devices revoke &lt;id&gt;</code> to remove a device. It is
            disconnected at once.
          </li>
          <li>
            Run <code>wrapper gateway stop</code> to drop every remote connection to this computer.
            The next share starts it again.
          </li>
          <li>Close the session&apos;s terminal to end it.</li>
        </ul>
      </LegalSection>
    </LegalPage>
  );
}
