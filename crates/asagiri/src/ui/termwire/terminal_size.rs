//! Columns and rows a terminal may be: each kept within 2..=1000, with 80
//! columns and 24 rows when the page gives none.

/// The fewest columns or rows.
const MIN_SIDE: u64 = 2;

/// The most columns or rows.
const MAX_SIDE: u64 = 1000;

pub(super) fn terminal_size(cols: Option<u64>, rows: Option<u64>) -> (u16, u16) {
    let cols = cols.unwrap_or(80);
    let rows = rows.unwrap_or(24);
    let cols = if cols < MIN_SIDE { MIN_SIDE } else if cols > MAX_SIDE { MAX_SIDE } else { cols };
    let rows = if rows < MIN_SIDE { MIN_SIDE } else if rows > MAX_SIDE { MAX_SIDE } else { rows };
    (cols as u16, rows as u16)
}
