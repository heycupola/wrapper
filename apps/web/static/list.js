// The mailing list: the form on the home page, and the pages the emails link
// to. Those carry their token after the #, which no server log records.
const post = (path, data) =>
  fetch(`/api/${path}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(data),
  });

const form = document.querySelector("form[data-list]");
if (form) {
  const button = form.querySelector("button");
  const status = form.querySelector("[role=status]");
  button.disabled = false;
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    button.disabled = true;
    status.textContent = "";
    const data = Object.fromEntries(new FormData(form));
    const response = await post(form.dataset.list, data).catch(() => undefined);
    status.textContent = response?.ok ? form.dataset.done : form.dataset.failed;
    if (response?.ok) form.reset();
    button.disabled = false;
  });
}

// One heading and one line of text. They change once, to the result.
const page = document.querySelector("main[data-list]");
if (page) {
  const heading = page.querySelector("h1");
  const text = page.querySelector("[role=status]");
  const button = page.querySelector("button");
  const leave = page.querySelector("[data-leave]");
  const token = location.hash.slice(1);
  const run = async () => {
    if (button) button.disabled = true;
    const response = token ? await post(page.dataset.list, { token }).catch(() => undefined) : { status: 410 };
    const result = response?.ok ? "done" : response?.status === 410 ? "expired" : "failed";
    [heading.textContent, text.textContent] = page.dataset[result].split("|");
    if (leave && result === "done") leave.href = `/unsubscribe/#${(await response.json()).leave}`;
    if (button) {
      button.hidden = result !== "failed";
      button.disabled = false;
    }
  };
  if (button) button.addEventListener("click", run);
  else run();
}
