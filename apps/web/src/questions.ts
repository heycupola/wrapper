import { copy } from "./i18n/copy";
import type { LocaleId } from "./i18n/locales";
import { viewerOffer } from "./i18n/viewer";
import { docs } from "./site";

/** Where each question's link goes, in the order of `questions` in the copy. */
const guides = [
  `${docs}/guides/ai-coding.html`,
  "/compare/",
  undefined,
  undefined,
  undefined,
  `${docs}/guides/away-from-home.html`,
  "/bad-network/",
  `${docs}/guides/ai-coding.html#get-a-notification-on-your-phone`,
];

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
