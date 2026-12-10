use crate::preferences;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use winit::{dpi::{PhysicalPosition, PhysicalSize}, monitor::MonitorHandle, window::Window};

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Geometry {
    position: Option<[i32; 2]>,
    size: [f64; 2],
    maximized: bool,
}

pub struct WindowState {
    path: PathBuf,
    geometry: Option<Geometry>,
}

impl WindowState {
    pub fn open(path: PathBuf, window: Option<&Window>) -> Self {
        let geometry: Option<Geometry> = preferences::read(&path);
        if let (Some(saved), Some(window)) = (geometry, window) {
            saved.restore(window);
        }
        Self { path, geometry }
    }

    pub fn capture(&mut self, window: &Window) {
        if window.is_minimized() == Some(true) { return; }
        if window.is_maximized() {
            if let Some(geometry) = &mut self.geometry { geometry.maximized = true; }
            return;
        }
        let size = window.inner_size().to_logical::<f64>(window.scale_factor());
        if size.width <= 0.0 || size.height <= 0.0 { return; }
        let position = window.outer_position().ok().map(|pos| [pos.x, pos.y]);
        self.geometry = Some(Geometry { position, size: [size.width, size.height], maximized: false });
    }

    pub fn save(&self) {
        if let Some(geometry) = self.geometry { let _ = preferences::write(&self.path, &geometry); }
    }
}

impl Geometry {
    fn restore(self, window: &Window) {
        if self.size.iter().any(|n| !n.is_finite() || *n <= 0.0) { return; }
        let Some((monitor, area)) = window.available_monitors().map(|m| {
            let area = work_area(&m);
            (m, area)
        }).min_by_key(|(_, area)| self.position.map_or(0, |p| area.distance(p))) else {
            let _ = window.request_inner_size(winit::dpi::LogicalSize::new(self.size[0], self.size[1]));
            window.set_maximized(self.maximized);
            return;
        };
        let client = window.inner_size();
        let outer = window.outer_size();
        let scale = monitor.scale_factor();
        let frame_scale = scale / window.scale_factor();
        let frame = [outer.width.saturating_sub(client.width), outer.height.saturating_sub(client.height)]
            .map(|px| (f64::from(px) * frame_scale).ceil() as i64);
        let size = [0, 1].map(|i| ((self.size[i] * scale).round() as i64)
            .clamp(1, (area.max[i] - area.min[i] - frame[i]).max(1)));
        if let Some(pos) = self.position {
            let outer = [size[0] + frame[0], size[1] + frame[1]];
            let [x, y] = area.visible_position(pos, outer, frame[1].max(1));
            window.set_outer_position(PhysicalPosition::new(x, y));
        }
        let _ = window.request_inner_size(PhysicalSize::new(size[0] as u32, size[1] as u32));
        window.set_maximized(self.maximized);
    }
}

#[derive(Clone, Copy)]
struct WorkArea { min: [i64; 2], max: [i64; 2] }

impl WorkArea {
    fn distance(self, position: [i32; 2]) -> i64 {
        (0..2).map(|i| {
            let p = i64::from(position[i]);
            (p - p.clamp(self.min[i], self.max[i] - 1)).abs()
        }).sum()
    }

    fn visible_position(self, position: [i32; 2], outer: [i64; 2], title_height: i64) -> [i32; 2] {
        let [x, y] = position.map(i64::from);
        // Check the whole width of the title bar and its top edge independently of the body.
        let right = (self.max[0] - outer[0]).max(self.min[0]);
        let title_visible = (self.min[0]..=right).contains(&x) &&
            y >= self.min[1] && y + title_height <= self.max[1];
        if title_visible { return position; }
        let bottom = (self.max[1] - outer[1]).max(self.min[1]);
        [x.clamp(self.min[0], right) as i32, y.clamp(self.min[1], bottom) as i32]
    }
}

fn work_area(monitor: &MonitorHandle) -> WorkArea {
    let position = monitor.position();
    let size = monitor.size();
    let [x, y] = [position.x, position.y].map(i64::from);
    #[cfg(windows)]
    {
        use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromPoint,
        }};
        let point = POINT { x: (x + i64::from(size.width) / 2) as i32, y: (y + i64::from(size.height) / 2) as i32 };
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let handle = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONULL) };
        if !handle.is_null() && unsafe { GetMonitorInfoW(handle, &mut info) } != 0 {
            let rect = info.rcWork;
            return WorkArea { min: [rect.left, rect.top].map(i64::from), max: [rect.right, rect.bottom].map(i64::from) };
        }
    }
    WorkArea { min: [x, y], max: [x + i64::from(size.width), y + i64::from(size.height)] }
}

#[cfg(test)]
#[test]
fn title_bar_stays_inside_the_work_area_after_a_monitor_change() {
    let area = WorkArea { min: [0, 40], max: [1920, 1080] };
    assert_eq!(area.visible_position([200, 150], [800, 700], 32), [200, 150]);
    assert_eq!(area.visible_position([200, 900], [800, 700], 32), [200, 900]);
    assert_eq!(area.visible_position([1800, -180], [800, 700], 32), [1120, 40]);
    assert_eq!(area.visible_position([40, 1060], [800, 700], 32), [40, 380]);
    assert_eq!(area.visible_position([-2000, 1100], [800, 700], 32), [0, 380]);
    let secondary = WorkArea { min: [-1920, 0], max: [0, 1080] };
    assert_eq!(secondary.visible_position([-1550, 80], [800, 700], 32), [-1550, 80]);
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "opens a Windows GUI window; set LILYPAD_DESKTOP_TEST_DIR"]
fn native_window_restores_size_and_recovers_an_offscreen_title_bar() {
    use eframe::egui;
    struct Probe { state: WindowState, checked: bool }

    impl eframe::App for Probe {
        fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
            let window = frame.winit_window().unwrap();
            let monitor = window.current_monitor().unwrap();
            let area = work_area(&monitor);
            let pos = window.outer_position().unwrap();
            let rect = window.outer_size();
            let client = window.inner_size();
            let logical = client.to_logical::<f64>(window.scale_factor());
            assert!((logical.width - 520.0).abs() <= 1.0, "{logical:?}");
            assert!((logical.height - 430.0).abs() <= 1.0, "{logical:?}");
            assert_eq!(area.visible_position([pos.x, pos.y], [rect.width.into(), rect.height.into()],
                rect.height.saturating_sub(client.height).max(1).into()), [pos.x, pos.y]);
            self.state.capture(window);
            self.checked = true;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }

        fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
            assert!(self.checked);
            self.state.save();
        }
    }

    let path = PathBuf::from(std::env::var_os("LILYPAD_DESKTOP_TEST_DIR").unwrap()).join("window.json");
    preferences::write(&path, &Geometry { position: Some([100_000, -100_000]), size: [520.0, 430.0], maximized: false }).unwrap();
    let input = path.clone();
    eframe::run_native("lilypad · window verification", crate::desktop_qa::options(), Box::new(move |cc| {
        let state = WindowState::open(input, cc.winit_window().map(std::sync::Arc::as_ref));
        Ok(Box::new(Probe { state, checked: false }))
    })).unwrap();
    let new: Geometry = preferences::read(&path).unwrap();
    assert_ne!(new.position, Some([100_000, -100_000]));
}
