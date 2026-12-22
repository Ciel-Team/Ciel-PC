//! Feeds the visualizer while it is on screen.

use std::rc::Rc;

use slint::{ComponentHandle, Model, VecModel};

use crate::{App, Visual};

pub(super) fn join(app: &App) {
    let bars = Rc::new(VecModel::from(vec![0.0_f32; ciel_audio::BARS]));
    let view = app.global::<Visual>();
    view.set_bars(bars.clone().into());
    view.on_tick(move || {
        // Only what moved, so a silent song draws nothing again.
        for (at, level) in ciel_audio::levels().into_iter().enumerate() {
            if bars.row_data(at) != Some(level) {
                bars.set_row_data(at, level);
            }
        }
    });
}
