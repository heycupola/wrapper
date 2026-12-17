import type { Metadata } from "next";
import Link from "next/link";
import { ExternalLink } from "../../components/external-link";
import { LegalPage, LegalSection } from "../../components/legal-page";

// OWNER REVIEW REQUIRED: rewritten for the local-first release; have it reviewed before publishing.
export const metadata: Metadata = {
  title: "Privacy Policy",
  description:
    "Wrapper has no accounts, no telemetry, and no servers of ours in the path of your terminal. What the website, the CLI, and the iOS app keep, and where.",
  alternates: { canonical: "/privacy-policy" },
};

export default function PrivacyPolicyPage() {
  return (
    <LegalPage
      title="Privacy Policy"
      lastUpdated="2026-12-17"
      introduction="Wrapper is free, open-source software published by Cupola Labs, LLC. It has no accounts and no hosted service: your own computer is the server. This policy explains what this website, the Wrapper CLI, and the Wrapper iOS app do with data."
    >
      <LegalSection title="Summary">
        <ul>
          <li>There are no Wrapper accounts and no sign-in.</li>
          <li>The CLI, the iOS app, and this website contain no analytics or telemetry.</li>
          <li>Nothing you do in Wrapper is stored on, or passes through, servers we run.</li>
          <li>
            Terminal data moves only between your computer and the devices you paired, end-to-end
            encrypted.
          </li>
        </ul>
      </LegalSection>

      <LegalSection title="This website">
        <p>
          www.wrapper.sh is a set of static pages. It sets no cookies, runs no analytics, and loads
          no third-party scripts. The install script at <code>/install</code> is a static file too.
        </p>
        <p>
          Like any website, the provider that hosts these pages may keep standard request logs, such
          as IP address, time, requested page, and browser type, to operate and protect the service.
        </p>
      </LegalSection>

      <LegalSection title="The CLI on your computer">
        <p>The CLI keeps its data in files on your computer, readable only by your user:</p>
        <ul>
          <li>a key pair that identifies your computer to the devices you pair;</li>
          <li>
            the list of paired devices: name, platform, role, a hash of each device&apos;s
            credential, and when it was added and last seen;
          </li>
          <li>a registry of the sessions running on your computer and which ones are shared;</li>
          <li>your settings, such as whether remote access is on;</li>
          <li>logs, which stay on your computer.</li>
        </ul>
        <p>
          None of this is sent to us. The gateway that paired devices connect to does not store
          terminal content.
        </p>
      </LegalSection>

      <LegalSection title="The iOS app">
        <p>
          The iOS app is in development. For each computer you pair it stores the computer&apos;s
          name, public key, and network addresses, plus this device&apos;s credential for it. The
          credential is kept in the iOS Keychain. The app sends none of this to us.
        </p>
      </LegalSection>

      <LegalSection title="How terminal data moves">
        <ul>
          <li>A session can be reached from other devices only after you share it.</li>
          <li>
            Only devices you paired with <code>wrapper pair</code> can connect. You can revoke one
            at any time with <code>wrapper devices revoke</code>.
          </li>
          <li>
            On the same network, a paired device connects to your computer directly. Elsewhere it
            uses Tailscale if you have it, or the tunnel described below.
          </li>
          <li>
            Every byte between a device and your computer is end-to-end encrypted. Networks and
            tunnels in between see only ciphertext.
          </li>
        </ul>
      </LegalSection>

      <LegalSection title="Remote access and the Cloudflare tunnel">
        <p>
          If you allow remote access, Wrapper opens a Cloudflare quick tunnel so your paired devices
          can reach your computer away from home. Cloudflare carries the encrypted traffic. It
          cannot read your terminal, but like any network operator it can see connection details
          such as IP addresses, timing, and amount of data. Cloudflare&apos;s own privacy policy
          applies to that traffic.
        </p>
        <p>
          Wrapper asks before it uses the tunnel the first time, and you can turn remote access off.
          If you reach your computer over Tailscale instead, Tailscale&apos;s policies apply to that
          connection.
        </p>
      </LegalSection>

      <LegalSection title="Other services you may use">
        <ul>
          <li>
            The installer downloads the CLI from GitHub Releases, and Homebrew installs come from
            our Homebrew tap on GitHub. GitHub&apos;s privacy policy applies to those downloads.
          </li>
          <li>
            Issues and discussions on{" "}
            <ExternalLink href="https://github.com/heycupola/wrapper">GitHub</ExternalLink> are
            public and covered by GitHub&apos;s policies.
          </li>
        </ul>
        <p>We have no advertising, analytics, or tracking partners.</p>
      </LegalSection>

      <LegalSection title="Removing your data">
        <p>
          Everything Wrapper stores is on your own devices. Revoke a device with{" "}
          <code>wrapper devices revoke</code>, delete the app from your phone, and uninstall the CLI
          and remove its configuration directory to remove the rest.
        </p>
      </LegalSection>

      <LegalSection title="Changes and contact">
        <p>
          If this policy changes, we update this page and the date above. Questions:{" "}
          <a href="mailto:support@wrapper.sh">support@wrapper.sh</a>. Security reports follow the
          private process on our <Link href="/support#security">support page</Link>. See also our{" "}
          <Link href="/terms-of-service">Terms of Service</Link>.
        </p>
      </LegalSection>
    </LegalPage>
  );
}
