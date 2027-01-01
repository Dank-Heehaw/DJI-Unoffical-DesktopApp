mod app;
mod device;
mod protocol;

use app::MicApp;
use device::spawn_worker;

fn main() -> eframe::Result {
    if std::env::args().any(|arg| arg == "--probe") {
        println!("{}", device::probe());
        return Ok(());
    }

    let device = spawn_worker();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([980.0, 720.0])
            .with_min_inner_size([820.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "DJI Mic Mini",
        options,
        Box::new(move |_cc| Ok(Box::new(MicApp::new(device)))),
    )
}
