//! The synchronized screen of GATEWAY.md section 5.2: a terminal in memory,
//! numbered copies of what it shows, and the output that turns one copy into
//! the next. The owner's terminal never sees any of this.

use crate::size::Size;
use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Row as GridRow};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell as GridCell, Flags};
use alacritty_terminal::term::{Config, Osc52, Term, TermMode};
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor, Processor, StdSyncHandler};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Lines kept above the normal screen.
pub const HISTORY_LINES: usize = 5_000;
/// Output handled at once. Every line needs a byte, so no line can leave the
/// engine's own history before it was collected.
const SLICE: usize = 4096;
/// Lines sent along with one screen; more are left for `screen.history`.
const SCROLL_LINES: u64 = 100;
/// Combining marks kept per cell. A program can pile up any number.
const MAX_MARKS: usize = 16;
const MAX_LINK: usize = 2048;
const MAX_TITLE: usize = 256;
const MAX_CLIPBOARD: usize = 32 * 1024;

const STYLES: Flags = Flags::INVERSE
    .union(Flags::BOLD_ITALIC)
    .union(Flags::DIM)
    .union(Flags::HIDDEN)
    .union(Flags::STRIKEOUT)
    .union(Flags::ALL_UNDERLINES);
/// What makes an empty cell visible.
const VISIBLE_ON_BLANK: Flags = Flags::INVERSE
    .union(Flags::STRIKEOUT)
    .union(Flags::ALL_UNDERLINES);

/// Modes a device follows, with the numbers that switch them.
const MODES: [(TermMode, u16); 9] = [
    (TermMode::APP_CURSOR, 1),
    (TermMode::MOUSE_REPORT_CLICK, 1000),
    (TermMode::MOUSE_DRAG, 1002),
    (TermMode::MOUSE_MOTION, 1003),
    (TermMode::FOCUS_IN_OUT, 1004),
    (TermMode::UTF8_MOUSE, 1005),
    (TermMode::SGR_MOUSE, 1006),
    (TermMode::ALTERNATE_SCROLL, 1007),
    (TermMode::BRACKETED_PASTE, 2004),
];

#[derive(Clone, Debug, Default, PartialEq)]
struct Extra {
    marks: Vec<char>,
    underline: Option<Color>,
    link: Option<(String, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Narrow,
    Wide,
    /// The second column of a wide character.
    Tail,
}

#[derive(Clone, Debug, PartialEq)]
struct Cell {
    c: char,
    kind: Kind,
    fg: Color,
    bg: Color,
    flags: Flags,
    extra: Option<Arc<Extra>>,
}

const DEFAULT_FG: Color = Color::Named(NamedColor::Foreground);
const DEFAULT_BG: Color = Color::Named(NamedColor::Background);
const BLANK: Cell = Cell {
    c: ' ',
    kind: Kind::Narrow,
    fg: DEFAULT_FG,
    bg: DEFAULT_BG,
    flags: Flags::empty(),
    extra: None,
};

impl Cell {
    fn new(cell: &GridCell) -> Cell {
        let kind = if cell.flags.contains(Flags::WIDE_CHAR) {
            Kind::Wide
        } else if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
            Kind::Tail
        } else {
            Kind::Narrow
        };
        let mut flags = cell.flags & STYLES;
        let c = if cell.c == '\t' { ' ' } else { cell.c };
        let extra = cell.extra.as_ref().and_then(|_| {
            let extra = Extra {
                marks: cell
                    .zerowidth()
                    .map(|marks| marks.iter().copied().take(MAX_MARKS).collect())
                    .unwrap_or_default(),
                underline: cell
                    .underline_color()
                    .filter(|_| flags.intersects(Flags::ALL_UNDERLINES)),
                link: cell
                    .hyperlink()
                    .filter(|l| l.uri().len() <= MAX_LINK && l.id().len() <= MAX_LINK)
                    .map(|l| (l.id().to_owned(), l.uri().to_owned())),
            };
            (extra != Extra::default()).then(|| Arc::new(extra))
        });
        let mut fg = cell.fg;
        // Styles nobody can see on a space would only cost bytes.
        if c == ' ' && extra.is_none() && !flags.intersects(VISIBLE_ON_BLANK) {
            (fg, flags) = (DEFAULT_FG, Flags::empty());
        }
        Cell {
            c,
            kind,
            fg,
            bg: cell.bg,
            flags,
            extra,
        }
    }

    fn same_style(&self, other: &Cell) -> bool {
        self.fg == other.fg
            && self.bg == other.bg
            && self.flags == other.flags
            && self.underline() == other.underline()
            && self.link() == other.link()
    }

    fn marks(&self) -> &[char] {
        self.extra.as_ref().map_or(&[], |e| &e.marks)
    }

    fn underline(&self) -> Option<Color> {
        self.extra.as_ref().and_then(|e| e.underline)
    }

    fn link(&self) -> Option<&(String, String)> {
        self.extra.as_ref().and_then(|e| e.link.as_ref())
    }

    /// Terminals disagree about the width of these, so the cursor is placed
    /// again after them.
    fn uncertain(&self) -> bool {
        self.kind != Kind::Narrow
            || !self.marks().is_empty()
            || matches!(self.c, '\u{2600}'..='\u{27BF}' | '\u{E000}'..='\u{F8FF}' | '\u{1F000}'..)
    }

    /// Whether `next` may be drawn as one picture with this cell: joined
    /// emoji, skin tones, and flags.
    fn joins(&self, next: &Cell) -> bool {
        let regional = |c| matches!(c, '\u{1F1E6}'..='\u{1F1FF}');
        if next.c == ' ' || !self.same_style(next) {
            return false;
        }
        self.marks().last() == Some(&'\u{200D}')
            || matches!(next.c, '\u{1F3FB}'..='\u{1F3FF}')
            || regional(self.c) && regional(next.c)
    }
}

/// One row of the grid. Inserting and deleting can cut a wide character in
/// two; nothing can draw a half, so it counts as empty.
fn read_row(row: &GridRow<GridCell>, cells: &mut Vec<Cell>) {
    cells.clear();
    cells.extend((0..row.len()).map(|col| Cell::new(&row[Column(col)])));
    for col in 0..cells.len() {
        let whole = match cells[col].kind {
            Kind::Narrow => true,
            Kind::Wide => cells.get(col + 1).is_some_and(|c| c.kind == Kind::Tail),
            Kind::Tail => col > 0 && cells[col - 1].kind == Kind::Wide,
        };
        if !whole {
            cells[col] = Cell {
                bg: cells[col].bg,
                ..BLANK
            };
        }
    }
}

type Row = Arc<Vec<Cell>>;

/// What a terminal shows at one moment.
#[derive(Clone, Debug)]
pub struct Screen {
    pub seq: u64,
    pub size: Size,
    /// Lines that have left the top of the normal screen.
    pub top: u64,
    rows: Vec<Row>,
    /// Column and row, from 0.
    cursor: (usize, usize),
    cursor_visible: bool,
    shape: (CursorShape, bool),
    pub(crate) modes: TermMode,
    title: Option<String>,
    bells: u64,
    copies: u64,
    clears: u64,
}

impl Screen {
    pub fn cursor(&self) -> (usize, usize) {
        self.cursor
    }

    pub fn cursor_visible(&self) -> bool {
        self.cursor_visible
    }

    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// The character at `col`, `row`, if there is such a cell.
    pub fn char_at(&self, col: usize, row: usize) -> Option<char> {
        Some(self.rows.get(row)?.get(col)?.c)
    }

    /// The rows as text, without spaces at the end.
    pub fn text(&self) -> Vec<String> {
        self.rows
            .iter()
            .map(|row| {
                let mut line = String::new();
                for cell in row.iter().filter(|c| c.kind != Kind::Tail) {
                    line.push(cell.c);
                    line.extend(cell.marks());
                }
                line.truncate(line.trim_end_matches(' ').len());
                line
            })
            .collect()
    }

    /// Puts a dimmed character over the screen and the cursor behind it.
    pub fn overlay(&mut self, col: usize, row: usize, c: char) {
        if let Some(cell) = self
            .rows
            .get_mut(row)
            .and_then(|row| Arc::make_mut(row).get_mut(col))
        {
            cell.c = c;
            cell.kind = Kind::Narrow;
            cell.extra = None;
            cell.flags = (cell.flags - Flags::INVERSE) | Flags::DIM;
            self.cursor = (col + 1, row);
        }
    }

    /// Lays one line of text over the first row.
    pub fn banner(&mut self, text: &str) {
        if let Some(row) = self.rows.first_mut() {
            let mut text = text.chars();
            let cells = (0..row.len()).map(|_| Cell {
                c: text.next().unwrap_or(' '),
                flags: Flags::INVERSE,
                ..BLANK
            });
            *row = Arc::new(cells.collect());
        }
    }

    /// As if everything on it had been erased and the cursor moved away.
    pub fn wipe(&mut self) {
        let row = Arc::new(vec![BLANK; self.rows.first().map_or(0, |r| r.len())]);
        self.rows.fill(row);
        self.cursor = (usize::MAX, usize::MAX);
    }

    /// Output that ends this screen: plain modes and a free line below it.
    pub fn leave(&self) -> String {
        let mut p = Painter::default();
        if self.alternate() {
            p.out.push_str("\x1b[?1049l");
        } else {
            let filled = |row: &Row| row.iter().any(|c| *c != BLANK);
            let last = self.rows.iter().rposition(filled).unwrap_or(0);
            p.move_to(0, last.max(self.cursor.1.min(self.rows.len())));
        }
        for (_, number) in MODES.iter().filter(|(flag, _)| self.modes.contains(*flag)) {
            if *number != 1007 {
                let _ = write!(p.out, "\x1b[?{number}l");
            }
        }
        p.out.push_str("\x1b>\x1b[=0;1u\x1b[0 q\x1b[?25h\x1b[m\r\n");
        p.out
    }

    /// The same picture: a device that shows one needs nothing for the other.
    pub fn same(&self, other: &Screen) -> bool {
        self.size == other.size
            && self.top == other.top
            && self.cursor == other.cursor
            && self.cursor_visible == other.cursor_visible
            && self.shape == other.shape
            && self.modes == other.modes
            && self.title == other.title
            && (self.bells, self.copies, self.clears) == (other.bells, other.copies, other.clears)
            && self
                .rows
                .iter()
                .zip(&other.rows)
                .all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
    }

    pub fn alternate(&self) -> bool {
        self.modes.contains(TermMode::ALT_SCREEN)
    }
}

/// Output that puts `lines` into the scrollback of a terminal of `size` and
/// leaves its screen empty.
pub fn insert(lines: &[&str], size: Size) -> String {
    let height = size.screen_lines();
    let mut p = Painter::default();
    p.out.push_str("\x1b[m\x1b[H\x1b[J");
    p.scroll(&mut vec![None; height], lines);
    p.out
}

/// Output that leads from one screen to another.
#[derive(Debug)]
pub struct Update {
    pub data: String,
    /// The screen it starts from does not matter.
    pub complete: bool,
    /// Lines `data` moves into the scrollback.
    pub scrolled: u64,
}

#[derive(Clone, Default)]
struct Events(Arc<Mutex<Vec<Event>>>);

impl EventListener for Events {
    fn send_event(&self, event: Event) {
        // Questions of the program (`PtyWrite` and the like) are for the
        // owner's terminal, which sees them too and answers.
        if matches!(
            event,
            Event::Bell | Event::Title(_) | Event::ResetTitle | Event::ClipboardStore(..)
        ) && let Ok(mut events) = self.0.lock()
        {
            events.push(event);
        }
    }
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }

    fn screen_lines(&self) -> usize {
        usize::from(self.rows).max(1)
    }

    fn columns(&self) -> usize {
        usize::from(self.cols).max(alacritty_terminal::term::MIN_COLUMNS)
    }
}

pub struct Terminal {
    term: Term<Events>,
    parser: Processor<StdSyncHandler>,
    events: Events,
    splitter: Splitter,
    size: Size,
    /// Lines above the normal screen, encoded: `history[0]` is line `first`.
    history: VecDeque<Arc<str>>,
    top: u64,
    rows: Vec<Row>,
    /// Scratch space for one row.
    cells: Vec<Cell>,
    title: Option<String>,
    bells: u64,
    copies: u64,
    copied: String,
    clears: u64,
}

impl Terminal {
    pub fn new(size: Size) -> Terminal {
        let events = Events::default();
        let config = Config {
            scrolling_history: SLICE,
            kitty_keyboard: true,
            osc52: Osc52::OnlyCopy,
            ..Config::default()
        };
        Terminal {
            term: Term::new(config, &size, events.clone()),
            parser: Processor::new(),
            events,
            splitter: Splitter::default(),
            size,
            history: VecDeque::new(),
            top: 0,
            rows: Vec::new(),
            cells: Vec::new(),
            title: None,
            bells: 0,
            copies: 0,
            copied: String::new(),
            clears: 0,
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        for slice in bytes.chunks(SLICE) {
            let mut from = 0;
            while let Some((start, end, clear)) = self.splitter.next(slice, from) {
                self.advance(&slice[from..start]);
                self.advance(&slice[start..end]);
                if clear {
                    self.clears += 1;
                    self.history.clear();
                }
                from = end;
            }
            self.advance(&slice[from..]);
        }
    }

    fn advance(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.parser.advance(&mut self.term, bytes);
        self.collect();
    }

    /// When a synchronized update (mode 2026) that is still open runs out.
    pub fn deadline(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    /// Shows what an update that never closed has drawn so far.
    pub fn expire(&mut self, now: Instant) {
        if self.deadline().is_some_and(|at| at <= now) {
            self.parser.stop_sync(&mut self.term);
            self.collect();
        }
    }

    pub fn resize(&mut self, size: Size) {
        if size != self.size {
            self.size = size;
            self.term.resize(size);
            self.collect();
        }
    }

    /// Moves lines and events out of the engine.
    fn collect(&mut self) {
        let grid = self.term.grid();
        let lines = grid.history_size();
        if lines > 0 {
            for n in (1..=lines).rev() {
                self.top += 1;
                if n > HISTORY_LINES {
                    continue;
                }
                read_row(&grid[Line(-(n as i32))], &mut self.cells);
                if self.history.len() == HISTORY_LINES {
                    self.history.pop_front();
                }
                self.history.push_back(encode_line(&self.cells).into());
            }
            self.term.grid_mut().clear_history();
        }
        let events = match self.events.0.lock() {
            Ok(mut events) if !events.is_empty() => std::mem::take(&mut *events),
            _ => return,
        };
        for event in events {
            match event {
                Event::Bell => self.bells += 1,
                Event::Title(title) => {
                    self.title = Some(
                        title
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(MAX_TITLE)
                            .collect(),
                    );
                }
                Event::ResetTitle => self.title = None,
                Event::ClipboardStore(_, text) if text.len() <= MAX_CLIPBOARD => {
                    self.copies += 1;
                    self.copied = text;
                }
                _ => {}
            }
        }
    }

    /// The oldest line `history` still has.
    pub fn first(&self) -> u64 {
        self.top - self.history.len() as u64
    }

    /// Up to `count` lines before line `before`: the number of the first one,
    /// and the lines, each with its own colors.
    pub fn history(&self, before: u64, count: u64) -> (u64, impl Iterator<Item = &str>) {
        let end = before.clamp(self.first(), self.top);
        let from = end.saturating_sub(count).max(self.first());
        let skip = (from - self.first()) as usize;
        let lines = self.history.iter().skip(skip).map(|line| &**line);
        (from, lines.take((end - from) as usize))
    }

    fn line(&self, number: u64) -> Option<&Arc<str>> {
        self.history
            .get(usize::try_from(number.checked_sub(self.first())?).ok()?)
    }

    pub fn screen(&mut self, seq: u64) -> Screen {
        let grid = self.term.grid();
        let lines = grid.screen_lines();
        self.rows.truncate(lines);
        for line in 0..lines {
            read_row(&grid[Line(line as i32)], &mut self.cells);
            // Rows that did not change stay shared between screens.
            match self.rows.get_mut(line) {
                Some(row) if **row == self.cells => {}
                Some(row) => *row = Arc::new(self.cells.clone()),
                None => self.rows.push(Arc::new(self.cells.clone())),
            }
        }
        let point = grid.cursor.point;
        let modes = *self.term.mode();
        let style = self.term.cursor_style();
        Screen {
            seq,
            size: self.size,
            top: self.top,
            rows: self.rows.clone(),
            cursor: (point.column.0, point.line.0.max(0) as usize),
            cursor_visible: modes.contains(TermMode::SHOW_CURSOR),
            shape: (style.shape, style.blinking),
            modes: modes - TermMode::SHOW_CURSOR,
            title: self.title.clone(),
            bells: self.bells,
            copies: self.copies,
            clears: self.clears,
        }
    }

    /// Output for a terminal that shows `base` and should show `to`, which
    /// must be this terminal's latest screen.
    pub fn update(&self, base: Option<&Screen>, to: &Screen) -> Update {
        let base = base.filter(|b| b.size == to.size);
        let mut p = Painter::default();
        let blank = || vec![None; to.rows.len()];
        let mut shown: Vec<Option<&Row>>;
        let mut scrolled = 0;
        if let Some(base) = base {
            shown = base.rows.iter().map(Some).collect();
            let mut from = base.top;
            if base.alternate() && !to.alternate() {
                // Nobody knows what is left on the screen below.
                p.out.push_str("\x1b[?1049l\x1b[H\x1b[J");
                shown = blank();
            }
            if to.clears != base.clears {
                if to.alternate() {
                    p.out.push_str("\x1b[3J");
                } else {
                    p.out.push_str("\x1b[H\x1b[J\x1b[3J");
                    shown = blank();
                }
                from = from.max(self.first());
            }
            let lines = to.top.saturating_sub(from);
            let limit = SCROLL_LINES.max(u64::from(to.size.rows));
            let on_main = !(base.alternate() && to.alternate());
            if lines > 0 && lines <= limit && on_main && from >= self.first() {
                let lines: Vec<_> = (from..to.top)
                    .map(|n| self.line(n).map_or("", |line| &**line))
                    .collect();
                p.scroll(&mut shown, &lines);
                scrolled = lines.len() as u64;
            }
            if to.alternate() && !base.alternate() {
                p.out.push_str("\x1b[?1049h\x1b[H\x1b[J");
                p.place = None;
                shown = blank();
            }
        } else {
            // Ends whatever an interrupted stream left open.
            p.out
                .push_str("\x18\x1b[?1049l\x1b[?6l\x1b[4l\x1b[?7h\x1b[r\x1b(B\x0f\x1b[m");
            if to.alternate() {
                p.out.push_str("\x1b[?1049h");
            }
            p.out.push_str("\x1b[H\x1b[J");
            shown = blank();
        }
        for (n, row) in to.rows.iter().enumerate() {
            p.row(n, shown.get(n).copied().flatten().map(|r| &r[..]), row);
        }
        p.finish(base, to);
        if base.is_some_and(|b| b.copies != to.copies) {
            use base64::{Engine, engine::general_purpose::STANDARD};
            let text = STANDARD.encode(&self.copied);
            let _ = write!(p.out, "\x1b]52;c;{text}\x1b\\");
        }
        Update {
            data: p.out,
            complete: base.is_none(),
            scrolled,
        }
    }
}

/// Writes rows with as few bytes as is simple.
#[derive(Default)]
struct Painter {
    out: String,
    /// Where the device's cursor is, when that is certain.
    place: Option<(usize, usize)>,
    style: Option<Cell>,
}

impl Painter {
    fn move_to(&mut self, col: usize, row: usize) {
        if self.place == Some((col, row)) {
            return;
        }
        let _ = match (col, row) {
            (0, 0) => write!(self.out, "\x1b[H"),
            (0, row) => write!(self.out, "\x1b[{}H", row + 1),
            (col, row) => write!(self.out, "\x1b[{};{}H", row + 1, col + 1),
        };
        self.place = Some((col, row));
    }

    /// Whether a blank looks the same in the style that is on already.
    fn blends(&self, cell: &Cell) -> bool {
        let on = self.style.as_ref().unwrap_or(&BLANK);
        cell.c == ' '
            && cell.extra.is_none()
            && cell.flags.is_empty()
            && cell.bg == on.bg
            && !on.flags.intersects(VISIBLE_ON_BLANK)
            && on.link().is_none()
    }

    fn style(&mut self, cell: &Cell) {
        if self
            .style
            .as_ref()
            .map_or(cell.same_style(&BLANK), |s| s.same_style(cell))
        {
            return;
        }
        let link = self.style.as_ref().and_then(Cell::link).cloned();
        if link.as_ref() != cell.link() {
            match cell.link() {
                Some((id, uri)) => {
                    let _ = write!(self.out, "\x1b]8;id={id};{uri}\x1b\\");
                }
                None => self.out.push_str("\x1b]8;;\x1b\\"),
            }
        }
        self.out.push_str("\x1b[");
        let mut plain = true;
        for (flag, code) in [
            (Flags::BOLD, "1"),
            (Flags::DIM, "2"),
            (Flags::ITALIC, "3"),
            (Flags::UNDERLINE, "4"),
            (Flags::DOUBLE_UNDERLINE, "4:2"),
            (Flags::UNDERCURL, "4:3"),
            (Flags::DOTTED_UNDERLINE, "4:4"),
            (Flags::DASHED_UNDERLINE, "4:5"),
            (Flags::INVERSE, "7"),
            (Flags::HIDDEN, "8"),
            (Flags::STRIKEOUT, "9"),
        ] {
            if cell.flags.contains(flag) {
                self.out.push_str(if plain { "0;" } else { ";" });
                self.out.push_str(code);
                plain = false;
            }
        }
        for (color, base) in [(cell.fg, 30u8), (cell.bg, 40)] {
            if color == DEFAULT_FG || color == DEFAULT_BG {
                continue;
            }
            self.out.push_str(if plain { "0;" } else { ";" });
            plain = false;
            let _ = match color {
                Color::Named(name) => match name as usize {
                    n @ 0..8 => write!(self.out, "{}", usize::from(base) + n),
                    n @ 8..16 => write!(self.out, "{}", usize::from(base) + 52 + n),
                    _ => write!(self.out, "{}", base + 9),
                },
                Color::Indexed(n) => write!(self.out, "{};5;{n}", base + 8),
                Color::Spec(c) => write!(self.out, "{};2;{};{};{}", base + 8, c.r, c.g, c.b),
            };
        }
        if let Some(color) = cell.underline() {
            self.out.push_str(if plain { "0;" } else { ";" });
            let _ = match color {
                Color::Named(name) if (name as usize) < 16 => {
                    write!(self.out, "58:5:{}", name as usize)
                }
                Color::Indexed(n) => write!(self.out, "58:5:{n}"),
                Color::Spec(c) => write!(self.out, "58:2::{}:{}:{}", c.r, c.g, c.b),
                Color::Named(_) => write!(self.out, "59"),
            };
        }
        self.out.push('m');
        self.style = Some(cell.clone());
    }

    /// Scrolls `lines`, the first one in the top row, into the scrollback.
    /// Rows that leave are first made to hold what the program left in them.
    fn scroll(&mut self, shown: &mut Vec<Option<&Row>>, lines: &[&str]) {
        let (height, count) = (shown.len(), lines.len());
        let _ = write!(self.out, "\x1b[1;{height}r");
        self.place = None;
        for (n, (row, text)) in shown.iter().zip(lines).enumerate() {
            if row.is_none_or(|row| encode_line(row) != *text) {
                self.line(n, row.is_some(), text);
            }
        }
        self.move_to(0, height - 1);
        for n in height..height + count {
            self.out.push('\n');
            if let Some(text) = lines.get(n) {
                self.place = None;
                self.line(height - 1, false, text);
            }
        }
        self.out.push_str("\x1b[r");
        self.place = None;
        shown.drain(..count.min(height));
        shown.resize(height, None);
    }

    /// Replaces a whole row with an encoded line.
    fn line(&mut self, row: usize, erase: bool, text: &str) {
        self.style(&BLANK);
        self.move_to(0, row);
        if erase {
            self.out.push_str("\x1b[K");
        }
        self.out.push_str(text);
        self.place = None;
    }

    fn row(&mut self, n: usize, from: Option<&[Cell]>, to: &[Cell]) {
        let old = |col: usize| from.map_or(&BLANK, |row| &row[col]);
        if from.is_some_and(|row| std::ptr::eq(row, to)) {
            return;
        }
        // The rest of the row can be erased at once.
        let end = to.iter().rposition(|c| *c != BLANK).map_or(0, |n| n + 1);
        let mut col = 0;
        while col < end {
            let mut start = col;
            while start < end && *old(start) == to[start] {
                start += 1;
            }
            if start == end {
                break;
            }
            // Never begin in the middle of a character, on either screen.
            while start > col && (to[start].kind == Kind::Tail || old(start).kind == Kind::Tail) {
                start -= 1;
            }
            // Going on is cheaper than moving the cursor over a few cells.
            let mut stop = start;
            let mut same = 0;
            while stop < end && same < 8 {
                let equal = *old(stop) == to[stop];
                same = if equal { same + 1 } else { 0 };
                stop += 1;
            }
            stop -= same;
            while stop < end && (to[stop].kind == Kind::Tail || old(stop).kind == Kind::Tail) {
                stop += 1;
            }
            if (start..stop).any(|col| old(col).kind != Kind::Narrow) {
                // Writing over one half of a wide character may take a
                // neighbor with it.
                self.style(&BLANK);
                self.move_to(start, n);
                let _ = write!(self.out, "\x1b[{}X", stop - start);
            }
            self.cells(n, start, &to[start..stop]);
            col = stop;
        }
        if (end..to.len()).any(|col| *old(col) != BLANK) {
            self.style(&BLANK);
            self.move_to(end, n);
            self.out.push_str("\x1b[K");
        }
    }

    fn cells(&mut self, row: usize, col: usize, cells: &[Cell]) {
        let width = |cell: &Cell| if cell.kind == Kind::Wide { 2 } else { 1 };
        let mut n = 0;
        while n < cells.len() {
            let mut end = n + width(&cells[n]);
            // Emoji made of several characters must arrive in one piece.
            let mut last = n;
            while end < cells.len() && cells[last].joins(&cells[end]) {
                last = end;
                end += width(&cells[end]);
            }
            let end = end.min(cells.len());
            if !self.blends(&cells[n]) {
                self.style(&cells[n]);
            }
            self.move_to(col + n, row);
            if last > n {
                // A terminal that joins them leaves columns untouched.
                let _ = write!(self.out, "\x1b[{}X", end - n);
            }
            for cell in cells[n..end].iter().filter(|c| c.kind != Kind::Tail) {
                self.out.push(cell.c);
                self.out.extend(cell.marks());
            }
            self.place = (!cells[n].uncertain()).then_some((col + end, row));
            n = end;
        }
    }

    fn finish(&mut self, base: Option<&Screen>, to: &Screen) {
        self.style(&BLANK);
        let changed = |flag| base.is_none_or(|b| b.modes.contains(flag) != to.modes.contains(flag));
        for (flag, number) in MODES {
            // On is what the host starts with, but not every terminal.
            let usual =
                base.is_none() && flag == TermMode::ALTERNATE_SCROLL && to.modes.contains(flag);
            if changed(flag) && !usual {
                let set = if to.modes.contains(flag) { 'h' } else { 'l' };
                let _ = write!(self.out, "\x1b[?{number}{set}");
            }
        }
        if changed(TermMode::APP_KEYPAD) {
            let set = to.modes.contains(TermMode::APP_KEYPAD);
            self.out.push_str(if set { "\x1b=" } else { "\x1b>" });
        }
        // Each of the two screens has its own.
        let switched = changed(TermMode::ALT_SCREEN);
        let keyboard = |s: &Screen| {
            [
                TermMode::DISAMBIGUATE_ESC_CODES,
                TermMode::REPORT_EVENT_TYPES,
                TermMode::REPORT_ALTERNATE_KEYS,
                TermMode::REPORT_ALL_KEYS_AS_ESC,
                TermMode::REPORT_ASSOCIATED_TEXT,
            ]
            .iter()
            .enumerate()
            .fold(0, |bits, (n, flag)| {
                bits | u8::from(s.modes.contains(*flag)) << n
            })
        };
        if switched || base.map_or(0, keyboard) != keyboard(to) {
            let _ = write!(self.out, "\x1b[={};1u", keyboard(to));
        }
        if base.map(|b| b.shape) != Some(to.shape) {
            let n = match to.shape.0 {
                CursorShape::Underline => 4,
                CursorShape::Beam => 6,
                _ => 2,
            };
            let _ = write!(self.out, "\x1b[{} q", n - u8::from(to.shape.1));
        }
        if to.title.is_some() && base.is_none_or(|b| b.title != to.title)
            || base.is_some_and(|b| b.title.is_some() && to.title.is_none())
        {
            let title = to.title.as_deref().unwrap_or_default();
            let _ = write!(self.out, "\x1b]2;{title}\x1b\\");
        }
        let last = usize::from(to.size.cols).saturating_sub(1);
        if !self.out.is_empty() || base.is_none_or(|b| b.cursor != to.cursor) {
            self.move_to(to.cursor.0.min(last), to.cursor.1);
        }
        if base.is_none_or(|b| b.cursor_visible != to.cursor_visible) {
            self.out.push_str(if to.cursor_visible {
                "\x1b[?25h"
            } else {
                "\x1b[?25l"
            });
        }
        if base.is_some_and(|b| b.bells != to.bells) {
            self.out.push('\x07');
        }
    }
}

/// A line for the scrollback: its text and colors, nothing about its place.
fn encode_line(cells: &[Cell]) -> String {
    let end = cells.iter().rposition(|c| *c != BLANK).map_or(0, |n| n + 1);
    let mut p = Painter::default();
    for cell in cells[..end].iter().filter(|c| c.kind != Kind::Tail) {
        if !p.blends(cell) {
            p.style(cell);
        }
        p.out.push(cell.c);
        p.out.extend(cell.marks());
    }
    p.style(&BLANK);
    p.out
}

/// Finds the sequences after which lines must be collected before or right
/// after the engine handles them: a switch to or from the alternate screen,
/// and a cleared scrollback.
#[derive(Default)]
struct Splitter {
    state: Seek,
    params: [u8; 24],
    used: usize,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Seek {
    #[default]
    Ground,
    Escape,
    Csi,
}

impl Splitter {
    /// Start and end of the next such sequence in `bytes` from `from` on, and
    /// whether it clears the scrollback. One that began in an earlier slice
    /// starts at `from`.
    fn next(&mut self, bytes: &[u8], from: usize) -> Option<(usize, usize, bool)> {
        let mut start = from;
        let mut at = from;
        while at < bytes.len() {
            let b = bytes[at];
            match self.state {
                Seek::Ground => {
                    at += bytes[at..].iter().position(|&b| b == 0x1B)?;
                    start = at;
                    self.state = Seek::Escape;
                }
                Seek::Escape => match b {
                    b'[' => {
                        self.state = Seek::Csi;
                        self.used = 0;
                    }
                    0x1B => start = at,
                    _ => {
                        self.state = Seek::Ground;
                        if b == b'c' {
                            return Some((start, at + 1, true));
                        }
                    }
                },
                Seek::Csi => match b {
                    0x40..=0x7E => {
                        self.state = Seek::Ground;
                        let params = &self.params[..self.used.min(self.params.len())];
                        let switches = b == b'h' || b == b'l';
                        if b == b'J' && params == b"3" {
                            return Some((start, at + 1, true));
                        }
                        if switches && params.first() == Some(&b'?') {
                            return Some((start, at + 1, false));
                        }
                    }
                    0x1B => {
                        start = at;
                        self.state = Seek::Escape;
                    }
                    0x18 | 0x1A => self.state = Seek::Ground,
                    _ => {
                        if let Some(slot) = self.params.get_mut(self.used) {
                            *slot = b;
                        }
                        self.used += 1;
                    }
                },
            }
            at += 1;
        }
        None
    }
}

#[cfg(test)]
mod tests;
