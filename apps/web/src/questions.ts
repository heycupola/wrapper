import { copy } from "./i18n/copy";
import type { LocaleId } from "./i18n/locales";

const guides = ["ai-coding", undefined, undefined, undefined, "linux-remote", undefined, undefined] as const;

/** The FAQ section and its FAQPage structured data share this list. */
export function questionsFor(locale: LocaleId = "en") {
  return copy(locale).questions.map((item, index) => ({
    ...item,
    guide: guides[index],
  }));
}

export const questions = questionsFor("en");
