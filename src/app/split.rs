//! Split view and the Ctrl+O switcher.
//!
//! The editor is split into any number of panes, side by side or one above
//! the other (`panes.rs` holds the tree and its sizes). The focused pane
//! edits through the active document as usual; every other pane keeps its
//! own document, cursor and scroll in `Pane`, and focusing it swaps them
//! in. With scroll sync on, every scroll of the focused pane moves the
//! other panes by the same number of lines and columns.
//!
//! Each pane shows one file. A file that leaves the screen is forgotten,
//! except for its tab and its path and cursor in the recent files; a file
//! with unsaved changes stays in memory until it is saved or its tab closes.
//!
//! Ctrl+O arms the switcher with the next tab picked: a digit then shows a
//! tab (1-9), every further Ctrl+O (or an arrow) picks the next one and
//! Enter shows the picked tab. The tabs show their numbers while it is
//! armed; the numbered targets pop up after `keyHintDelay` milliseconds,
//! or at once when the pick moves, with a preview of the lines around
//! where the cursor will land.

use super::panes::{self, Direction, Side};
use super::{App, Focus, Overlay, Prompt, PromptKind, gutter_width, scrolled};
use crate::editor::document::Document;
use crate::editor::wrap;
use crate::text;
use crate::ui::input::LineInput;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct Switcher {
    pub started: Instant,
    /// The tabs when the switcher was armed, so their numbers stay while
    /// it is used.
    pub files: Vec<PathBuf>,
    /// The tab Enter shows.
    pub picked: usize,
    /// Whether the pick moved, which shows the popup without waiting.
    pub moved: bool,
}

/// Where the cursor lands in a file the switcher shows: its text and the
/// line of the cursor.
pub struct Landing {
    pub text: String,
    pub line: usize,
}

pub const MAX_SWITCH_TARGETS: usize = 9;

impl App {
    /// Writes the document, cursor and scroll of the focused pane to its
    /// `Pane`, which is only current while another pane has the focus.
    fn store_focused_pane(&mut self) {
        let doc = &self.docs[self.active];
        if let Some(pane) = self.panes.pane_mut(self.panes.focused) {
            pane.doc_id = doc.id;
            pane.selection = doc.selection;
            pane.view = doc.view.clone();
        }
    }

    /// Makes the document of the focused pane the active one, with the
    /// cursor and scroll of the pane.
    fn load_focused_pane(&mut self) {
        let Some(pane) = self.panes.pane(self.panes.focused).cloned() else {
            return;
        };
        if let Some(index) = self.docs.iter().position(|d| d.id == pane.doc_id) {
            self.active = index;
            let doc = self.doc_mut();
            doc.selection = pane.selection.clamp(doc.rope.len_chars());
            doc.view = pane.view;
        }
    }

    fn panes_changed(&mut self) {
        self.focus = Focus::Editor;
        self.find.key = None;
        self.panes.last_scroll = None;
        self.touch_recent();
        self.relayout();
        self.follow_in_tree();
    }

    /// After the panes got another size.
    fn panes_resized(&mut self) {
        self.panes_changed();
        self.scroll_to_cursor();
    }

    /// Says how to split when the editor is not split.
    fn needs_split(&mut self) -> bool {
        if self.panes.is_split() {
            return false;
        }
        let key = self.keymap.hint("view.paneMenu");
        let how = key.map(|key| format!(": {key} splits the editor"));
        self.notify(format!("Not split{}", how.unwrap_or_default()));
        true
    }

    /// Splits the focused pane in two that show the same file; the new one
    /// gets the focus.
    pub fn split_pane(&mut self, direction: Direction) {
        self.store_focused_pane();
        let before = self.panes.clone();
        self.panes.split(direction);
        if !self.panes.fits(self.layout.editor_area) {
            self.panes = before;
            self.notify("No room for another pane");
            return;
        }
        self.panes_resized();
    }

    /// Closes the focused pane; the pane next to it gets the focus.
    pub fn close_pane(&mut self) {
        if self.needs_split() || !self.may_leave(App::close_pane) {
            return;
        }
        if self.panes.remove(self.panes.focused).is_none() {
            return;
        }
        self.load_focused_pane();
        self.drop_hidden_docs();
        self.panes_resized();
    }

    /// Closes every pane but the focused one, asking about the unsaved
    /// changes of each file that leaves the screen.
    pub fn close_other_panes(&mut self) {
        if self.needs_split() {
            return;
        }
        let focused_doc = self.doc().id;
        while let Some((id, doc_id)) = self.panes.others().first().map(|p| (p.id, p.doc_id)) {
            let others = self.panes.others();
            let views = others.iter().filter(|p| p.doc_id == doc_id).count();
            let leaves_the_screen = doc_id != focused_doc && views == 1;
            let unnamed = self
                .docs
                .iter()
                .position(|d| d.id == doc_id && d.path.is_none());
            if leaves_the_screen
                && let Some(index) = unnamed
                && !self.may_drop(index, App::close_other_panes)
            {
                break;
            }
            self.leave_confirmed = false;
            self.panes.remove(id);
        }
        self.drop_hidden_docs();
        self.panes_resized();
    }

    pub fn focus_pane(&mut self, id: usize) {
        if id == self.panes.focused || self.panes.pane(id).is_none() {
            return;
        }
        self.store_focused_pane();
        self.panes.focused = id;
        self.load_focused_pane();
        self.panes_changed();
    }

    pub fn focus_next_pane(&mut self) {
        if self.focus == Focus::Tree {
            self.focus = Focus::Editor;
            return;
        }
        if self.needs_split() {
            return;
        }
        let ids = self.panes.ids();
        let index = ids.iter().position(|id| *id == self.panes.focused);
        let next = index.map_or(0, |index| (index + 1) % ids.len());
        self.focus_pane(ids[next]);
    }

    /// Focuses the pane that touches the focused one on `side`, level with
    /// the cursor. The file tree is left of the panes: left of the leftmost
    /// pane focuses it, and right of it focuses the editor.
    pub fn focus_pane_on(&mut self, side: Side) {
        if self.focus == Focus::Tree {
            match side {
                Side::Right => self.focus = Focus::Editor,
                _ => self.notify("No pane on that side"),
            }
            return;
        }
        let near = self.cursor_cell();
        let neighbor = panes::neighbor(&self.layout.panes, self.panes.focused, side, near);
        match neighbor {
            Some(id) => self.focus_pane(id),
            None if side == Side::Left && self.tree_visible => self.focus_tree(),
            None if self.needs_split() => {}
            None => self.notify("No pane on that side"),
        }
    }

    /// The screen cell of the cursor, or the closest one of its pane when
    /// the cursor is scrolled out of view.
    fn cursor_cell(&self) -> (u16, u16) {
        let area = self.layout.editor;
        let doc = self.doc();
        let gutter = gutter_width(doc, &self.options) as usize;
        let (column, row) = match self.wrap() {
            Some(wrap) => {
                let (at, x) = wrap::screen_position(doc, doc.selection.head, wrap);
                let top = (doc.view.scroll_line, doc.view.scroll_row);
                (
                    gutter + x,
                    wrap::distance(doc, top, at, wrap, area.h as usize),
                )
            }
            None => {
                let (line, col) = doc.line_col(doc.selection.head);
                let display =
                    text::char_to_display_col(&doc.line(line), col, self.options.tab_size);
                let column = gutter + display.saturating_sub(doc.view.scroll_col);
                (column, line.saturating_sub(doc.view.scroll_line))
            }
        };
        (
            area.x + column.min(area.w.saturating_sub(1) as usize) as u16,
            area.y + row.min(area.h.saturating_sub(1) as usize) as u16,
        )
    }

    pub fn toggle_scroll_sync(&mut self) {
        if self.needs_split() {
            return;
        }
        self.panes.sync_scroll = !self.panes.sync_scroll;
        self.panes.last_scroll = None;
        let state = if self.panes.sync_scroll { "on" } else { "off" };
        self.notify(format!("Scroll sync {state}"));
    }

    /// Asks how many columns and rows to add to the focused pane.
    pub fn resize_pane_prompt(&mut self) {
        if self.needs_split() {
            return;
        }
        let focused = self.panes.focused;
        let area = self.layout.panes.iter().find(|pane| pane.id == focused);
        let (width, height) = area.map(|pane| pane.size()).unwrap_or_default();
        let wide = self.panes.resizable(Direction::SideBySide);
        let tall = self.panes.resizable(Direction::Stacked);
        let title = match (wide, tall) {
            (true, true) => {
                format!("Add columns,rows to this pane ({width},{height} now), e.g. 10,-2")
            }
            (true, false) => format!("Add columns to this pane ({width} now), e.g. 10 or -10"),
            _ => format!("Add rows to this pane ({height} now), e.g. 3 or -3"),
        };
        let prompt = Prompt::text(title, LineInput::default(), PromptKind::ResizePane);
        self.overlay = Some(Overlay::Prompt(prompt));
    }

    /// Resizes the focused pane by the answer to `resize_pane_prompt`.
    pub(super) fn resize_pane(&mut self, answer: &str) {
        if answer.trim().is_empty() {
            return;
        }
        let wide = self.panes.resizable(Direction::SideBySide);
        let Some((columns, rows)) = parse_resize(answer, wide) else {
            self.notify(format!(
                "{answer}: type the columns,rows to add, like 10 or -5,2"
            ));
            return;
        };
        let area = self.layout.editor_area;
        let moved = (
            self.panes.resize(Direction::SideBySide, columns, area),
            self.panes.resize(Direction::Stacked, rows, area),
        );
        if moved != (columns, rows) {
            let (columns, rows) = moved;
            self.notify(format!("No room for more: resized by {columns},{rows}"));
        }
        self.panes_resized();
    }

    pub fn equalize_panes(&mut self) {
        if self.needs_split() {
            return;
        }
        self.panes.reset_sizes();
        self.panes_resized();
    }

    /// Whether a pane without the focus shows document `index`.
    pub fn in_another_pane(&self, index: usize) -> bool {
        let id = self.docs[index].id;
        self.panes.others().iter().any(|pane| pane.doc_id == id)
    }

    /// Takes a document off the screen without asking, e.g. when its file
    /// was deleted: its panes close, or an empty editor is left.
    pub(super) fn forget_doc(&mut self, doc_id: usize) {
        self.store_focused_pane();
        let shown_in: Vec<usize> = self
            .panes
            .all()
            .iter()
            .filter(|pane| pane.doc_id == doc_id)
            .map(|pane| pane.id)
            .collect();
        for id in shown_in {
            self.panes.remove(id);
        }
        self.docs.retain(|doc| doc.id != doc_id);
        let focused_doc = self.panes.pane(self.panes.focused).map(|pane| pane.doc_id);
        let shown = focused_doc.is_some_and(|id| self.docs.iter().any(|doc| doc.id == id));
        if !shown {
            let scratch = Document::scratch(self.next_doc_id);
            self.next_doc_id += 1;
            if let Some(pane) = self.panes.pane_mut(self.panes.focused) {
                pane.doc_id = scratch.id;
                pane.selection = scratch.selection;
                pane.view = scratch.view.clone();
            }
            self.docs.push(scratch);
        }
        self.active = 0;
        self.load_focused_pane();
        self.panes.last_scroll = None;
        self.relayout();
        self.follow_in_tree();
    }

    /// Scrolls the other panes like the focused pane scrolled since the
    /// previous frame.
    pub(super) fn sync_pane_scroll(&mut self) {
        let doc = &self.docs[self.active];
        let now = (doc.id, doc.view.scroll_line, doc.view.scroll_col);
        let before = self.panes.last_scroll.replace(now);
        let Some((_, line, col)) = before.filter(|before| before.0 == now.0) else {
            return;
        };
        if !self.panes.sync_scroll {
            return;
        }
        for pane in self.panes.others_mut() {
            let lines = self
                .docs
                .iter()
                .find(|d| d.id == pane.doc_id)
                .map_or(1, |d| d.line_count());
            let view = &mut pane.view;
            if line != now.1 {
                view.scroll_row = 0;
            }
            view.scroll_line = shift(view.scroll_line, line, now.1).min(lines.saturating_sub(1));
            view.scroll_col = shift(view.scroll_col, col, now.2);
        }
    }

    /// Mouse wheel over a pane without the focus.
    pub(super) fn scroll_pane(&mut self, id: usize, delta: isize) {
        if self.panes.sync_scroll {
            self.scroll_rows(delta, 0);
            return;
        }
        let body = self.layout.panes.iter().find(|pane| pane.id == id);
        let width = body.map_or(0, |pane| pane.body.w as usize);
        let Some(pane) = self.panes.pane(id) else {
            return;
        };
        let Some(doc) = self.docs.iter().find(|doc| doc.id == pane.doc_id) else {
            return;
        };
        let wrap = self.wrap_at(width.saturating_sub(gutter_width(doc, &self.options) as usize));
        let top = (pane.view.scroll_line, pane.view.scroll_row);
        let top = scrolled(doc, top, delta, 0, wrap);
        if let Some(pane) = self.panes.pane_mut(id) {
            (pane.view.scroll_line, pane.view.scroll_row) = top;
        }
    }

    /// Arms the switcher with the tab `step` away from the current one
    /// picked.
    pub fn start_switcher(&mut self, step: isize) {
        if self.tabs.is_empty() {
            self.notify("No tabs: open a file with ctrl+p or the file tree");
            return;
        }
        let files: Vec<PathBuf> = self.tabs.iter().take(MAX_SWITCH_TARGETS).cloned().collect();
        let current = self
            .doc()
            .path
            .as_ref()
            .and_then(|path| files.iter().position(|file| file == path));
        let count = files.len() as isize;
        let picked = current.map_or(0, |index| {
            (index as isize + step).rem_euclid(count) as usize
        });
        self.switcher = Some(Switcher {
            started: Instant::now(),
            files,
            picked,
            moved: false,
        });
    }

    pub fn switcher_visible(&self) -> bool {
        self.switcher.as_ref().is_some_and(|s| {
            s.moved || s.started.elapsed() >= Duration::from_millis(self.options.key_hint_delay)
        })
    }

    fn move_pick(&mut self, delta: isize) {
        if let Some(switcher) = &mut self.switcher {
            let count = switcher.files.len() as isize;
            switcher.picked = (switcher.picked as isize + delta).rem_euclid(count) as usize;
            switcher.moved = true;
        }
    }

    /// The file the switcher has picked.
    pub fn switch_pick(&self) -> Option<&Path> {
        let switcher = self.switcher.as_ref()?;
        switcher.files.get(switcher.picked).map(PathBuf::as_path)
    }

    /// Where showing `path` puts the cursor: where it is in the focused
    /// pane, in another pane that shows the file (which gets the focus),
    /// in a document with unsaved changes, or where it was last.
    pub fn landing(&self, path: &Path) -> Landing {
        let in_doc = |doc: &Document, cursor: usize| Landing {
            text: doc.rope.to_string(),
            line: doc.rope.char_to_line(cursor.min(doc.rope.len_chars())),
        };
        let doc_of = |id: usize| self.docs.iter().find(|d| d.id == id);
        let shows = |doc: &&Document| doc.path.as_deref() == Some(path);
        if shows(&self.doc()) {
            return in_doc(self.doc(), self.doc().selection.head);
        }
        for pane in self.panes.others() {
            if let Some(doc) = doc_of(pane.doc_id).filter(shows) {
                return in_doc(doc, pane.selection.head);
            }
        }
        if let Some(doc) = self.docs.iter().find(shows) {
            return in_doc(doc, doc.selection.head);
        }
        let text = super::commands::preview_text(path);
        let cursor = self
            .recent
            .iter()
            .find(|recent| recent.path == path)
            .map_or(0, |recent| recent.cursor);
        let rope = ropey::Rope::from_str(&text);
        let line = rope.char_to_line(cursor.min(rope.len_chars()));
        Landing { text, line }
    }

    /// Whether the popup of the open menu is on screen: like the switcher,
    /// it waits `keyHintDelay` so a key pressed right away shows nothing.
    pub fn menu_visible(&self) -> bool {
        let delay = Duration::from_millis(self.options.key_hint_delay);
        matches!(&self.overlay, Some(Overlay::Menu(menu)) if menu.opened.elapsed() >= delay)
    }

    /// How long the event loop may wait before the next frame is due.
    pub fn wake_in(&self, tick: Duration) -> Duration {
        let waiting_since = match (&self.overlay, &self.switcher) {
            (Some(Overlay::Menu(menu)), _) if !self.menu_visible() => Some(menu.opened),
            (None, Some(switcher)) if !self.switcher_visible() => Some(switcher.started),
            _ => None,
        };
        match waiting_since {
            Some(since) => Duration::from_millis(self.options.key_hint_delay)
                .saturating_sub(since.elapsed())
                .max(Duration::from_millis(1))
                .min(tick),
            None => tick,
        }
    }

    /// The numbered targets of the switcher: the tabs, with a `●` when
    /// the file has unsaved changes.
    pub fn switch_targets(&self) -> Vec<String> {
        let files = self.switcher.iter().flat_map(|s| &s.files);
        files
            .map(|path| {
                let marker = if self.is_unsaved(path) { " ●" } else { "" };
                format!("{}{marker}", self.relative(path))
            })
            .collect()
    }

    /// Keys while the switcher is armed. Returns false when the key leaves
    /// the switcher and should be handled as usual.
    pub(super) fn switcher_key(&mut self, key: KeyEvent, command: Option<&str>) -> bool {
        let modified = key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        let step = match (command, key.code) {
            (Some("switch.next"), _) => Some(1),
            (Some("switch.previous"), _) => Some(-1),
            (_, KeyCode::Down) if !modified => Some(1),
            (_, KeyCode::Up) if !modified => Some(-1),
            _ => None,
        };
        if let Some(step) = step {
            self.move_pick(step);
            return true;
        }
        let Some(switcher) = self.switcher.take() else {
            return false;
        };
        match key.code {
            KeyCode::Char(digit @ '1'..='9') if !modified => {
                self.switch_to(digit as usize - '0' as usize, &switcher.files);
                true
            }
            KeyCode::Enter => {
                self.switch_to(switcher.picked + 1, &switcher.files);
                true
            }
            KeyCode::Esc => true,
            _ => false,
        }
    }

    /// Shows tab `number` of `files`, counted from 1.
    fn switch_to(&mut self, number: usize, files: &[PathBuf]) {
        match files.get(number - 1) {
            Some(path) => self.show_file(path),
            None => self.notify(format!("No tab {number}")),
        }
    }

    /// Focuses the file tree, showing it when it is hidden.
    pub fn focus_tree(&mut self) {
        if !self.tree_visible {
            self.tree_visible = true;
            self.tree.rebuild(&self.git);
        }
        self.follow_in_tree();
        self.focus = Focus::Tree;
    }

    /// Focuses the pane that shows `path`, or shows it in the focused pane.
    pub fn show_file(&mut self, path: &Path) {
        let shown = |doc_id: usize| {
            self.docs
                .iter()
                .any(|d| d.id == doc_id && d.path.as_deref() == Some(path))
        };
        let others = self.panes.others();
        let pane = others.iter().find(|pane| shown(pane.doc_id)).map(|p| p.id);
        match pane {
            Some(id) if self.doc().path.as_deref() != Some(path) => self.focus_pane(id),
            _ => {
                self.open(path, None);
            }
        }
    }
}

fn shift(value: usize, before: usize, after: usize) -> usize {
    value.saturating_add_signed(after as isize - before as isize)
}

/// The columns and rows of a resize: `10`, `-5,2` or `,3`. A single number
/// is the columns of a pane with a pane beside it (`wide`), else the rows.
fn parse_resize(answer: &str, wide: bool) -> Option<(i32, i32)> {
    let number = |part: &str| match part.trim() {
        "" => Some(0),
        digits => digits.parse::<i32>().ok(),
    };
    match answer.split_once(',') {
        Some((columns, rows)) => Some((number(columns)?, number(rows)?)),
        None if wide => Some((number(answer)?, 0)),
        None => Some((0, number(answer)?)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_answers() {
        assert_eq!(parse_resize("10", true), Some((10, 0)));
        assert_eq!(parse_resize(" -4 ", false), Some((0, -4)));
        assert_eq!(parse_resize("+5, -2", true), Some((5, -2)));
        assert_eq!(parse_resize(",3", true), Some((0, 3)));
        assert_eq!(parse_resize("wide", true), None);
        assert_eq!(parse_resize("1,2,3", true), None);
    }
}
