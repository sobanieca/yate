//! Word wrap: a line wider than the pane shows on several screen rows. A
//! row breaks after the last space that fits, or where it is full when a
//! word is wider than the pane. Positions on screen are a line and a row of
//! it, `(line, row)`, compared in that order.

use super::document::Document;
use crate::text;
use unicode_segmentation::UnicodeSegmentation;

/// How lines wrap: rows of `width` columns, tabs of `tab_size` columns.
#[derive(Clone, Copy, Debug)]
pub struct Wrap {
    pub width: usize,
    pub tab_size: usize,
}

/// Where a screen row starts in its line: char index and display column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowStart {
    pub char: usize,
    pub col: usize,
}

const LINE_START: RowStart = RowStart { char: 0, col: 0 };

/// The screen rows of `line`, at least one. A line that fills its last row
/// gets an empty row after it, for the cursor at its end.
pub fn rows(line: &str, wrap: Wrap) -> Vec<RowStart> {
    let width = wrap.width.max(1);
    let mut rows = vec![LINE_START];
    let mut after_space: Option<RowStart> = None;
    let mut col = 0;
    let mut char = 0;
    for grapheme in line.graphemes(true) {
        let grapheme_width = text::display_width(grapheme, col, wrap.tab_size);
        let is_space = grapheme == " " || grapheme == "\t";
        let here = RowStart { char, col };
        loop {
            let row = rows[rows.len() - 1];
            if col + grapheme_width <= row.col + width || col == row.col {
                break;
            }
            let next = match after_space.take() {
                Some(space) if !is_space && space.char > row.char => space,
                _ => here,
            };
            rows.push(next);
        }
        col += grapheme_width;
        char += grapheme.chars().count();
        if is_space {
            after_space = Some(RowStart { char, col });
        }
    }
    let last = rows[rows.len() - 1];
    if col > last.col && col >= last.col + width {
        rows.push(RowStart { char, col });
    }
    rows
}

/// The row of `rows` that shows char `char` of the line.
pub fn row_of(rows: &[RowStart], char: usize) -> usize {
    rows.partition_point(|row| row.char <= char)
        .saturating_sub(1)
}

pub fn row_count(doc: &Document, line: usize, wrap: Wrap) -> usize {
    rows(&doc.line(line), wrap).len()
}

/// The row `delta` rows below `from` (above when negative), stopping at the
/// first and the last row of the text.
pub fn offset(doc: &Document, from: (usize, usize), delta: isize, wrap: Wrap) -> (usize, usize) {
    let last_line = doc.line_count().saturating_sub(1);
    let mut line = from.0.min(last_line);
    let mut row = from.1 as isize + delta;
    while row < 0 {
        if line == 0 {
            return (0, 0);
        }
        line -= 1;
        row += row_count(doc, line, wrap) as isize;
    }
    loop {
        let count = row_count(doc, line, wrap) as isize;
        if row < count {
            return (line, row as usize);
        }
        if line >= last_line {
            return (line, count as usize - 1);
        }
        row -= count;
        line += 1;
    }
}

/// Rows from `from` down to `to`, 0 when `to` is not below `from`; stops
/// counting past `limit`.
pub fn distance(
    doc: &Document,
    from: (usize, usize),
    to: (usize, usize),
    wrap: Wrap,
    limit: usize,
) -> usize {
    if to <= from {
        return 0;
    }
    let (mut line, mut row) = from;
    let mut rows = 0;
    while line < to.0 {
        rows += row_count(doc, line, wrap).saturating_sub(row);
        if rows > limit {
            return rows;
        }
        row = 0;
        line += 1;
    }
    rows + to.1.saturating_sub(row)
}

/// The row that shows the char at `pos`, and its column on that row.
pub fn screen_position(doc: &Document, pos: usize, wrap: Wrap) -> ((usize, usize), usize) {
    let (line, col) = doc.line_col(pos);
    let text = doc.line(line);
    let rows = rows(&text, wrap);
    let row = row_of(&rows, col);
    let display = text::char_to_display_col(&text, col, wrap.tab_size);
    ((line, row), display - rows[row].col)
}

/// The char under column `x` of a screen row: the last one of the row when
/// `x` is past its end.
pub fn position(doc: &Document, (line, row): (usize, usize), x: usize, wrap: Wrap) -> usize {
    let text = doc.line(line);
    let rows = rows(&text, wrap);
    let start = rows[row.min(rows.len() - 1)];
    let mut char = text::display_col_to_char(&text, start.col + x, wrap.tab_size);
    if let Some(next) = rows.get(row + 1)
        && char >= next.char
    {
        char = text::prev_grapheme(&text, next.char);
    }
    doc.line_start(line) + char
}

/// The last row of the text.
pub fn end(doc: &Document, wrap: Wrap) -> (usize, usize) {
    let line = doc.line_count().saturating_sub(1);
    (line, row_count(doc, line, wrap) - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WRAP: Wrap = Wrap {
        width: 10,
        tab_size: 4,
    };

    fn starts(line: &str, width: usize) -> Vec<usize> {
        let wrap = Wrap { width, ..WRAP };
        rows(line, wrap).iter().map(|row| row.char).collect()
    }

    fn document(text: &str) -> Document {
        let mut doc = Document::scratch(1);
        doc.rope = ropey::Rope::from_str(text);
        doc
    }

    #[test]
    fn rows_break_after_the_last_space_that_fits() {
        assert_eq!(starts("short", 10), [0]);
        assert_eq!(starts("one two three fours", 10), [0, 8, 14]);
        assert_eq!(starts("abcdefghijklmnop", 10), [0, 10]);
        assert_eq!(starts("aaaa bbbb cccc", 9), [0, 9]);
        assert_eq!(starts("ab 界界界界", 5), [0, 3, 5]);
    }

    #[test]
    fn a_full_row_gets_an_empty_row_for_the_cursor() {
        assert_eq!(starts("abcdefghij", 10), [0, 10]);
        assert_eq!(starts("one two three four", 10), [0, 8, 18]);
        assert_eq!(starts("", 10), [0]);
    }

    #[test]
    fn tabs_wrap_by_their_width() {
        assert_eq!(starts("\t\t\tabc", 10), [0, 2]);
    }

    #[test]
    fn offsets_cross_lines_and_stop_at_the_ends() {
        let doc = document("one two three four\nab\nabcdefghijklmnop");
        assert_eq!(offset(&doc, (0, 0), 3, WRAP), (1, 0));
        assert_eq!(offset(&doc, (2, 1), -2, WRAP), (1, 0));
        assert_eq!(offset(&doc, (1, 0), -9, WRAP), (0, 0));
        assert_eq!(offset(&doc, (0, 1), 99, WRAP), (2, 1));
        assert_eq!(distance(&doc, (0, 1), (2, 1), WRAP, 99), 4);
        assert_eq!(end(&doc, WRAP), (2, 1));
    }

    #[test]
    fn positions_stay_on_their_row() {
        let doc = document("one two three four");
        assert_eq!(position(&doc, (0, 0), 9, WRAP), 7);
        assert_eq!(position(&doc, (0, 1), 2, WRAP), 10);
        assert_eq!(position(&doc, (0, 2), 9, WRAP), 18);
        assert_eq!(screen_position(&doc, 10, WRAP), ((0, 1), 2));
    }
}
