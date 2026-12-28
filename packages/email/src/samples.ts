import * as templates from "./templates.js";

const list = {
  unsubscribeUrl: "https://wrapper.sh/unsubscribe?token=sample",
  postalAddress: "Cupola Labs, LLC, [postal address]",
};

/** Every template with made-up values, for the preview and the tests. */
export const samples = {
  "confirm-address": templates.confirmAddress({
    confirmUrl: "https://wrapper.sh/confirm?token=sample",
  }),
  welcome: templates.welcome({ list }),
  "app-available": templates.appAvailable({
    appStoreUrl: "https://apps.apple.com/app/id0000000000",
    price: "$19.99",
    list,
  }),
  release: templates.release({
    version: "0.4.0",
    summary: "Manage paired computers and use Wrapper from scripts.",
    changes: [
      "List paired computers with `wrapper remote list` and forget one with `wrapper remote remove`.",
      "Read sessions, devices and paired computers from scripts with `--json`.",
      "Complete commands and options with Tab in Bash, Zsh and fish.",
    ],
    url: "https://github.com/heycupola/wrapper/releases/tag/v0.4.0",
    list,
  }),
  "address-removed": templates.addressRemoved({ signUpUrl: "https://wrapper.sh/" }),
};
