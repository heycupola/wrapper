/**
 * The one layout every Wrapper email uses. A template is a list of blocks, and
 * both the HTML and the plain-text part are made from that list, so they cannot
 * say different things.
 *
 * Email clients differ more than browsers do. Tables and inline styles carry
 * the design; the style sheet only adds the web fonts, the dark theme and the
 * phone sizes, for the clients that keep it.
 */

export type Block =
  /** Body copy. `code` and **strong** are the only markup. */
  | { type: "text"; text: string }
  | { type: "list"; items: string[] }
  /** Commands to run, one per line. */
  | { type: "commands"; lines: string[] }
  | { type: "button"; label: string; href: string }
  /** Smaller, muted copy with an optional link as its last words. */
  | { type: "note"; text: string; link?: { label: string; href: string } }
  /** Shelly next to a line of help or a goodbye. */
  | { type: "shelly"; text: string };

/** What the law asks of mail that people signed up for. */
export interface MailingList {
  /** An https link, or `resendUnsubscribeUrl` in a Resend broadcast. */
  unsubscribeUrl: string;
  postalAddress: string;
}

export interface Message {
  subject: string;
  /** The line an inbox shows after the subject. */
  preview: string;
  heading: string;
  blocks: Block[];
  list?: MailingList;
}

export interface Email {
  subject: string;
  html: string;
  text: string;
}

const site = "https://wrapper.sh";

// The website's palette, from packages/brand/BRAND.md. The button is ink, like
// the app's: Gmail's dark mode turns an amber one brown. Amber is the prompt.
const light = { canvas: "#ffffff", well: "#f5f5f5", line: "#e5e5e5", ink: "#1b1b1b", muted: "#5d6066" };
const dark = { canvas: "#101010", well: "#242424", line: "#303030", ink: "#f5f5f4", muted: "#b2b2b5" };
const terminal = { canvas: "#0b0907", text: "#f3ede0", prompt: "#ffb224" };

const sans = "Manrope,-apple-system,BlinkMacSystemFont,'Segoe UI',Helvetica,Arial,sans-serif";
const display = "'Cal Sans',-apple-system,BlinkMacSystemFont,'Segoe UI',Helvetica,Arial,sans-serif";
const mono = "'Geist Mono',ui-monospace,SFMono-Regular,Menlo,Consolas,monospace";

const body = `font-family:${sans};font-size:16px;line-height:26px;color:${light.ink};`;
const small = `font-family:${sans};font-size:14px;line-height:22px;color:${light.muted};`;

const fontFaces = `
@font-face{font-family:'Cal Sans';src:url('${site}/fonts/cal-sans-latin.woff2') format('woff2');font-weight:400 700}
@font-face{font-family:Manrope;src:url('${site}/fonts/manrope-latin.woff2') format('woff2');font-weight:400 800}
@font-face{font-family:'Geist Mono';src:url('${site}/fonts/geist-mono-latin.woff2') format('woff2')}`;

const styles = `
:root{color-scheme:light dark;supported-color-schemes:light dark}
@media (max-width:480px){
.page{padding:28px 20px 36px!important}
.heading{font-size:30px!important;line-height:34px!important}
}
@media (prefers-color-scheme:dark){
body,.canvas{background-color:${dark.canvas}!important}
.ink{color:${dark.ink}!important}
.muted{color:${dark.muted}!important}
.line{border-color:${dark.line}!important}
.code{background-color:${dark.well}!important}
.button{background-color:${dark.ink}!important}
.button a{color:${light.ink}!important}
.terminal{border-color:${dark.line}!important}
}`;

function escape(value: string): string {
  return value
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

/** Resend puts each reader's own link here when it sends a broadcast. */
export const resendUnsubscribeUrl = "{{{RESEND_UNSUBSCRIBE_URL}}}";

/** Only web links reach a reader, whatever a caller passes in. */
function href(url: string): string {
  if (url === resendUnsubscribeUrl) return url;
  if (new URL(url).protocol !== "https:") throw new Error(`Not an https link: ${url}`);
  return escape(url);
}

function inline(value: string): string {
  return escape(value)
    .replace(/`([^`]+)`/g, `<code class="code" style="font-family:${mono};font-size:14px;background-color:${light.well};border-radius:4px;padding:2px 5px;white-space:nowrap;">$1</code>`)
    .replace(/\*\*([^*]+)\*\*/g, `<strong style="font-weight:700;">$1</strong>`);
}

const plain = (value: string) => value.replace(/`([^`]+)`/g, "$1").replace(/\*\*([^*]+)\*\*/g, "$1");

const table = `role="presentation" cellpadding="0" cellspacing="0" border="0"`;

function blockHtml(block: Block): string {
  switch (block.type) {
    case "text":
      return `<p class="ink" style="margin:0 0 20px;${body}">${inline(block.text)}</p>`;
    case "note":
      return `<p class="muted" style="margin:0 0 16px;${small}">${inline(block.text)}${
        block.link
          ? ` <a class="muted" href="${href(block.link.href)}" style="color:${light.muted};text-decoration:underline;">${escape(block.link.label)}</a>`
          : ""
      }</p>`;
    case "list":
      return `<ul class="ink" style="margin:0 0 24px;padding:0 0 0 20px;${body}">${block.items
        .map((item) => `<li style="margin:0 0 10px;padding:0 0 0 4px;">${inline(item)}</li>`)
        .join("")}</ul>`;
    case "commands":
      return `<table ${table} width="100%" style="margin:4px 0 28px;border-collapse:separate;"><tr><td class="terminal" bgcolor="${terminal.canvas}" style="background-color:${terminal.canvas};border:1px solid ${terminal.canvas};border-radius:12px;padding:18px 20px;">${block.lines
        .map((line) => `<table ${table}><tr><td valign="top" style="font-family:${mono};font-size:14px;line-height:28px;color:${terminal.prompt};padding-right:12px;">&#10095;</td><td style="font-family:${mono};font-size:14px;line-height:28px;color:${terminal.text};word-break:break-word;">${escape(line)}</td></tr></table>`)
        .join("")}</td></tr></table>`;
    case "button":
      return `<table ${table} style="margin:4px 0 28px;border-collapse:separate;"><tr><td class="button" bgcolor="${light.ink}" style="background-color:${light.ink};border-radius:10px;mso-padding-alt:13px 22px;"><a href="${href(block.href)}" style="display:inline-block;padding:13px 22px;font-family:${sans};font-size:16px;line-height:22px;font-weight:700;color:${light.canvas};text-decoration:none;">${escape(block.label)}</a></td></tr></table>`;
    case "shelly":
      return `<table ${table} style="margin:4px 0 28px;"><tr><td valign="middle" style="padding-right:18px;"><img src="${site}/email/shelly.png" width="98" height="77" alt="" style="display:block;border:0;"></td><td class="ink" valign="middle" style="${body}">${inline(block.text)}</td></tr></table>`;
  }
}

function blockText(block: Block): string {
  switch (block.type) {
    case "text":
    case "shelly":
      return plain(block.text);
    case "note":
      return plain(block.text) + (block.link ? ` ${block.link.label}: ${block.link.href}` : "");
    case "list":
      return block.items.map((item) => `- ${plain(item)}`).join("\n");
    case "commands":
      return block.lines.map((line) => `  $ ${line}`).join("\n");
    case "button":
      return `${block.label}: ${block.href}`;
  }
}

/** Gmail turns URLs and street addresses into blue links of its own. */
const autoLinks = `
.terminal a, .address a { color: inherit !important; text-decoration: none !important; }`;

export function renderEmail({ subject, preview, heading, blocks, list }: Message): Email {
  const footer = `<p class="muted" style="margin:0;${small}font-size:13px;line-height:20px;">Wrapper by Cupola${
    list ? `<br><span class="address">${escape(list.postalAddress)}</span><br><a class="muted" href="${href(list.unsubscribeUrl)}" style="color:${light.muted};text-decoration:underline;">Unsubscribe</a>` : ""
  }</p>`;

  const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="color-scheme" content="light dark">
<meta name="supported-color-schemes" content="light dark">
<meta name="format-detection" content="telephone=no,date=no,address=no,email=no">
<title>${escape(subject)}</title>
<!--[if mso]><style>*{font-family:Arial,sans-serif!important}</style><![endif]-->
<style>${fontFaces}
</style>
<style>${styles}
</style>
<style>${autoLinks}
</style>
</head>
<body style="margin:0;padding:0;background-color:${light.canvas};-webkit-text-size-adjust:100%;">
<div style="display:none;max-height:0;overflow:hidden;mso-hide:all;">${escape(preview)}${"&#8199;&#847; ".repeat(60)}</div>
<table ${table} width="100%" class="canvas" bgcolor="${light.canvas}" style="background-color:${light.canvas};"><tr><td align="center">
<!--[if mso]><table role="presentation" width="560"><tr><td><![endif]-->
<table ${table} width="100%" style="max-width:560px;"><tr><td class="page" align="left" style="padding:48px 24px 56px;">
<a href="${site}" style="text-decoration:none;"><img src="${site}/icon-192.png" width="40" height="40" alt="Wrapper" style="display:block;border:0;border-radius:9px;"></a>
<h1 class="ink heading" style="margin:32px 0 18px;font-family:${display};font-size:36px;line-height:40px;font-weight:700;letter-spacing:-.01em;color:${light.ink};">${escape(heading)}</h1>
${blocks.map(blockHtml).join("\n")}
<table ${table} width="100%"><tr><td class="line" style="border-top:1px solid ${light.line};padding:20px 0 0;">${footer}</td></tr></table>
</td></tr></table>
<!--[if mso]></td></tr></table><![endif]-->
</td></tr></table>
</body>
</html>
`;

  const text = [
    heading,
    ...blocks.map(blockText),
    ["--", "Wrapper by Cupola", ...(list ? [list.postalAddress, `Unsubscribe: ${list.unsubscribeUrl}`] : [])].join("\n"),
  ].join("\n\n");

  return { subject, html, text: `${text}\n` };
}
