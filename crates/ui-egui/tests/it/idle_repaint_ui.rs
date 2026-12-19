//! Idle repaint check: an editor left alone asks for no further frames. The Program monitor's
//! time strip used to oscillate its eased zoom between two fitted widths on every pass, so the
//! whole window repainted as fast as it could while idle.

use std::sync::mpsc::channel;

use crate::support::{Drive, build, builder, demo_session, driver, start};
use filmcraft_ui_egui::FilmcraftApp;

driver!(Driver);

impl Driver {
    fn demo() -> Self {
        let session = demo_session();
        let (tx, rx) = channel();
        let app = FilmcraftApp::new(session, &egui::Context::default()).with_control(rx);
        let harness = build(builder().with_step_dt(1.0 / 60.0), app);
        start(Driver { harness, tx })
    }
}

#[test]
fn idle_editor_requests_no_repeated_repaints() {
    let mut d = Driver::demo();
    // Let the monitors' first frames arrive and any start-up animation settle.
    d.frames(120);
    for pass in 0..12 {
        d.frames(1);
        let ctx = d.harness.ctx.clone();
        assert!(!ctx.has_requested_repaint(), "idle pass {pass} asked for another frame; causes: {:?}", ctx.repaint_causes());
    }
}
