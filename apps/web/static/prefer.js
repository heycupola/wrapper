// Language choice for the home page. The first visit follows the browser
// language, which follows the operating system. A later choice is kept in
// the wrapper_lang cookie. Unknown languages stay on US English.
(function () {
  var locales = ["en", "zh-Hans", "hi", "es", "fr", "ar", "pt-BR", "ru", "id", "de", "ja", "tr", "ko", "it", "vi", "pl", "uk", "nl", "zh-Hant", "sv"];

  function matchTag(tag) {
    tag = String(tag || "").toLowerCase();
    if (!tag || tag === "*") return null;
    if (tag === "en" || tag.indexOf("en-") === 0) return "en";
    if (tag === "zh" || tag.indexOf("zh-") === 0) {
      if (tag.indexOf("hant") >= 0 || /-(tw|hk|mo)\b/.test(tag)) return "zh-Hant";
      return "zh-Hans";
    }
    if (tag === "pt" || tag.indexOf("pt-") === 0) return "pt-BR";
    if (tag === "in" || tag.indexOf("in-") === 0) return "id";
    var primary = tag.split("-")[0];
    return locales.indexOf(primary) >= 0 ? primary : null;
  }

  function negotiate(list) {
    for (var i = 0; i < list.length; i++) {
      var match = matchTag(list[i]);
      if (match) return match;
    }
    return "en";
  }

  function saved() {
    var match = document.cookie.match(/(?:^|; )wrapper_lang=([^;]*)/);
    var value = match && decodeURIComponent(match[1]);
    return locales.indexOf(value) >= 0 ? value : "";
  }

  function home(lang) {
    return lang === "en" ? "/en/" : "/" + lang + "/";
  }

  document.addEventListener("click", function (event) {
    var link = event.target.closest && event.target.closest("a[data-lang]");
    if (!link) return;
    document.cookie = "wrapper_lang=" + encodeURIComponent(link.getAttribute("data-lang")) + "; Path=/; Max-Age=31536000; SameSite=Lax";
  });

  var path = location.pathname;
  if (path !== "/" && path !== "/index.html") return;
  var lang = saved() || negotiate(navigator.languages && navigator.languages.length ? navigator.languages : [navigator.language]);
  if (lang !== "en") location.replace(home(lang) + location.search + location.hash);
  else if (saved() === "en") location.replace("/en/" + location.search + location.hash);
})();
