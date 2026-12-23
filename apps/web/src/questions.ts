import { copy } from "./i18n/copy";
import type { LocaleId } from "./i18n/locales";
import { docs } from "./site";

/** Where each question's link goes, in the order of `questions` in the copy. */
const guides = [
  `${docs}/guides/ai-coding.html`,
  "/compare/",
  undefined,
  undefined,
  undefined,
  `${docs}/guides/linux-remote.html`,
];

/** The FAQ section and its FAQPage structured data share this list. */
export function questionsFor(locale: LocaleId = "en") {
  return copy(locale).questions.map((item, index) => ({
    ...item,
    guide: guides[index],
  }));
}

export const questions = questionsFor("en");
