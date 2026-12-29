//! Terminal sizes and the smallest-common-size consensus across displays.

use rustix::termios::Winsize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
}

impl Size {
    pub const DEFAULT: Size = Size { cols: 80, rows: 24 };

    /// Detached ttys and some CI runners report 0x0; each zero axis falls back
    /// to the default instead of producing a grid nothing can draw.
    pub fn clamped(cols: u64, rows: u64) -> Size {
        let axis = |n: u64, fallback: u16| match n {
            0 => fallback,
            n => u16::try_from(n).unwrap_or(u16::MAX),
        };
        Size {
            cols: axis(cols, Self::DEFAULT.cols),
            rows: axis(rows, Self::DEFAULT.rows),
        }
    }

    pub fn from_winsize(ws: &Winsize) -> Size {
        Size::clamped(ws.ws_col.into(), ws.ws_row.into())
    }

    pub fn winsize(self) -> Winsize {
        Winsize {
            ws_row: self.rows,
            ws_col: self.cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        }
    }

    /// A protocol `size`. Callers validate the frame first, so both fields
    /// are positive integers here; anything else is refused anyway.
    pub fn from_json(value: &Value) -> Option<Size> {
        let dim = |key| value.get(key)?.as_f64().filter(|n| *n >= 1.0);
        Some(Size::clamped(dim("cols")? as u64, dim("rows")? as u64))
    }

    pub fn to_json(self) -> Value {
        json!({ "cols": self.cols, "rows": self.rows })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Participant {
    Owner,
    Client(u64),
}

const MAX_CLIENT: u16 = 1000;

/// Every display of the PTY reports its size; the PTY uses the smallest
/// cols and rows among them, so no display receives a frame it cannot hold.
#[derive(Default)]
pub(crate) struct Consensus {
    sizes: BTreeMap<Participant, Size>,
}

impl Consensus {
    /// The host keeps a copy of the screen, so a device cannot ask for one of
    /// any size.
    pub fn set(&mut self, who: Participant, mut size: Size) {
        if who != Participant::Owner {
            size.cols = size.cols.min(MAX_CLIENT);
            size.rows = size.rows.min(MAX_CLIENT);
        }
        self.sizes.insert(who, size);
    }

    pub fn remove(&mut self, who: Participant) {
        self.sizes.remove(&who);
    }

    /// `None` with no participants: keep the last size rather than jump.
    pub fn size(&self) -> Option<Size> {
        self.sizes.values().copied().reduce(|a, b| Size {
            cols: a.cols.min(b.cols),
            rows: a.rows.min(b.rows),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_axes_fall_back_and_large_ones_saturate() {
        assert_eq!(Size::clamped(0, 0), Size::DEFAULT);
        assert_eq!(
            Size::clamped(120, 0),
            Size {
                cols: 120,
                rows: 24
            }
        );
        assert_eq!(
            Size::clamped(1 << 40, 50),
            Size {
                cols: u16::MAX,
                rows: 50
            }
        );
        let ws = Winsize {
            ws_row: 0,
            ws_col: 0,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        assert_eq!(Size::from_winsize(&ws), Size::DEFAULT);
    }

    #[test]
    fn json_round_trip() {
        let size = Size {
            cols: 132,
            rows: 43,
        };
        assert_eq!(Size::from_json(&size.to_json()), Some(size));
        assert_eq!(Size::from_json(&json!({ "cols": 0, "rows": 3 })), None);
        assert_eq!(Size::from_json(&json!({ "cols": 3 })), None);
    }

    #[test]
    fn consensus_is_the_smallest_axis_of_each() {
        let mut c = Consensus::default();
        assert_eq!(c.size(), None);
        c.set(
            Participant::Owner,
            Size {
                cols: 200,
                rows: 50,
            },
        );
        c.set(Participant::Client(1), Size { cols: 80, rows: 60 });
        assert_eq!(c.size(), Some(Size { cols: 80, rows: 50 }));
        c.set(
            Participant::Client(2),
            Size {
                cols: u16::MAX,
                rows: u16::MAX,
            },
        );
        c.remove(Participant::Client(1));
        c.remove(Participant::Owner);
        assert_eq!(
            c.size(),
            Some(Size {
                cols: 1000,
                rows: 1000
            })
        );
    }
}
