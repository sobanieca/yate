use yate::testing::Harness;

const APP_JS: &str = "const colors = {\n  bg: \"#24283b\",\n};\n\nfunction greet(name) {\n  return `hello ${name}`;\n}\n";

fn app_js() -> Harness {
    Harness::builder()
        .size(60, 12)
        .file("app.js", APP_JS)
        .open("app.js")
        .start()
}

#[test]
fn welcome_screen_when_started_in_a_folder() {
    Harness::builder()
        .size(70, 16)
        .file("src/main.rs", "fn main() {}\n")
        .file("README.md", "# demo\n")
        .start()
        .snapshot("editing_welcome");
}

#[test]
fn typing_closes_brackets_and_indents_blocks() {
    let mut e = app_js();
    e.keys("ctrl+end")
        .type_text("function add(a, b) {\nreturn a + b");
    assert!(
        e.editor_text()
            .ends_with("function add(a, b) {\n  return a + b\n}")
    );
    e.snapshot("editing_auto_pairs_and_indent");
}

#[test]
fn selection_and_syntax_colors() {
    let mut e = app_js();
    e.keys("ctrl+home down shift+down shift+end");
    e.snapshot_styles("editing_selection_styles");
}

#[test]
fn comment_toggle_then_undo_and_redo() {
    let mut e = app_js();
    e.keys("ctrl+home shift+down shift+down ctrl+/");
    assert!(e.editor_text().starts_with("// const colors = {\n//   bg:"));
    e.keys("ctrl+z");
    assert_eq!(e.editor_text(), APP_JS);
    e.keys("ctrl+y");
    assert!(e.editor_text().starts_with("// const colors"));
}

#[test]
fn cut_line_without_selection_and_paste_it_above() {
    let mut e = app_js();
    e.keys("ctrl+home ctrl+x");
    assert_eq!(e.clipboard(), "const colors = {\n");
    e.keys("down ctrl+v");
    assert!(
        e.editor_text()
            .starts_with("  bg: \"#24283b\",\nconst colors = {\n};")
    );
    e.keys("up ctrl+l up");
    assert!(e.editor_text().starts_with("const colors = {\n  bg:"));
    e.keys("ctrl+down");
    assert!(
        e.editor_text()
            .starts_with("  bg: \"#24283b\",\nconst colors")
    );
    e.keys("ctrl+right ctrl+left ctrl+right");
    e.keys("ctrl+l ctrl+d");
    assert!(
        e.editor_text()
            .starts_with("  bg: \"#24283b\",\n  const colors = {\n  const colors = {\n")
    );
    e.keys("ctrl+l k");
    assert!(
        e.editor_text()
            .starts_with("  bg: \"#24283b\",\n  const colors = {\n};")
    );
}

#[test]
fn save_writes_the_file_and_reports_it() {
    let mut e = app_js();
    e.keys("ctrl+end")
        .type_text("export default greet;")
        .keys("ctrl+s");
    assert!(e.read_file("app.js").ends_with("}\nexport default greet;"));
    e.snapshot("editing_saved");
}

#[test]
fn quitting_with_unsaved_changes_asks_first() {
    let mut e = app_js();
    e.type_text("x").keys("ctrl+q");
    e.snapshot("editing_quit_prompt");
    e.keys("enter");
    assert!(!e.app().quit);
    e.keys("ctrl+q c");
    assert!(!e.app().quit);
    e.keys("ctrl+q left");
    e.snapshot_styles("editing_quit_prompt_yes");
    e.keys("enter");
    assert!(e.app().quit);
    assert_eq!(e.read_file("app.js"), APP_JS);
}

#[test]
fn untitled_text_is_saved_as_a_new_file() {
    let mut e = Harness::builder().size(60, 10).start();
    e.keys("esc").type_text("notes").keys("ctrl+s");
    e.assert_screen_contains("Save as");
    e.type_text("docs/notes.md").keys("enter");
    assert_eq!(e.read_file("docs/notes.md"), "notes");
    e.assert_screen_contains("Saved docs/notes.md");
}

#[test]
fn files_changed_on_disk_are_reloaded() {
    let mut e = app_js();
    e.write_file("app.js", "const changed = true;\n")
        .focus_gained();
    assert_eq!(e.editor_text(), "const changed = true;\n");
    e.snapshot("editing_reloaded_from_disk");
}

#[test]
fn mouse_click_moves_the_cursor_and_drag_selects() {
    let mut e = app_js();
    e.click(10, 6);
    let cursor = e.screen().cursor;
    assert_eq!(cursor, Some((10, 6)));
    e.drag((5, 1), (10, 1));
    assert_eq!(e.app().doc().selected_text(), "const");
    e.double_click(17, 5);
    assert_eq!(e.app().doc().selected_text(), "greet");
}

#[test]
fn wide_characters_and_tabs_line_up() {
    Harness::builder()
        .size(40, 6)
        .file("notes.txt", "名前: 東京\n\tindented\nemoji 🎉 end\n")
        .open("notes.txt")
        .start()
        .snapshot("editing_wide_characters");
}

#[test]
fn the_cursor_line_stays_centered() {
    let text: String = (1..=100).map(|i| format!("line {i}\n")).collect();
    let mut e = Harness::builder()
        .size(40, 10)
        .file("long.txt", &text)
        .open("long.txt:50")
        .start();
    e.snapshot("editing_centered_cursor");
    e.keys("ctrl+end");
    e.assert_screen_contains("line 100");
}

#[test]
fn ctrl_arrows_jump_by_characters_and_lines() {
    let line = "abcdefghijklmnopqrstuvwxyz\n";
    let mut e = Harness::builder()
        .size(60, 10)
        .file("a.txt", &line.repeat(30))
        .open("a.txt")
        .start();
    e.keys("ctrl+right");
    assert_eq!(e.app().doc().selection.head, 10);
    e.keys("ctrl+right ctrl+right");
    assert_eq!(e.app().doc().selection.head, 26);
    e.keys("ctrl+right");
    assert_eq!(e.app().doc().selection.head, 27);
    e.keys("ctrl+left");
    assert_eq!(e.app().doc().selection.head, 26);
    e.keys("ctrl+shift+left");
    assert_eq!(e.app().doc().selected_text(), "qrstuvwxyz");
    e.keys("ctrl+down");
    assert_eq!(e.app().doc().cursor_line(), 5);

    let mut e = Harness::builder()
        .size(60, 10)
        .file("a.txt", &line.repeat(30))
        .config(
            "yate.json",
            r#"{ "options": { "jumpChars": 3, "jumpLines": 12 } }"#,
        )
        .open("a.txt")
        .start();
    e.keys("ctrl+right ctrl+down");
    assert_eq!(e.app().doc().cursor_line(), 12);
    assert_eq!(e.app().doc().line_col(e.app().doc().selection.head).1, 3);
}

#[test]
fn ctrl_backspace_deletes_one_character() {
    let mut e = app_js();
    e.keys("end ctrl+backspace");
    assert!(e.editor_text().starts_with("const colors = \n"));
}

#[test]
fn opening_another_file_keeps_the_unsaved_changes() {
    let mut e = Harness::builder()
        .size(70, 10)
        .file("a.js", "let a = 1;\n")
        .file("b.js", "let b = 2;\n")
        .open("a.js")
        .start();
    e.type_text("x");
    e.keys("ctrl+p").type_text("b.js").keys("enter");
    assert_eq!(e.app().doc().name(), "b.js");
    assert_eq!(e.read_file("a.js"), "let a = 1;\n");
    e.snapshot("editing_unsaved_in_another_tab");

    e.keys("ctrl+g left");
    assert_eq!(e.app().doc().name(), "a.js");
    assert_eq!(e.editor_text(), "xlet a = 1;\n");
    assert!(e.app().doc().is_modified());
    e.keys("ctrl+s ctrl+g right");
    assert_eq!(e.read_file("a.js"), "xlet a = 1;\n");
    assert_eq!(e.app().docs.len(), 1);
}

#[test]
fn opening_a_file_over_untitled_text_asks_to_save_or_discard() {
    let mut e = Harness::builder()
        .size(70, 10)
        .file("a.js", "let a = 1;\n")
        .start();
    e.keys("esc").type_text("notes");
    e.keys("ctrl+p").type_text("a.js").keys("enter");
    e.snapshot("editing_leave_unsaved_prompt");
    e.keys("esc");
    assert_eq!(e.editor_text(), "notes");
    e.keys("ctrl+p").type_text("a.js").keys("enter d");
    assert_eq!(e.app().doc().name(), "a.js");
    assert_eq!(e.app().docs.len(), 1);
}

#[test]
fn quitting_can_save_every_unsaved_file() {
    let mut e = Harness::builder()
        .size(70, 10)
        .file("a.js", "let a = 1;\n")
        .file("b.js", "let b = 2;\n")
        .open("a.js")
        .start();
    e.type_text("x");
    e.keys("ctrl+p").type_text("b.js").keys("enter");
    e.type_text("y").keys("ctrl+q");
    e.assert_screen_contains("Quit with unsaved changes: a.js, b.js");
    e.keys("s");
    assert!(e.app().quit);
    assert_eq!(e.read_file("a.js"), "xlet a = 1;\n");
    assert_eq!(e.read_file("b.js"), "ylet b = 2;\n");
}

#[test]
fn a_file_opens_again_where_the_cursor_was() {
    let mut e = Harness::builder()
        .size(70, 10)
        .file("a.js", "one\ntwo\nthree\n")
        .file("b.js", "let b = 2;\n")
        .open("a.js")
        .start();
    e.keys("down down right");
    e.keys("ctrl+p").type_text("b.js").keys("enter");
    e.keys("ctrl+p").type_text("a.js").keys("enter");
    assert_eq!(e.app().doc().cursor_line(), 2);
    e.type_text("x");
    assert_eq!(e.editor_text(), "one\ntwo\ntxhree\n");
}

#[test]
fn emoji_sequences_are_one_character() {
    let mut e = Harness::builder()
        .size(40, 6)
        .file("e.txt", "a👨‍👩‍👧b 🇵🇱 👍🏽 ❤️\n")
        .open("e.txt")
        .start();
    e.snapshot("editing_emoji_sequences");
    e.keys("right right");
    assert_eq!(e.screen().cursor, Some((8, 1)));
    e.keys("backspace");
    assert_eq!(e.editor_text(), "ab 🇵🇱 👍🏽 ❤️\n");
}

#[test]
fn ctrl_g_goes_to_the_first_and_the_last_line() {
    let mut e = app_js();
    e.keys("down down ctrl+g down");
    assert_eq!(e.app().doc().cursor_line(), 6);
    e.keys("ctrl+g up");
    assert_eq!(e.app().doc().cursor_line(), 0);
    e.keys("ctrl+g left");
    assert_eq!(e.app().doc().cursor_line(), 6);
}

#[cfg(unix)]
#[test]
fn a_file_without_read_permission_says_why_it_does_not_open() {
    use std::os::unix::fs::PermissionsExt;
    let mut e = Harness::builder()
        .size(70, 10)
        .file("a.js", "let a = 1;\n")
        .file("secret.txt", "hidden\n")
        .open("a.js")
        .start();
    let secret = e.root().join("secret.txt");
    std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&secret).is_ok() {
        return;
    }
    e.keys("ctrl+p").type_text("secret").keys("enter");
    e.snapshot("editing_unreadable_file");
    assert_eq!(e.app().doc().name(), "a.js");
    std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o644)).unwrap();
}

const LONG_LINES: &str = "short line\nThe quick brown fox jumps over the lazy dog and keeps running far away from the farm\nend\n";

fn wrapped() -> Harness {
    Harness::builder()
        .size(40, 10)
        .file("notes.txt", LONG_LINES)
        .config("yate.json", r#"{ "options": { "wordWrap": true } }"#)
        .open("notes.txt")
        .start()
}

#[test]
fn word_wrap_shows_long_lines_on_several_rows() {
    let mut e = wrapped();
    e.keys("ctrl+home down down down");
    let (line, col) = e.app().doc().line_col(e.app().doc().selection.head);
    assert_eq!((line, col), (1, 70));
    e.snapshot("editing_word_wrap");
    e.keys("down");
    assert_eq!(e.app().doc().line_col(e.app().doc().selection.head), (2, 0));
}

#[test]
fn word_wrap_puts_a_click_on_its_row() {
    let mut e = wrapped();
    e.click(7, 3);
    assert_eq!(
        e.app().doc().line_col(e.app().doc().selection.head),
        (1, 37)
    );
}

#[test]
fn word_wrap_toggles_from_the_command_palette() {
    let mut e = wrapped();
    e.keys("ctrl+home down end");
    e.command("view.toggleWordWrap");
    assert!(!e.app().options.word_wrap);
    e.snapshot("editing_word_wrap_off");
}

#[test]
fn word_wrap_scrolls_within_a_line_taller_than_the_screen() {
    let words: Vec<String> = (1..=60).map(|n| format!("word{n}")).collect();
    let mut e = Harness::builder()
        .size(30, 7)
        .file("long.txt", &format!("first\n{}\nlast\n", words.join(" ")))
        .config("yate.json", r#"{ "options": { "wordWrap": true } }"#)
        .open("long.txt")
        .start();
    e.keys("down end");
    e.assert_screen_contains("word60");
    e.assert_screen_lacks("word1 ");
    e.snapshot("editing_word_wrap_tall_line");
    e.scroll(10, 3, -20);
    e.assert_screen_contains("word1 ");
}
