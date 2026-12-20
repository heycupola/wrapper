// The switch in the footer shows the page's Markdown twin in place: the same
// file a language model reads at /index.md. Nothing is stored; a new page
// starts in the regular view. Without this script the switch is a plain link.
const control = document.querySelector(".view");
const panel = document.querySelector(".markdown");
const main = document.querySelector("main");

if (control && panel && main) {
  const person = control.querySelector('[data-view="person"]');
  const markdown = control.querySelector('[data-view="markdown"]');
  const output = panel.querySelector("pre");
  let loaded = false;
  let request;
  // The view the visitor asked for last. A slow download must not undo a later choice.
  let wanted = false;

  const show = (on) => {
    main.hidden = on;
    panel.hidden = !on;
    for (const [link, current] of [[person, !on], [markdown, on]]) {
      if (current) link.setAttribute("aria-current", "true");
      else link.removeAttribute("aria-current");
    }
  };

  const load = () =>
    (request ??= fetch(markdown.href, { headers: { Accept: "text/markdown" } })
      .then((response) => {
        if (!response.ok) throw new Error(String(response.status));
        return response.text();
      })
      .then((text) => {
        output.textContent = text;
        loaded = true;
      })
      .finally(() => {
        request = undefined;
      }));

  person.addEventListener("click", (event) => {
    event.preventDefault();
    wanted = false;
    show(false);
    scrollTo(0, 0);
  });

  markdown.addEventListener("click", async (event) => {
    // Leave new tabs, new windows and downloads to the link itself.
    if (event.button || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    wanted = true;
    if (!loaded) {
      try {
        await load();
      } catch {
        if (wanted) location.href = markdown.href;
        return;
      }
    }
    if (!wanted) return;
    show(true);
    scrollTo(0, 0);
    // Reading continues in the text, not back at the switch in the footer.
    output.focus({ preventScroll: true });
  });

  // The sections a link points to are hidden in the Markdown view.
  addEventListener("click", (event) => {
    if (!(event.target instanceof Element)) return;
    const link = event.target.closest('a[href^="#"]');
    if (!link || control.contains(link) || link.getAttribute("href") === "#top") return;
    wanted = false;
    if (!panel.hidden) show(false);
  });
}
