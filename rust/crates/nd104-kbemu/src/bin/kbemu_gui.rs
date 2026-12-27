//! Stand-alone emulator window: the same panel Chilkey ND104 Studio shows on its Emulator page.
use eframe::egui;
use nd104_kbemu::gui::{install_fonts, EmuPanel};

struct Win(EmuPanel);

impl eframe::App for Win {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| self.0.ui(ui));
    }
}

fn main() -> eframe::Result {
    let panel = EmuPanel::new(std::env::args().nth(1));
    eframe::run_native(
        "ND104 keyboard emulator",
        eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([1500.0, 1150.0]), vsync: false, ..Default::default() },
        Box::new(|cc| {
            install_fonts(&cc.egui_ctx);
            Ok(Box::new(Win(panel)))
        }),
    )
}
