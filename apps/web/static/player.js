// Two renderings of one prerecorded terminal. No shell, network or user input.
export function terminalPlayer(figure) {
  const computer = [...figure.querySelectorAll(".shell .example")];
  const phone = [...figure.querySelectorAll(".phone-screen .example")];
  const keys = new Map([...figure.querySelectorAll("[data-letter]")].map(key => [key.dataset.letter, key]));
  const player = figure.querySelector(".player");
  const playback = player.querySelector(".playback");
  const previous = player.querySelector(".previous");
  const next = player.querySelector(".next");
  const caption = player.querySelector("#caption");
  const transcript = figure.querySelector("#transcript-label");
  const motion = matchMedia("(prefers-reduced-motion: reduce)");
  let index = 0;
  let typed = 0;
  let pressed;
  let timer;
  let visible = false;
  let playing = !motion.matches;
  let sequence = playing;

  // Pause the clock, including between keystrokes, when the demo leaves view.
  function schedule() {
    clearTimeout(timer);
    if (!playing || !visible || document.hidden) return;
    const initial = computer[index].dataset.reply ? 1500 : 3400;
    const delays = { pending: typed ? 125 : initial, enter: 300, working: 1350, result: 3400 };
    timer = setTimeout(advance, delays[figure.dataset.frame]);
  }

  const ui = JSON.parse(document.getElementById("ui-copy")?.textContent || "{}");

  function controls() {
    // Pausing during the tour's result frame must still offer Resume.
    const finished = !sequence && figure.dataset.frame === "result";
    const action = playing ? "pause" : finished ? "again" : "play";
    const labels = motion.matches
      ? { play: ui.showOutcome || "Show outcome", again: ui.showPrompt || "Show prompt" }
      : {
          play: ui.play || "Play demo",
          pause: ui.pause || "Pause demo",
          again: ui.again || "Replay example",
        };
    if (playback.title !== labels[action]) {
      player.dataset.action = action;
      playback.title = labels[action];
      playback.setAttribute("aria-label", labels[action]);
    }
    schedule();
  }

  function render(frame, letter) {
    const story = computer[index];
    const reply = story.dataset.reply || "";
    pressed?.classList.remove("pressed");
    pressed = keys.get(letter);
    pressed?.classList.add("pressed");
    figure.dataset.frame = frame;
    for (const screen of [story, phone[index]]) {
      const line = screen.querySelector("[data-typed]");
      if (line) line.textContent = reply.slice(0, typed);
    }
    if (frame === "result" && !sequence) playing = false;
    // Only announce whole prompts and outcomes, never individual characters.
    if ((frame === "pending" && !typed) || frame === "result") {
      transcript.textContent = `${story.dataset.caption}. ${story.innerText}`;
    }
    controls();
  }

  function load(position) {
    index = (position + computer.length) % computer.length;
    typed = 0;
    computer.forEach((story, i) => {
      story.hidden = phone[i].hidden = i !== index;
    });
    const { caption: title, program } = computer[index].dataset;
    caption.textContent = title;
    previous.title = computer.at(index - 1).dataset.caption;
    next.title = computer[(index + 1) % computer.length].dataset.caption;
    figure.querySelector("[data-program-name]").textContent = program;
    render("pending");
  }

  function advance() {
    const reply = computer[index].dataset.reply || "";
    switch (figure.dataset.frame) {
      case "pending":
        if (typed < reply.length) {
          typed++;
          render("pending", reply[typed - 1]);
        } else {
          render("enter", "enter");
        }
        break;
      case "enter":
        render("working");
        break;
      case "working":
        render("result");
        break;
      case "result":
        // Play the set once, then rest on the original prompt.
        if (index === computer.length - 1) playing = false;
        load(index + 1);
        break;
    }
  }

  function select(step) {
    sequence = false;
    playing = !motion.matches;
    transcript.setAttribute("aria-live", "polite");
    load(index + step);
  }

  playback.addEventListener("click", () => {
    if (player.dataset.action === "again") return select(0);
    if (motion.matches) {
      transcript.setAttribute("aria-live", "polite");
      typed = computer[index].dataset.reply?.length || 0;
      return render("result");
    }
    playing = !playing;
    controls();
  });
  previous.addEventListener("click", () => select(-1));
  next.addEventListener("click", () => select(1));
  player.addEventListener("keydown", event => {
    if (event.altKey || event.metaKey || event.ctrlKey) return;
    if (event.key === "ArrowLeft") select(-1);
    else if (event.key === "ArrowRight") select(1);
    else return;
    event.preventDefault();
  });
  motion.addEventListener("change", () => {
    sequence = false;
    playing = false;
    load(index);
  });
  document.addEventListener("visibilitychange", schedule);
  new IntersectionObserver(([entry]) => {
    visible = entry.intersectionRatio >= .3;
    schedule();
  }, { threshold: .3 }).observe(figure);
  player.hidden = false;
  load(0);

  // The shortcut lesson can borrow these screens. A view-only guest can't
  // answer the prompt; enabling typing plays exactly one response.
  return function setAccess(state) {
    player.hidden = state !== "owner";
    transcript.setAttribute("aria-live", "off");
    sequence = false;
    playing = state === "type" && !motion.matches;
    load(index);
    if (state === "type" && motion.matches) {
      typed = computer[index].dataset.reply?.length || 0;
      render("result");
    }
  };
}
