/** Everything about the mailing list that is not a secret. */
export const list = {
  url: "https://wrapper.sh",
  from: "Wrapper <hello@wrapper.sh>",
  replyTo: "support@wrapper.sh",
  // The "Wrapper" segment in Cupola Labs' Resend account.
  segment: "449507dc-b198-465d-8b6a-cb605c6b871c",
  // US law asks for one in mail that people sign up for. The site shows the
  // form, and the API accepts sign-ups, only when it is set.
  postalAddress: "",
};
