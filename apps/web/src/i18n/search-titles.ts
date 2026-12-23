import type { LocaleId } from "./locales";

/**
 * The home page's `<title>`: what a search result shows. It says what Wrapper does, since
 * the headline on the page ("Start here. Pick up anywhere.") doesn't on its own.
 * Social previews keep the headline.
 */
export const searchTitles: Record<LocaleId, string> = {
  en: "Wrapper: Use Claude Code or any terminal from your phone",
  "zh-Hans": "Wrapper：用手机操作 Claude Code 或任何终端",
  hi: "Wrapper: Claude Code या कोई भी टर्मिनल अपने फ़ोन से चलाएँ",
  es: "Wrapper: usa Claude Code o cualquier terminal desde tu teléfono",
  fr: "Wrapper : Claude Code ou n’importe quel terminal depuis votre téléphone",
  ar: "Wrapper: استخدم Claude Code أو أي طرفية من هاتفك",
  "pt-BR": "Wrapper: use o Claude Code ou qualquer terminal pelo celular",
  ru: "Wrapper: Claude Code и любой терминал с телефона",
  id: "Wrapper: Gunakan Claude Code atau terminal apa pun dari ponsel",
  de: "Wrapper: Claude Code oder jedes Terminal vom Handy aus nutzen",
  ja: "Wrapper：Claude Code やターミナルをスマートフォンから操作",
  tr: "Wrapper: Claude Code'u veya herhangi bir terminali telefonundan kullan",
  ko: "Wrapper: 휴대폰에서 Claude Code와 모든 터미널 사용하기",
  it: "Wrapper: usa Claude Code o qualsiasi terminale dal telefono",
  vi: "Wrapper: Dùng Claude Code hoặc mọi terminal từ điện thoại",
  pl: "Wrapper: Claude Code i dowolny terminal z telefonu",
  uk: "Wrapper: Claude Code і будь-який термінал з телефона",
  nl: "Wrapper: gebruik Claude Code of elke terminal vanaf je telefoon",
  "zh-Hant": "Wrapper：用手機操作 Claude Code 或任何終端機",
  sv: "Wrapper: använd Claude Code eller valfri terminal från telefonen",
};
