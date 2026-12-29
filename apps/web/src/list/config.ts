/** Everything about the mailing list that is not a secret. */
export const list = {
  url: "https://wrapper.sh",
  from: "Wrapper <hello@wrapper.sh>",
  replyTo: "support@wrapper.sh",
  // The "Wrapper" segment in Cupola Labs' Resend account.
  segment: "449507dc-b198-465d-8b6a-cb605c6b871c",
  // US law asks for one in marketing email. While it is empty, only the
  // confirmation and the goodbye go out: no welcome and no news.
  postalAddress: "131 Continental Dr, Suite 305, Newark, DE 19713, USA",
};
