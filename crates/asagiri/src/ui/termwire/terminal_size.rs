//! Columns and rows a terminal may be: each kept within 2..=1000, with 80
//! columns and 24 rows when the page gives none.

/// The fewest columns or rows.
const MIN_SIDE: u64 = 2;

/// The most columns or rows.
const MAX_SIDE: u64 = 1000;

pub(super) fn terminal_size(cols: Option<u64>, rows: Option<u64>) -> (u16, u16) {
    let cols = cols.unwrap_or(80);
    let rows = rows.unwrap_or(24);
    let cols = match cols {
        MIN_SIDE..=MAX_SIDE => cols,
        0..MIN_SIDE => MIN_SIDE,
        _ => MAX_SIDE,
    };
    let rows = match rows {
        MIN_SIDE..=MAX_SIDE => rows,
        0..MIN_SIDE => MIN_SIDE,
        _ => MAX_SIDE,
    };
    (cols as u16, rows as u16)
}
