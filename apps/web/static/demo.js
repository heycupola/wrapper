// Loads the player with this file's own `?v=`, so that both come from one release.
const { terminalPlayer } = await import(`./player.js${new URL(import.meta.url).search}`);

const ui = JSON.parse(document.getElementById("ui-copy")?.textContent || "{}");
const say = (key, fallback) => ui[key] || fallback;
const hero = document.querySelector(".hero");
const setAccess = terminalPlayer(hero.querySelector("#demo"));
const guest = hero.querySelector(".guest-caption");
const practice = document.querySelector("#practice");
const board = practice.querySelector(".board");
const keys = [...board.querySelectorAll("button")];
const session = practice.querySelector("#session");
const feedback = practice.querySelector("#feedback");
const reset = practice.querySelector("#reset");
const share = practice.querySelector('[data-action="s"]');
const write = practice.querySelector('[data-action="w"]');
const stop = practice.querySelector('[data-action="u"]');
const allowTyping = write.firstElementChild.textContent;
const platform = navigator.userAgentData?.platform || navigator.platform || navigator.userAgent;
const apple = /mac|iphone|ipad|ipod|ios/i.test(platform);
// iPadOS can identify as a Mac and Android as Linux.
const mobile = /android|iphone|ipad|ipod|ios/i.test(`${platform} ${navigator.userAgent}`)
  || (apple && navigator.maxTouchPoints > 1);
const layout = apple ? "mac" : /win/i.test(platform) ? "win" : "linux";
const names = { mac: "macOS", win: "Windows", linux: "Linux" };
const computers = ui.computers || { mac: "MacBook Pro", win: "Windows · WSL 2", linux: "Linux laptop" };
const systems = hero.querySelector(".systems");

function selectSystem(os) {
  systems.querySelector(`[value="${os}"]`).checked = true;
  hero.dataset.os = practice.dataset.layout = os;
  practice.querySelector("#layout").textContent = (ui.keyboard || " · {name} keyboard").replace("{name}", names[os]);
  for (const label of hero.querySelectorAll("[data-host-name]")) label.textContent = computers[os];
}
selectSystem(layout);
systems.addEventListener("change", event => selectSystem(event.target.value));

const directions = {
  private: mobile
    ? say("dirPrivateTouch", "Tap Ctrl, then \\ (backslash), then S to share with a guest.")
    : say("dirPrivate", "Hold Ctrl and press \\ (backslash). Release both keys, then press S to share with a guest."),
  watch: mobile
    ? say("dirWatchTouch", "Tap Ctrl, then \\ and then W to let your guest type.")
    : say("dirWatch", "Press Ctrl + \\, release both keys, then press W to let your guest type."),
  type: say("dirType", "Use Ctrl + \\ then W for view only, or Ctrl + \\ then U to stop sharing."),
};

function resetKeys(message = directions[practice.dataset.session]) {
  delete practice.dataset.prefix;
  feedback.textContent = message;
}

// The exercise starts with a private session. Until the first shortcut,
// the examples above show an already paired owner, not a guest.
function show(state, title, message) {
  const focus = document.activeElement;
  const owner = state === "owner";
  practice.dataset.session = owner ? "private" : state;
  share.hidden = practice.dataset.session !== "private";
  write.hidden = stop.hidden = !share.hidden;
  write.firstElementChild.textContent = state === "type" ? say("viewOnly", "View only") : allowTyping;
  session.textContent = title;
  reset.hidden = guest.hidden = owner;
  resetKeys(message);
  if (state !== hero.dataset.session) {
    hero.dataset.session = state;
    const status = state === "private" ? "local" : `shared • ${state === "type" ? "rw" : "view"}`;
    hero.querySelector("[data-window-name]").textContent = `wrapper • host • 4J8K2P • ${status}`;
    guest.querySelector("span").textContent = owner ? "" : title;
    setAccess(state);
  }
  if (owner && guest.contains(focus)) {
    hero.querySelector(".playback").focus({ preventScroll: true });
  } else if (focus?.hidden && practice.contains(focus)) {
    (share.hidden ? write : share).focus({ preventScroll: true });
  }
}

const resetPractice = () => show("owner", say("privateTitle", "This session is private."));
reset.addEventListener("click", resetPractice);
guest.querySelector("button").addEventListener("click", resetPractice);
resetPractice();
practice.hidden = false;

function press(cap) {
  cap.classList.add("down");
  setTimeout(() => cap.classList.remove("down"), 200);
}

function run(key) {
  const state = practice.dataset.session;
  press(board.querySelector(`[data-key="${key}"]`));
  if (key === "s") {
    if (state === "private") show("watch", say("watchTitle", "Your guest can watch."));
    else resetKeys(say("already", "Already shared. Press Ctrl + \\ then U to disconnect your guest."));
  } else if (state === "private") {
    resetKeys(say("notYet", "Nothing is shared yet. Start with Ctrl + \\ then S."));
  } else if (key === "u") {
    show("private", say("stoppedTitle", "Sharing stopped."), say("stopped", "Your guest is disconnected. The terminal keeps running on your computer."));
  } else if (state === "watch") {
    show("type", say("typeTitle", "Your guest can type."));
  } else {
    show("watch", say("viewOnlyTitle", "Back to view only."));
  }
}

// A complete shortcut is also a one-click alternative for touch and non-US layouts.
for (const action of [share, write, stop]) {
  action.addEventListener("click", () => {
    press(board.querySelector(".ctrl"));
    press(board.querySelector(".prefix"));
    run(action.dataset.action);
  });
}

function arm(physical = false) {
  practice.dataset.prefix = "armed";
  if (practice.dataset.session === "private") {
    feedback.textContent = physical
      ? say("releaseShare", "Release both keys. Press S to share with your guest.")
      : say("tapShare", "Now tap S to share with your guest.");
  } else {
    const input = practice.dataset.session === "type"
      ? say("returnView", "return to view only")
      : say("allowTyping", "allow typing");
    const template = physical
      ? say("releaseChoice", "Release both keys. Press W to {action}, or U to stop sharing.")
      : say("tapChoice", "Now tap W to {action}, or U to stop sharing.");
    feedback.textContent = template.replace("{action}", input);
  }
}

function tap(key) {
  const prefix = practice.dataset.prefix;
  if (key === "escape") return resetKeys();
  if (key === "/") return resetKeys(say("slash", "That’s a forward slash (/). Press Ctrl with backslash (\\), then release both."));
  if (key === "control") {
    if (prefix) return resetKeys();
    practice.dataset.prefix = "control";
    feedback.textContent = say("ctrlHeld", "Ctrl is held. Press the backslash key (\\) next.");
  } else if (key === "backslash" && prefix === "control") {
    arm();
  } else if (prefix === "armed" && ["s", "w", "u"].includes(key)) {
    run(key);
  } else {
    resetKeys(prefix === "armed"
      ? say("canceled", "Shortcut canceled. Press Ctrl + \\ to try again.")
      : say("startChord", "Start with Ctrl + \\ (backslash). Release both keys before pressing the letter."));
  }
}

// Single tab stop. Include only visible keys, in visual order on the small deck.
for (const cap of keys) cap.tabIndex = cap.classList.contains("ctrl") ? 0 : -1;
board.addEventListener("click", event => {
  const cap = event.target.closest("button");
  if (cap) tap(cap.dataset.key);
});
board.addEventListener("keydown", event => {
  if (event.metaKey || event.ctrlKey || event.altKey || !["ArrowLeft", "ArrowRight"].includes(event.key)) return;
  event.preventDefault();
  const visible = keys.filter(cap => cap.offsetWidth)
    .sort((a, b) => a.offsetTop - b.offsetTop || a.offsetLeft - b.offsetLeft);
  const step = event.key === "ArrowLeft" ? -1 : 1;
  visible[(visible.indexOf(event.target) + step + visible.length) % visible.length].focus();
});

// Let people try the visible exercise without a click. Don't intercept keys
// when the lesson isn't in view, or when someone is using another control.
function inView() {
  const rect = practice.getBoundingClientRect();
  // A hidden lesson has no box, for example while the page is shown as Markdown.
  if (!rect.height) return false;
  return Math.min(rect.bottom, innerHeight) - Math.max(rect.top, 0) >= .35 * Math.min(rect.height, innerHeight);
}
document.addEventListener("keydown", event => {
  if (event.defaultPrevented || event.repeat || event.isComposing || event.metaKey) return;
  if (event.target !== document.body && !practice.contains(event.target)) return;
  if (event.target.isContentEditable || !inView()) return;
  const key = event.key.toLowerCase();
  if (key === "escape") return cancelPrefix();
  // Match the produced character, not the US key position (e.g. Turkish Q).
  // Option can produce \ on macOS. On Windows a bare AltGr reports Ctrl+Alt.
  if (event.ctrlKey && (key === "\\" || key === "\x1c") && (apple || !event.altKey)) {
    event.preventDefault();
    arm(true);
    return;
  }
  if (key === "/" && event.ctrlKey && !event.altKey) return tap(key);
  if (event.ctrlKey || event.altKey || key.length !== 1 || key === " ") return;
  if (practice.dataset.prefix === "armed") {
    event.preventDefault();
    tap(key);
  } else if (key === "\\" && practice.dataset.prefix === "control") {
    arm();
  } else if (practice.contains(event.target) && ["s", "w", "u", "\\", "/"].includes(key)) {
    tap(key);
  }
});
function cancelPrefix() {
  if (practice.dataset.prefix) resetKeys();
}
window.addEventListener("blur", cancelPrefix);
document.addEventListener("focusin", event => {
  if (!practice.contains(event.target)) cancelPrefix();
});
document.addEventListener("scroll", () => {
  if (practice.dataset.prefix && !inView()) cancelPrefix();
}, { passive: true });

for (const button of document.querySelectorAll(".copy")) {
  const code = button.previousElementSibling;
  const status = button.nextElementSibling;
  let timer;
  button.hidden = false;
  button.addEventListener("click", async () => {
    clearTimeout(timer);
    button.classList.remove("copied");
    try {
      await navigator.clipboard.writeText(code.textContent);
      button.classList.add("copied");
      status.textContent = say("copied", "Copied");
    } catch {
      code.focus();
      getSelection()?.selectAllChildren(code);
      status.textContent = say("selected", "Selected · {keys} to copy").replace("{keys}", apple ? "⌘C" : "Ctrl+C");
    }
    timer = setTimeout(() => {
      status.textContent = "";
      button.classList.remove("copied");
    }, 2300);
  });
}
