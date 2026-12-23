export const site = {
  url: "https://wrapper.sh",
  name: "Wrapper",
  docs: "https://docs.wrapper.sh",
  repo: "https://github.com/heycupola/wrapper",
  // Set this to the verified v-prefixed single-binary release tag after the
  // GitHub assets, Homebrew formula and both installer scripts are in sync.
  cliRelease: "v0.3.0",
  testflight: "https://testflight.apple.com/join/EcExtPqx",
  testflightPairing: false,
  // The viewer's App Store URL. Empty until the app is on sale: the copy then
  // speaks of the subscription in the future tense and links to TestFlight.
  appStore: "",
  // The yearly subscription's US price, as App Store Connect has it.
  viewerPrice: "$9.99 a year",
};

/** Structured data that every page's own data refers to. */
export const organization = {
  "@type": "Organization",
  "@id": "https://cupo.la/#organization",
  name: "Cupola Labs, LLC",
  url: "https://cupo.la/",
  sameAs: ["https://github.com/heycupola", "https://x.com/heycupola"],
};
export const website = {
  "@type": "WebSite",
  "@id": `${site.url}/#website`,
  name: site.name,
  alternateName: ["Wrapper CLI", "wrapper.sh"],
  url: `${site.url}/`,
  publisher: { "@id": organization["@id"] },
};

if (site.appStore && !site.appStore.startsWith("https://apps.apple.com/")) {
  throw new Error("appStore must be empty or the viewer's App Store URL");
}

/** What the viewer costs, as a clause that follows its subject ("The viewer", "It"). */
export const viewerCost = site.appStore
  ? `is a subscription in the App Store: ${site.viewerPrice} until you cancel.`
  : `will be a subscription in the App Store: ${site.viewerPrice} until you cancel. The TestFlight beta is free.`;

// Classic and direct-pairing releases use the same archive names. A Classic
// tag here would turn every download button into an incompatible install.
if (site.cliRelease && (!/^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(site.cliRelease)
  || /^v0\.[012]\./.test(site.cliRelease))) {
  throw new Error("cliRelease must be empty or a verified stable release starting at v0.3.0");
}

/** A release rehearsal links local docs and downloads and is never indexed. */
export const preview = process.env.WRAPPER_LOCAL_PREVIEW === "1";
export const docs = preview ? "/docs" : site.docs;

// Fetch once during static rendering. Visitors never call GitHub, and offline
// builds can use the last verified snapshot (2026-12-18) or an explicit count.
async function readStars() {
  const snapshot = 18;
  const override = process.env.WRAPPER_GITHUB_STARS;
  if (override && /^\d+$/.test(override) && Number.isSafeInteger(Number(override))) {
    return Number(override);
  }
  try {
    const response = await fetch(`https://api.github.com/repos${new URL(site.repo).pathname}`, {
      signal: AbortSignal.timeout(1800),
      headers: { "User-Agent": "wrapper-site-build" },
    });
    if (response.ok) {
      const { stargazers_count: count } = await response.json();
      if (Number.isSafeInteger(count) && count >= 0) return count as number;
    }
  } catch {
    // A failed stats request must not block the docs, website or installers.
  }
  return snapshot;
}

export const githubStars = readStars();
