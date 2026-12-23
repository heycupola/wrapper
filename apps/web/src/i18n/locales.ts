/** Site languages. English stays at `/`. Every other language has a prefix. */
export const locales = [
  { id: "en", html: "en-US", og: "en_US", dir: "ltr", name: "English" },
  { id: "zh-Hans", html: "zh-Hans", og: "zh_CN", dir: "ltr", name: "简体中文" },
  { id: "hi", html: "hi", og: "hi_IN", dir: "ltr", name: "हिन्दी" },
  { id: "es", html: "es", og: "es_ES", dir: "ltr", name: "Español" },
  { id: "fr", html: "fr", og: "fr_FR", dir: "ltr", name: "Français" },
  { id: "ar", html: "ar", og: "ar_SA", dir: "rtl", name: "العربية" },
  { id: "pt-BR", html: "pt-BR", og: "pt_BR", dir: "ltr", name: "Português" },
  { id: "ru", html: "ru", og: "ru_RU", dir: "ltr", name: "Русский" },
  { id: "id", html: "id", og: "id_ID", dir: "ltr", name: "Indonesia" },
  { id: "de", html: "de", og: "de_DE", dir: "ltr", name: "Deutsch" },
  { id: "ja", html: "ja", og: "ja_JP", dir: "ltr", name: "日本語" },
  { id: "tr", html: "tr", og: "tr_TR", dir: "ltr", name: "Türkçe" },
  { id: "ko", html: "ko", og: "ko_KR", dir: "ltr", name: "한국어" },
  { id: "it", html: "it", og: "it_IT", dir: "ltr", name: "Italiano" },
  { id: "vi", html: "vi", og: "vi_VN", dir: "ltr", name: "Tiếng Việt" },
  { id: "pl", html: "pl", og: "pl_PL", dir: "ltr", name: "Polski" },
  { id: "uk", html: "uk", og: "uk_UA", dir: "ltr", name: "Українська" },
  { id: "nl", html: "nl", og: "nl_NL", dir: "ltr", name: "Nederlands" },
  { id: "zh-Hant", html: "zh-Hant", og: "zh_TW", dir: "ltr", name: "繁體中文" },
  { id: "sv", html: "sv", og: "sv_SE", dir: "ltr", name: "Svenska" },
] as const;

export type LocaleId = (typeof locales)[number]["id"];

export const localeIds = locales.map((locale) => locale.id);

export function isLocale(value: string): value is LocaleId {
  return (localeIds as readonly string[]).includes(value);
}

export function localeInfo(id: LocaleId) {
  return locales.find((locale) => locale.id === id) ?? locales[0];
}

/** Home URL for a language. English is `/`. An explicit English choice uses `/en/`. */
export function homePath(id: LocaleId, explicitEnglish = false) {
  if (id === "en") return explicitEnglish ? "/en/" : "/";
  return `/${id}/`;
}

export function markdownPath(id: LocaleId) {
  return id === "en" ? "/index.md" : `/${id}/index.md`;
}

/**
 * Pick a site language from an Accept-Language header or a browser language list.
 * Unknown languages fall back to US English.
 */
export function negotiate(header: string | null | undefined): LocaleId {
  if (!header) return "en";
  const ranked = header
    .split(",")
    .map((part) => {
      const [tag, ...params] = part.trim().split(";");
      const q = params.find((param) => param.trim().startsWith("q="));
      const weight = q ? Number(q.trim().slice(2)) : 1;
      return { tag: tag.trim().toLowerCase(), weight: Number.isFinite(weight) ? weight : 0 };
    })
    .filter((item) => item.tag && item.weight > 0)
    .sort((a, b) => b.weight - a.weight);

  for (const { tag } of ranked) {
    const match = matchTag(tag);
    if (match) return match;
  }
  return "en";
}

function matchTag(tag: string): LocaleId | null {
  if (tag === "*") return null;
  if (tag === "en" || tag.startsWith("en-")) return "en";
  if (tag === "zh" || tag.startsWith("zh-")) {
    if (tag.includes("hant") || /-(tw|hk|mo)\b/.test(tag)) return "zh-Hant";
    return "zh-Hans";
  }
  if (tag === "pt" || tag.startsWith("pt-")) return "pt-BR";
  if (tag === "in" || tag.startsWith("in-")) return "id";
  const primary = tag.split("-")[0];
  return isLocale(primary) ? primary : null;
}
