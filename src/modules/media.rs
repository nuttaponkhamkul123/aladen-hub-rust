use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{primary_action, secondary_button};
use crate::ui_kit::{surface_card, text_muted};
use egui::{Context, RichText, Ui};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub struct MediaModule;

fn send_media_vk(vk_hex: &str) {
    let script = format!("$w = New-Object -ComObject WScript.Shell; $w.SendKeys([char]{vk_hex})");
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-Command", &script]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let _ = cmd.spawn();
}

impl HubModule for MediaModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "media",
            name: "Media",
            description: "Quick system audio & media transport controls",
            icon: "🔊",
            category: ModuleCategory::Media,
            default_pinned: false,
        }
    }

    fn render(&self, ui: &mut Ui, _ctx: &Context, state: &mut HubState) {
        surface_card(ui, |ui| {
            ui.label(RichText::new("Media Transport Controls").size(13.5).strong());
            ui.label(
                RichText::new("Control active playback and system mute")
                    .size(11.5)
                    .color(text_muted()),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if secondary_button(ui, "⏮ Prev").clicked() {
                    send_media_vk("0xB1");
                    state.notify("Previous track");
                }
                if primary_action(ui, "⏯ Play / Pause", true).clicked() {
                    send_media_vk("0xB3");
                    state.notify("Play / Pause");
                }
                if secondary_button(ui, "⏭ Next").clicked() {
                    send_media_vk("0xB0");
                    state.notify("Next track");
                }
                if secondary_button(ui, "🔇 Mute").clicked() {
                    send_media_vk("0xAD");
                    state.notify("Toggled mute");
                }
            });
        });
    }
}
