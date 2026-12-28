import type { LocaleId } from "./locales";

/** The sign-up form. The emails themselves are in US English. */
type News = {
  title: string;
  lead: string;
  label: string;
  button: string;
  sent: string;
  failed: string;
};

export const news: Record<LocaleId, News> = {
  en: {
    title: "News by email",
    lead: "New releases and the app launch. Nothing else.",
    label: "Email address",
    button: "Sign up",
    sent: "Check your inbox and confirm your address.",
    failed: "That didn’t work. Try again later.",
  },
  "zh-Hans": {
    title: "邮件通知",
    lead: "只在新版本发布和应用上线时发送。",
    label: "邮箱地址",
    button: "订阅",
    sent: "请查看收件箱并确认你的邮箱地址。",
    failed: "未能完成。请稍后再试。",
  },
  hi: {
    title: "ईमेल से खबरें",
    lead: "सिर्फ़ नई रिलीज़ और ऐप के लॉन्च की सूचना।",
    label: "ईमेल पता",
    button: "साइन अप करें",
    sent: "अपना इनबॉक्स देखें और ईमेल पते की पुष्टि करें।",
    failed: "यह नहीं हो सका। बाद में फिर कोशिश करें।",
  },
  es: {
    title: "Novedades por correo",
    lead: "Nuevas versiones y el lanzamiento de la app. Nada más.",
    label: "Correo electrónico",
    button: "Suscribirme",
    sent: "Revisa tu bandeja de entrada y confirma tu dirección.",
    failed: "No ha funcionado. Inténtalo más tarde.",
  },
  fr: {
    title: "Les nouveautés par e-mail",
    lead: "Les nouvelles versions et la sortie de l’app. Rien d’autre.",
    label: "Adresse e-mail",
    button: "S’inscrire",
    sent: "Consultez votre boîte de réception et confirmez votre adresse.",
    failed: "L’inscription a échoué. Réessayez plus tard.",
  },
  ar: {
    title: "الأخبار عبر البريد الإلكتروني",
    lead: "الإصدارات الجديدة وإطلاق التطبيق فقط.",
    label: "البريد الإلكتروني",
    button: "اشترك",
    sent: "افتح بريدك الوارد وأكّد عنوانك.",
    failed: "لم ينجح ذلك. حاول مرة أخرى لاحقًا.",
  },
  "pt-BR": {
    title: "Novidades por e-mail",
    lead: "Novas versões e o lançamento do app. Nada mais.",
    label: "Endereço de e-mail",
    button: "Inscrever-se",
    sent: "Confira sua caixa de entrada e confirme seu endereço.",
    failed: "Não funcionou. Tente de novo mais tarde.",
  },
  ru: {
    title: "Новости по почте",
    lead: "Только новые версии и выход приложения.",
    label: "Адрес эл. почты",
    button: "Подписаться",
    sent: "Проверьте почту и подтвердите адрес.",
    failed: "Не получилось. Повторите попытку позже.",
  },
  id: {
    title: "Kabar lewat email",
    lead: "Rilis baru dan peluncuran aplikasi. Itu saja.",
    label: "Alamat email",
    button: "Daftar",
    sent: "Periksa kotak masuk dan konfirmasi alamat Anda.",
    failed: "Tidak berhasil. Coba lagi nanti.",
  },
  de: {
    title: "Neuigkeiten per E-Mail",
    lead: "Neue Versionen und der Start der App. Sonst nichts.",
    label: "E-Mail-Adresse",
    button: "Anmelden",
    sent: "Öffne dein Postfach und bestätige deine Adresse.",
    failed: "Das hat nicht geklappt. Versuch es später noch einmal.",
  },
  ja: {
    title: "メールでお知らせ",
    lead: "新しいリリースとアプリの公開だけをお知らせします。",
    label: "メールアドレス",
    button: "登録",
    sent: "受信トレイを開いて、メールアドレスを確認してください。",
    failed: "登録できませんでした。後でもう一度お試しください。",
  },
  tr: {
    title: "E-postayla haberler",
    lead: "Yalnızca yeni sürümler ve uygulamanın çıkışı.",
    label: "E-posta adresi",
    button: "Kaydol",
    sent: "Gelen kutunu aç ve adresini onayla.",
    failed: "Olmadı. Daha sonra yeniden dene.",
  },
  ko: {
    title: "이메일 소식",
    lead: "새 릴리스와 앱 출시 소식만 보냅니다.",
    label: "이메일 주소",
    button: "등록",
    sent: "받은편지함에서 이메일 주소를 확인해 주세요.",
    failed: "등록하지 못했습니다. 나중에 다시 시도해 주세요.",
  },
  it: {
    title: "Novità via email",
    lead: "Nuove versioni e l’uscita dell’app. Nient’altro.",
    label: "Indirizzo email",
    button: "Iscriviti",
    sent: "Controlla la posta in arrivo e conferma il tuo indirizzo.",
    failed: "Non ha funzionato. Riprova più tardi.",
  },
  vi: {
    title: "Tin tức qua email",
    lead: "Chỉ có bản phát hành mới và ngày ra mắt ứng dụng.",
    label: "Địa chỉ email",
    button: "Đăng ký",
    sent: "Hãy mở hộp thư đến và xác nhận địa chỉ của bạn.",
    failed: "Không thành công. Hãy thử lại sau.",
  },
  pl: {
    title: "Nowości e-mailem",
    lead: "Nowe wersje i premiera aplikacji. Nic więcej.",
    label: "Adres e-mail",
    button: "Zapisz się",
    sent: "Sprawdź skrzynkę odbiorczą i potwierdź adres.",
    failed: "Nie udało się. Spróbuj ponownie później.",
  },
  uk: {
    title: "Новини поштою",
    lead: "Лише нові версії та вихід застосунку.",
    label: "Адреса ел. пошти",
    button: "Підписатися",
    sent: "Перевірте пошту й підтвердьте адресу.",
    failed: "Не вдалося. Спробуйте ще раз пізніше.",
  },
  nl: {
    title: "Nieuws per e-mail",
    lead: "Nieuwe versies en de lancering van de app. Verder niets.",
    label: "E-mailadres",
    button: "Aanmelden",
    sent: "Open je inbox en bevestig je adres.",
    failed: "Dat is niet gelukt. Probeer het later opnieuw.",
  },
  "zh-Hant": {
    title: "電子郵件通知",
    lead: "只在新版本發布和 App 上線時寄送。",
    label: "電子郵件地址",
    button: "訂閱",
    sent: "請查看收件匣並確認你的電子郵件地址。",
    failed: "未能完成。請稍後再試。",
  },
  sv: {
    title: "Nyheter via e-post",
    lead: "Nya versioner och appens lansering. Inget annat.",
    label: "E-postadress",
    button: "Anmäl dig",
    sent: "Öppna inkorgen och bekräfta din adress.",
    failed: "Det gick inte. Försök igen senare.",
  },
};
