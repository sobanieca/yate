use yate::testing::Harness;

fn project() -> Harness {
    Harness::builder()
        .size(70, 14)
        .file(".gitignore", "dist/\n*.log\n")
        .file("src/app.ts", "export const app = 1;\n")
        .file("src/lib/util.ts", "export const util = 2;\n")
        .file("README.md", "# demo\n")
        .file("dist/bundle.js", "built\n")
        .file("debug.log", "log\n")
        .git()
        .start()
}

#[test]
fn folders_come_first_and_expand_on_enter() {
    let mut e = project();
    e.snapshot("tree_initial");
    e.keys("enter");
    e.snapshot("tree_src_expanded");
}

#[test]
fn ignored_files_are_hidden_until_toggled() {
    let mut e = project();
    e.assert_screen_lacks("bundle");
    e.keys("up down");
    assert_eq!(e.app().tree.selected, 0);
    e.keys("up space");
    e.snapshot_styles("tree_with_ignored_files");
    e.keys("enter down");
    e.assert_screen_contains("[ ] ignored");
    e.assert_screen_lacks("bundle");
    assert_eq!(e.app().tree.filter_focus, None);
}

#[test]
fn filters_share_a_row_in_a_wide_tree_and_take_clicks() {
    let mut e = Harness::builder()
        .size(90, 8)
        .file(".gitignore", "dist/\n")
        .file("src/app.ts", "export const app = 1;\n")
        .file("dist/bundle.js", "built\n")
        .git()
        .start();
    e.assert_screen_contains("[ ] changed [ ] ignored");
    e.keys("up right space");
    e.assert_screen_contains("[ ] changed [x] ignored");
    e.assert_screen_contains("dist");
    e.keys("left down");
    assert_eq!(e.app().tree.filter_focus, None);
    e.click(14, 1);
    e.assert_screen_contains("[ ] changed [ ] ignored");
    e.click(2, 1);
    e.assert_screen_contains("[x] changed [ ] ignored");
    e.assert_screen_contains("No changed files");
    e.keys("space esc");
    e.assert_screen_contains("[ ] changed [ ] ignored");
    assert_eq!(e.app().focus, yate::app::Focus::Editor);
}

#[test]
fn only_changed_files_filter() {
    let mut e = project();
    e.write_file("src/lib/util.ts", "export const util = 3;\n")
        .write_file("new.ts", "new\n")
        .focus_gained();
    e.keys("up up space down down");
    e.keys("right down right");
    e.snapshot("tree_changed_only");
}

#[test]
fn enter_on_a_file_opens_it_and_closes_the_tree_on_narrow_terminals() {
    let mut e = project();
    e.keys("end enter");
    assert_eq!(e.app().doc().name(), "README.md");
    e.assert_screen_lacks("SRC");
    e.keys("ctrl+t r");
    e.snapshot("tree_reveal_current_file");
}

#[test]
fn new_rename_and_delete() {
    let mut e = project();
    e.keys("ctrl+n");
    e.snapshot("tree_new_file_prompt");
    e.type_text("routes/home.ts").keys("enter");
    assert!(e.file_exists("src/routes/home.ts"));
    assert_eq!(e.app().doc().name(), "home.ts");

    e.keys("ctrl+t r r ctrl+u")
        .type_text("src/routes/index.ts")
        .keys("enter");
    assert!(e.file_exists("src/routes/index.ts"));
    assert_eq!(e.app().doc().name(), "index.ts");

    e.keys("d");
    e.assert_screen_contains("Delete src/routes/index.ts?");
    e.keys("enter");
    assert!(e.file_exists("src/routes/index.ts"));
    e.keys("d left enter");
    assert!(!e.file_exists("src/routes/index.ts"));
}

#[test]
fn c_duplicates_the_selected_file_or_folder_next_to_it() {
    let mut e = project();
    e.keys("enter down down c");
    assert_eq!(e.read_file("src/app+1.ts"), "export const app = 1;\n");
    e.keys("c");
    assert!(e.file_exists("src/app+2.ts"));
    e.snapshot("tree_duplicate_file");
    e.keys("home c");
    assert_eq!(e.read_file("src+1/lib/util.ts"), "export const util = 2;\n");
    e.assert_screen_contains("Duplicated to src+1");
}

#[test]
fn cut_and_paste_moves_a_file_and_the_open_document_with_it() {
    let mut e = project();
    e.keys("end enter ctrl+t f ctrl+x");
    e.assert_screen_contains("Cut README.md");
    e.keys("home ctrl+v");
    assert!(!e.file_exists("README.md"));
    assert_eq!(e.read_file("src/README.md"), "# demo\n");
    let path = e.app().doc().path.clone().unwrap();
    assert!(path.ends_with("src/README.md"));
    e.keys("ctrl+v");
    e.assert_screen_contains("Nothing to paste");
}

#[test]
fn copy_and_paste_puts_a_copy_in_the_selected_folder() {
    let mut e = project();
    e.keys("enter down down ctrl+c up ctrl+v");
    assert!(e.file_exists("src/app.ts"));
    assert_eq!(e.read_file("src/lib/app.ts"), "export const app = 1;\n");
    e.keys("ctrl+v");
    assert!(e.file_exists("src/lib/app+1.ts"));
    e.snapshot("tree_paste_copy");
    e.keys("home ctrl+c ctrl+v");
    e.assert_screen_contains("Cannot paste src into itself");
}

#[test]
fn show_full_path_shows_the_absolute_path_of_the_file() {
    let mut e = Harness::builder()
        .size(200, 12)
        .file("src/app.ts", "export const app = 1;\n")
        .open("src/app.ts")
        .start();
    e.command("file.showPath");
    let expected = e.root().join("src/app.ts").to_string_lossy().into_owned();
    e.assert_screen_contains(&expected);
}

#[test]
fn a_click_on_a_button_answers_a_question() {
    let mut e = Harness::builder()
        .size(60, 12)
        .file("old.txt", "old\n")
        .file("new.txt", "new\n")
        .start();
    e.keys("down d");
    let row = (0..12)
        .find(|y| e.screen().line(*y).contains(" Yes "))
        .unwrap();
    let line = e.screen().line(row);
    let column = line[..line.find("Yes").unwrap()].chars().count() as u16;
    e.click(column, row);
    assert!(!e.file_exists("old.txt"));
    assert!(e.file_exists("new.txt"));
}

#[test]
fn mouse_click_on_a_folder_toggles_it() {
    let mut e = project();
    e.click(4, 3);
    e.assert_screen_contains("lib");
    e.click(4, 3);
    e.assert_screen_lacks("lib");
}

#[test]
fn f_and_g_search_in_the_selected_folder() {
    let mut e = Harness::builder()
        .size(90, 14)
        .file("src/app.ts", "export const app = util();\n")
        .file("src/lib/util.ts", "export const util = () => app;\n")
        .file("src/lib/util.test.ts", "util();\n")
        .file("docs/app.md", "app\n")
        .start();
    e.keys("down f");
    e.assert_screen_contains("Find file in src/");
    e.assert_screen_lacks("docs/app.md");
    e.keys("tab").type_text("!*.test.ts");
    e.snapshot("tree_files_in_folder");
    e.keys("esc enter down g").type_text("app");
    e.assert_screen_contains("Live grep in src/lib/");
    e.assert_screen_contains("src/lib/util.ts:1");
    e.assert_screen_lacks("src/app.ts:1");
    e.assert_screen_lacks("util.test.ts");
    e.snapshot("tree_grep_in_folder");
}

#[test]
fn the_tree_title_and_status_label_take_the_tree_color_when_focused() {
    let mut e = Harness::builder().size(40, 5).file("a.txt", "a\n").start();
    e.snapshot_styles("tree_focus_color");
}

#[test]
fn deep_names_scroll_the_tree_sideways_to_fit() {
    let mut e = Harness::builder()
        .size(60, 10)
        .file(
            "packages/web/src/components/forms/inputs/DatePicker.tsx",
            "x\n",
        )
        .file("README.md", "# demo\n")
        .start();
    e.keys("right down right down right down right down right down right down");
    e.snapshot("tree_deep_name_scrolled");
    e.keys("home");
    e.snapshot("tree_deep_name_scrolled_back");
}

fn tree_width(e: &mut Harness) -> u16 {
    e.screen();
    e.app().layout.sidebar.map(|area| area.w).unwrap_or(0)
}

#[test]
fn brackets_and_dragging_the_edge_resize_the_tree() {
    let mut e = project();
    let automatic = tree_width(&mut e);
    e.keys("]");
    assert_eq!(tree_width(&mut e), automatic + 4);
    e.keys("[ [");
    assert_eq!(tree_width(&mut e), automatic - 4);
    e.drag((automatic - 5, 3), (33, 3));
    e.snapshot("tree_resized");
    assert_eq!(tree_width(&mut e), 34);
    e.drag((34, 3), (2, 3));
    assert_eq!(tree_width(&mut e), 12);
    e.drag((11, 3), (69, 3));
    assert_eq!(tree_width(&mut e), 50);
    e.command("tree.autoWidth");
    assert_eq!(tree_width(&mut e), automatic);
    e.click(automatic - 1, 3);
    assert_eq!(e.app().focus, yate::app::Focus::Tree);
    assert_eq!(e.app().doc().name(), "untitled");
}

#[test]
fn tree_width_is_an_option() {
    let mut e = Harness::builder()
        .size(70, 6)
        .file("a.txt", "a\n")
        .config("yate.json", r#"{ "options": { "treeWidth": 30 } }"#)
        .start();
    assert_eq!(tree_width(&mut e), 30);
}
