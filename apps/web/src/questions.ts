import { copy } from "./i18n/copy";
import type { LocaleId } from "./i18n/locales";
import { viewerOffer } from "./i18n/viewer";

const guides = ["ai-coding", undefined, undefined, undefined, "linux-remote", undefined, undefined] as const;

/** The FAQ section and its FAQPage structured data share this list. */
export function questionsFor(locale: LocaleId = "en") {
  const { cost } = viewerOffer(locale);
  return copy(locale).questions.map((item, index) => ({
    ...item,
    answer: item.answer.replace("{viewerCost}", cost),
    guide: guides[index],
  }));
}

export const questions = questionsFor("en");
