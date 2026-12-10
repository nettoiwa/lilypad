use super::*;
use std::{collections::VecDeque, time::Duration};

struct TableRun {
    editor: Editor,
    dir: PathBuf,
    phase: usize,
    events: VecDeque<Vec<egui::Event>>,
    feeding_events: bool,
    original_assets: HashMap<PathBuf, Vec<u8>>,
}

fn key(key: Key, modifiers: Modifiers) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

impl TableRun {
    fn image(&self, name: &str) -> usize {
        self.editor.doc.atoms.iter().position(|atom| atom.picture.as_ref().is_some_and(|p| p.alt == name))
            .unwrap_or_else(|| panic!("image {name} disappeared"))
    }

    fn picture(&self, name: &str) -> &document::Picture {
        self.editor.doc.atoms[self.image(name)].picture.as_deref().unwrap()
    }

    fn row(&self) -> usize {
        self.editor.doc.atoms.iter().position(|atom| atom.block == Block::TableHead).expect("no table")
    }

    fn column(&self, slot: usize) -> Vec<&str> {
        self.editor.doc.atoms[self.editor.doc.cell(self.row(), slot).unwrap()].iter()
            .filter_map(|atom| atom.picture.as_ref().map(|p| p.alt.as_str())).collect()
    }

    fn cell_at(&self, col: usize) -> egui::Pos2 {
        self.editor.picture_ui.cell_rect(self.row(), col).expect("table cell is not laid out").center()
    }

    fn image_at(&self, name: &str) -> egui::Rect {
        self.editor.picture_ui.picture_rect(self.image(name)).expect("image is not visible")
    }

    fn pointer_sequence(&mut self, from: egui::Pos2, to: egui::Pos2, drag: bool) {
        self.events.push_back(vec![egui::Event::PointerMoved(from)]);
        self.events.push_back(vec![button(from, true)]);
        if drag {
            for step in [0.20, 0.65, 1.0] {
                self.events.push_back(vec![egui::Event::PointerMoved(from.lerp(to, step))]);
            }
        }
        self.events.push_back(vec![button(to, false)]);
    }

    fn assets(&self) -> HashMap<PathBuf, Vec<u8>> {
        fs::read_dir(self.dir.join("_assets")).unwrap().map(|entry| {
            let path = entry.unwrap().path();
            let bytes = fs::read(&path).unwrap();
            (path, bytes)
        }).collect()
    }
}

impl eframe::App for TableRun {
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        // Feed only this window's test input. The system mouse and clipboard stay available.
        let next = self.events.pop_front();
        self.feeding_events = next.is_some();
        input.events = next.unwrap_or_default();
        input.focused = true;
    }

    fn ui(&mut self, root: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.editor.ui(root, frame);
        let ctx = root.ctx();
        if !self.feeding_events && !ctx.will_discard() {
            match self.phase {
                0 => self.events.push_back(vec![key(Key::Enter, Modifiers::NONE)]),
                1 => {
                    let row = self.row();
                    assert_eq!(self.editor.doc.cells(row).count(), 2);
                    assert_eq!(self.editor.doc.atoms.iter().filter(|a| a.ch == '\n' && a.block.table()).count(), 1);
                    self.editor.set_selection(Selection::caret(self.editor.doc.len()));
                    self.editor.import_image(&self.dir.join("first.png")).unwrap();
                }
                2 => self.pointer_sequence(self.image_at("first").center(), self.cell_at(0), true),
                3 => {
                    assert_eq!(self.column(0), ["first"], "drop into an initially empty table");
                    self.events.push_back(vec![key(Key::Tab, Modifiers::NONE)]);
                }
                4 => {
                    let cell = self.editor.doc.cell(self.row(), 1).unwrap();
                    assert_eq!(self.editor.selection.head, cell.start);
                    self.editor.import_image(&self.dir.join("second.png")).unwrap();
                    self.original_assets = self.assets();
                    assert_eq!(self.original_assets.len(), 2);
                }
                5 => self.pointer_sequence(self.image_at("first").center(), self.image_at("second").center(), true),
                6 => {
                    assert_eq!(self.column(0), ["second"]);
                    assert_eq!(self.column(1), ["first"]);
                    self.events.push_back(vec![key(Key::Z, Modifiers::COMMAND)]);
                }
                7 => {
                    assert_eq!(self.column(0), ["first"]);
                    self.events.push_back(vec![key(Key::Y, Modifiers::COMMAND)]);
                }
                8 => {
                    assert_eq!(self.column(0), ["second"]);
                    assert_eq!(self.editor.selected_picture(), Some(self.image("first")));
                    let corner = self.image_at("first").right_bottom() - egui::vec2(5.0, 5.0);
                    self.pointer_sequence(corner, corner - egui::vec2(80.0, 32.0), true);
                }
                9 => {
                    assert!(self.picture("first").width.is_some());
                    let center = self.image_at("second").center();
                    self.pointer_sequence(center, center, false);
                }
                10 => {
                    let corner = self.image_at("second").right_bottom() - egui::vec2(5.0, 5.0);
                    self.pointer_sequence(corner, corner - egui::vec2(58.0, 20.0), true);
                }
                11 => {
                    assert!(self.picture("second").width.is_some());
                    let cell = self.editor.picture_ui.cell_rect(self.row(), 1).unwrap();
                    let above = egui::pos2(cell.center().x, cell.top() - 10.0);
                    self.pointer_sequence(self.image_at("first").center(), above, true);
                }
                12 => {
                    assert!(!self.editor.doc.block(self.image("first")).table());
                    assert!(self.column(1).is_empty());
                    self.pointer_sequence(self.image_at("first").center(), self.cell_at(1), true);
                }
                13 => {
                    assert_eq!(self.column(0), ["second"]);
                    assert_eq!(self.column(1), ["first"]);
                    assert!(self.picture("first").width.is_some());
                    assert_eq!(self.assets(), self.original_assets, "drag and resize must reuse the assets");
                    self.events.push_back(vec![key(Key::S, Modifiers::COMMAND)]);
                }
                14 => {
                    assert!(!self.editor.dirty());
                    assert_eq!(markdown::parse(&fs::read_to_string(self.dir.join("table.md")).unwrap()), self.editor.doc);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                _ => {}
            }
            self.phase += 1;
        }
        ctx.request_repaint_after(Duration::from_millis(32));
    }
}

struct Reopen { editor: Editor, frames: usize }

impl eframe::App for Reopen {
    fn ui(&mut self, root: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.editor.ui(root, frame);
        if self.frames == 2 {
            let path = self.editor.path.as_ref().unwrap();
            let rows: Vec<_> = fs::read_to_string(path).unwrap().lines()
                .filter(|line| line.starts_with('|')).map(str::to_owned).collect();
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[1], "| --- | --- |");
            let first = rows[0].find("![first]").unwrap();
            let second = rows[0].find("![second]").unwrap();
            assert!(second < first);
            for atom in self.editor.doc.atoms.iter().filter(|atom| atom.picture.is_some()) {
                let picture = atom.picture.as_ref().unwrap();
                assert!(picture.width.is_some());
                assert!(picture.local_path(path.parent().unwrap()).unwrap().is_file());
            }
            assert_eq!(self.editor.doc.atoms.iter().filter(|atom| atom.picture.is_some()).count(), 2);
            root.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.frames += 1;
        root.ctx().request_repaint_after(Duration::from_millis(32));
    }
}

pub(super) fn options() -> eframe::NativeOptions {
    use winit::platform::windows::EventLoopBuilderExtWindows as _;
    eframe::NativeOptions {
        event_loop_builder: Some(Box::new(|builder| { builder.with_any_thread(true); })),
        viewport: egui::ViewportBuilder::default().with_inner_size([780.0, 720.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    }
}

fn editor(ctx: &egui::Context, path: PathBuf) -> Editor {
    canvas::setup(ctx);
    let catalog = TypefaceCatalog::load();
    let mut editor = Editor { font_family: catalog.default_family(), catalog: Some(catalog), ..Default::default() };
    editor.apply_typefaces(ctx, None);
    editor.open(path).unwrap();
    editor
}

#[test]
#[ignore = "opens Windows GUI windows; set LILYPAD_DESKTOP_TEST_DIR and isolate APPDATA"]
fn native_table_picture_round_trip() {
    let dir = PathBuf::from(std::env::var_os("LILYPAD_DESKTOP_TEST_DIR").expect("test output directory"));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("table.md");
    fs::write(&path, "Начало\n\nКонец").unwrap();
    for (name, color) in [("first", [53, 102, 79]), ("second", [84, 121, 160])] {
        image::RgbImage::from_pixel(360, 150, image::Rgb(color)).save(dir.join(format!("{name}.png"))).unwrap();
    }
    let first_path = path.clone();
    let test_dir = dir;
    eframe::run_native("lilypad · table verification", options(), Box::new(move |cc| {
        let mut editor = editor(&cc.egui_ctx, first_path);
        editor.show(Dialog::Table { columns: "2".into(), rows: "1".into() });
        Ok(Box::new(TableRun { editor, dir: test_dir, phase: 0, events: VecDeque::new(),
            feeding_events: false, original_assets: HashMap::new() }))
    })).unwrap();
    eframe::run_native("lilypad · reopen verification", options(), Box::new(move |cc| {
        Ok(Box::new(Reopen { editor: editor(&cc.egui_ctx, path), frames: 0 }))
    })).unwrap();
}

#[test]
#[ignore = "opens a Windows GUI window; set LILYPAD_DESKTOP_TEST_DIR and isolate APPDATA"]
fn native_decoration_can_be_toggled_with_the_document_open() {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::{Foundation::{HWND, LPARAM, POINT, RECT},
        Graphics::Gdi::{ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
        UI::WindowsAndMessaging::{GetClientRect, HTMAXBUTTON, HTTOPLEFT, SendMessageW, WM_NCHITTEST,
            WM_NCLBUTTONDOWN, WM_NCLBUTTONUP}};

    struct Probe { editor: Editor, phase: usize, frames: usize }

    impl eframe::App for Probe {
        fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
            self.editor.ui(ui, frame);
            let window = frame.winit_window().unwrap();
            let ctx = ui.ctx();
            let RawWindowHandle::Win32(handle) = window.window_handle().unwrap().as_raw() else { unreachable!() };
            let hwnd = handle.hwnd.get() as HWND;
            let screen_point = |x, y| {
                let mut point = POINT { x, y };
                assert_ne!(unsafe { ClientToScreen(hwnd, &mut point) }, 0);
                ((point.y as u16 as u32) << 16 | point.x as u16 as u32) as LPARAM
            };
            self.frames += 1;
            assert!(self.frames < 250, "window did not reach phase {}", self.phase);
            assert_eq!(markdown::write(&self.editor.doc), "Рабочий документ");
            match self.phase {
                0 if self.frames > 2 => {
                    assert!(window.is_decorated());
                    self.editor.safe_action(ctx, Action::ToggleDecoration);
                }
                1 if !window.is_decorated() => {
                    assert_eq!(self.editor.bar_bottom, chrome::CAPTION_HEIGHT);
                    assert_eq!(unsafe { SendMessageW(hwnd, WM_NCHITTEST, 0, screen_point(1, 1)) }, HTTOPLEFT as isize);
                    let center = self.editor.caption_maximize.unwrap().center() * ctx.pixels_per_point();
                    let point = screen_point(center.x.round() as i32, center.y.round() as i32);
                    assert_eq!(unsafe { SendMessageW(hwnd, WM_NCHITTEST, 0, point) }, HTMAXBUTTON as isize);
                    unsafe {
                        SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTMAXBUTTON as usize, point);
                        SendMessageW(hwnd, WM_NCLBUTTONUP, HTMAXBUTTON as usize, point);
                    }
                }
                2 if window.is_maximized() => {
                    let mut client = RECT::default();
                    let mut origin = POINT::default();
                    let mut monitor = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
                    unsafe {
                        assert_ne!(GetClientRect(hwnd, &mut client), 0);
                        assert_ne!(ClientToScreen(hwnd, &mut origin), 0);
                        assert_ne!(GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut monitor), 0);
                    }
                    assert!(origin.x >= monitor.rcWork.left && origin.y >= monitor.rcWork.top);
                    assert!(origin.x + client.right <= monitor.rcWork.right);
                    assert!(origin.y + client.bottom <= monitor.rcWork.bottom);
                    self.editor.safe_action(ctx, Action::ToggleDecoration);
                }
                3 if window.is_decorated() => {
                    assert!(window.is_maximized());
                    self.editor.safe_action(ctx, Action::ToggleDecoration);
                }
                4 if !window.is_decorated() => {
                    assert!(window.is_maximized());
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                }
                5 if !window.is_maximized() => self.editor.safe_action(ctx, Action::ToggleDecoration),
                6 if window.is_decorated() => {
                    assert!(self.editor.dirty());
                    self.editor.accepted_close = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                _ => {
                    ctx.request_repaint_after(Duration::from_millis(32));
                    return;
                }
            }
            self.phase += 1;
            ctx.request_repaint_after(Duration::from_millis(32));
        }

        fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { assert_eq!(self.phase, 7); }
    }

    let dir = PathBuf::from(std::env::var_os("LILYPAD_DESKTOP_TEST_DIR").unwrap());
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("decoration.md");
    fs::write(&path, "Начальный документ").unwrap();
    eframe::run_native("lilypad · decoration verification", options(), Box::new(move |cc| {
        let mut editor = editor(&cc.egui_ctx, path);
        editor.doc = markdown::parse("Рабочий документ");
        Ok(Box::new(Probe { editor, phase: 0, frames: 0 }))
    })).unwrap();
}

#[test]
#[ignore = "opens a Windows GUI window"]
fn windows_ctrl_v_requests_one_paste_before_key_release() {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{GetKeyboardState, SetKeyboardState, VK_CONTROL, VK_MENU, VK_V},
        WindowsAndMessaging::{SendMessageW, WM_KEYDOWN, WM_KEYUP},
    };

    #[derive(Default)]
    struct Probe { chrome: platform::WindowChrome, phase: usize }

    impl eframe::App for Probe {
        fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
            if self.phase >= 2 { return; }
            let window = frame.winit_window().unwrap();
            self.chrome.sync(window, ui.ctx(), self.phase == 0);
            let RawWindowHandle::Win32(handle) = window.window_handle().unwrap().as_raw() else { unreachable!() };
            let hwnd = handle.hwnd.get() as _;
            let mut original = [0; 256];
            assert_ne!(unsafe { GetKeyboardState(original.as_mut_ptr()) }, 0);
            let mut pressed = original;
            pressed[VK_CONTROL as usize] = 0x80;
            pressed[VK_MENU as usize] = 0;
            let mut released = pressed;
            released[VK_CONTROL as usize] = 0;

            let mut requests = [0; 2];
            for (index, enabled) in [false, true].into_iter().enumerate() {
                self.chrome.enable_document_paste(enabled);
                unsafe {
                    SetKeyboardState(pressed.as_ptr());
                    SendMessageW(hwnd, WM_KEYDOWN, VK_V as usize, (0x2f << 16) | 1);
                    requests[index] = self.chrome.take_paste_requests();
                    // Release Ctrl before V to exercise the ordering that loses the egui shortcut.
                    SetKeyboardState(released.as_ptr());
                    SendMessageW(hwnd, WM_KEYUP, VK_V as usize, (0xc02f0001_u32 as i32) as isize);
                    SetKeyboardState(original.as_ptr());
                }
            }
            assert_eq!(requests, [0, 1]);
            assert_eq!(self.chrome.take_paste_requests(), 0);
            self.phase += 1;
            if self.phase == 2 { ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close); }
            else { ui.ctx().request_repaint(); }
        }

        fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { assert_eq!(self.phase, 2); }
    }

    eframe::run_native("lilypad · clipboard shortcut verification", options(), Box::new(|_| {
        Ok(Box::new(Probe::default()))
    })).unwrap();
}
