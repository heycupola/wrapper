import type { Metadata } from "next";
import Link from "next/link";
import { ExternalLink } from "../../components/external-link";
import { LegalPage, LegalSection } from "../../components/legal-page";

// OWNER REVIEW REQUIRED: rewritten for the local-first release; have it reviewed before publishing.
export const metadata: Metadata = {
  title: "Terms of Service",
  description: "Terms for using Wrapper, free MIT-licensed software, and this website.",
  alternates: { canonical: "/terms-of-service" },
};

export default function TermsOfServicePage() {
  return (
    <LegalPage
      title="Terms of Service"
      lastUpdated="2026-12-17"
      introduction="Wrapper is free, open-source software published by Cupola Labs, LLC. These terms cover your use of the Wrapper CLI, the Wrapper iOS app, and this website. There is no account, no subscription, and no hosted service to sign up for."
    >
      <LegalSection title="License">
        <p>
          Wrapper&apos;s source code is released under the MIT License, included in the{" "}
          <ExternalLink href="https://github.com/heycupola/wrapper">repository</ExternalLink>. The
          license governs your rights to use, copy, modify, and distribute the code. Nothing in
          these terms limits the rights it grants.
        </p>
        <p>
          The Wrapper name, logo, and the content of this website belong to Cupola Labs, LLC or
          their respective owners.
        </p>
      </LegalSection>

      <LegalSection title="No service, no fees">
        <p>
          Wrapper runs on your own computer. We do not operate servers that your sessions use, and
          there is nothing to pay for. If you turn on remote access, traffic goes through a
          Cloudflare quick tunnel, a third-party service that Cloudflare provides under its own
          terms.
        </p>
      </LegalSection>

      <LegalSection title="Your responsibilities">
        <ul>
          <li>Only share terminals on computers you own or are allowed to operate.</li>
          <li>
            Only pair devices you trust. A paired device can open every session you share, and can
            type unless it was paired with <code>--view-only</code>.
          </li>
          <li>
            You are responsible for commands run in your sessions, including by devices you paired.
          </li>
          <li>
            Revoke devices you no longer use with <code>wrapper devices revoke</code>, and unshare
            sessions you no longer need.
          </li>
          <li>Do not use Wrapper to access systems without permission or to break the law.</li>
        </ul>
      </LegalSection>

      <LegalSection title="Privacy">
        <p>
          Wrapper does not collect your data. The <Link href="/privacy-policy">Privacy Policy</Link>{" "}
          explains what is stored on your own devices and what the optional tunnel can see.
        </p>
      </LegalSection>

      <LegalSection title="No warranty">
        <p>
          Wrapper is provided &quot;as is&quot;, without warranty of any kind, as stated in the MIT
          License. You are responsible for backups and for checking commands before you run them on
          important systems.
        </p>
      </LegalSection>

      <LegalSection title="Limitation of liability">
        <p>
          To the maximum extent permitted by law, Cupola Labs, LLC is not liable for any claim,
          damages, or other liability arising from your use of Wrapper or this website, as stated in
          the MIT License.
        </p>
      </LegalSection>

      <LegalSection title="Changes and contact">
        <p>
          These terms are governed by Delaware law, excluding conflict-of-law principles. If they
          change, we update this page and the date above. Questions:{" "}
          <a href="mailto:support@wrapper.sh">support@wrapper.sh</a>. Security reports follow the
          private process on our <Link href="/support#security">support page</Link>.
        </p>
      </LegalSection>
    </LegalPage>
  );
}
