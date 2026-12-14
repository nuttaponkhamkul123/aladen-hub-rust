use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlobalHotkeyAction {
    ToggleSummon,
    OpenColorPicker,
    OpenOcr,
    OpenAiAsk,
}

#[derive(Default)]
struct HotkeyState {
    started: bool,
    ctx: Option<egui::Context>,
    queue: Vec<GlobalHotkeyAction>,
}

fn state() -> &'static Mutex<HotkeyState> {
    static STATE: OnceLock<Mutex<HotkeyState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(HotkeyState::default()))
}

pub fn ensure_started(ctx: &egui::Context) {
    let Ok(mut g) = state().lock() else {
        return;
    };
    g.ctx = Some(ctx.clone());
    if g.started {
        return;
    }
    g.started = true;
    drop(g);

    #[cfg(windows)]
    std::thread::Builder::new()
        .name("global-hotkeys".into())
        .spawn(run_windows_hotkey_loop)
        .ok();
}

pub fn take_actions() -> Vec<GlobalHotkeyAction> {
    let Ok(mut g) = state().lock() else {
        return Vec::new();
    };
    std::mem::take(&mut g.queue)
}

#[cfg(windows)]
fn run_windows_hotkey_loop() {
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_NOREPEAT: u32 = 0x4000;
    const WM_HOTKEY: u32 = 0x0312;

    const VK_SPACE: u32 = 0x20;
    const VK_A: u32 = 0x41;
    const VK_C: u32 = 0x43;
    const VK_O: u32 = 0x4F;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: isize,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: Point,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterHotKey(hwnd: isize, id: i32, fs_modifiers: u32, vk: u32) -> i32;
        fn UnregisterHotKey(hwnd: isize, id: i32) -> i32;
        #[allow(clashing_extern_declarations)]
        fn GetMessageW(lp_msg: *mut Msg, hwnd: isize, min: u32, max: u32) -> i32;
    }

    let mods = MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT;
    unsafe {
        let _ = RegisterHotKey(0, 1, mods, VK_SPACE);
        let _ = RegisterHotKey(0, 2, mods, VK_C);
        let _ = RegisterHotKey(0, 3, mods, VK_O);
        let _ = RegisterHotKey(0, 4, mods, VK_A);

        let mut msg = std::mem::zeroed::<Msg>();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            if msg.message == WM_HOTKEY {
                let action = match msg.w_param {
                    1 => Some(GlobalHotkeyAction::ToggleSummon),
                    2 => Some(GlobalHotkeyAction::OpenColorPicker),
                    3 => Some(GlobalHotkeyAction::OpenOcr),
                    4 => Some(GlobalHotkeyAction::OpenAiAsk),
                    _ => None,
                };
                if let Some(act) = action {
                    if let Ok(mut g) = state().lock() {
                        g.queue.push(act);
                        if let Some(ref ctx) = g.ctx {
                            ctx.request_repaint();
                        }
                    }
                }
            }
        }

        let _ = UnregisterHotKey(0, 1);
        let _ = UnregisterHotKey(0, 2);
        let _ = UnregisterHotKey(0, 3);
        let _ = UnregisterHotKey(0, 4);
    }
}
