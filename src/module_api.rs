use crate::app::HubState;
use egui::{Context, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ModuleCategory {
    System,
    Productivity,
    Tools,
    Media,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum BadgeTone {
    Accent,
    Success,
    Warning,
    Danger,
}

#[derive(Debug, Clone)]
pub struct ModuleBadge {
    pub text: String,
    pub tone: BadgeTone,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ModuleMeta {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub icon: &'static str,
    pub category: ModuleCategory,
    pub default_pinned: bool,
}

pub trait HubModule {
    fn meta(&self) -> ModuleMeta;
    fn render(&self, ui: &mut Ui, ctx: &Context, state: &mut HubState);
    fn badge(&self, _state: &HubState) -> Option<ModuleBadge> {
        None
    }
    #[allow(dead_code)]
    fn render_mini_detail(&self, _ui: &mut Ui, _state: &mut HubState) {}
}
