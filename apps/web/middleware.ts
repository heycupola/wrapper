import { isLocale, negotiate, type LocaleId } from "./src/i18n/locales";

export const config = {
  matcher: ["/", "/index.html"],
};

function cookieLang(header: string | null): LocaleId | "" {
  const match = header?.match(/(?:^|; )wrapper_lang=([^;]*)/);
  const value = match ? decodeURIComponent(match[1]) : "";
  return isLocale(value) ? value : "";
}

function next() {
  return new Response(null, { headers: { "x-middleware-next": "1" } });
}

export default function middleware(request: Request) {
  const url = new URL(request.url);
  const chosen = cookieLang(request.headers.get("cookie"));
  const lang = chosen || negotiate(request.headers.get("accept-language"));
  if (lang === "en" && chosen !== "en") return next();
  const destination = lang === "en" ? "/en/" : `/${lang}/`;
  return new Response(null, {
    status: 307,
    headers: {
      Location: new URL(destination + url.search + url.hash, url).href,
      Vary: "Accept-Language, Cookie",
      "Cache-Control": "private, no-store",
    },
  });
}
