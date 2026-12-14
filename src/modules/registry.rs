use crate::module_api::HubModule;
use crate::modules::{
    agent_hud::AgentHudModule, ai_ask::AiAskModule, api_tester::ApiTesterModule,
    bluetooth::BluetoothModule, calculator::CalculatorModule, clipboard::ClipboardModule,
    colorpicker::ColorPickerModule, dev_scratch::DevScratchModule, diff_regex::DiffRegexModule,
    file_drop::FileDropModule, launcher::LauncherModule, media::MediaModule,
    monitor::MonitorModule, notes::NotesModule, ocr::OcrModule, ports::PortsModule,
    quick_actions::QuickActionsModule, quick_send::QuickSendModule, settings::SettingsModule,
    snippets::SnippetsModule,
    tasks::TasksModule, timer::TimerModule,
};

pub struct ModuleRegistry {
    modules: Vec<Box<dyn HubModule>>,
}

impl ModuleRegistry {
    pub fn new() -> Self {
        let mut reg = Self {
            modules: Vec::new(),
        };
        reg.register(Box::new(LauncherModule));
        reg.register(Box::new(MonitorModule));
        reg.register(Box::new(ClipboardModule));
        reg.register(Box::new(CalculatorModule));
        reg.register(Box::new(TimerModule));
        reg.register(Box::new(ColorPickerModule));
        reg.register(Box::new(NotesModule));
        reg.register(Box::new(DevScratchModule));
        reg.register(Box::new(PortsModule));
        reg.register(Box::new(MediaModule));
        reg.register(Box::new(OcrModule));
        reg.register(Box::new(AiAskModule));
        reg.register(Box::new(AgentHudModule));
        reg.register(Box::new(BluetoothModule));
        reg.register(Box::new(SnippetsModule));
        reg.register(Box::new(TasksModule));
        reg.register(Box::new(ApiTesterModule));
        reg.register(Box::new(QuickActionsModule));
        reg.register(Box::new(DiffRegexModule));
        reg.register(Box::new(FileDropModule));
        reg.register(Box::new(QuickSendModule));
        reg.register(Box::new(SettingsModule));
        reg
    }

    pub fn register(&mut self, module: Box<dyn HubModule>) {
        self.modules.push(module);
    }

    pub fn get(&self, id: &str) -> Option<&dyn HubModule> {
        self.modules
            .iter()
            .find(|m| m.meta().id == id)
            .map(|m| m.as_ref())
    }

    pub fn all(&self) -> &[Box<dyn HubModule>] {
        &self.modules
    }
}
