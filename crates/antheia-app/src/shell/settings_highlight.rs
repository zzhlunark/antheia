//! 外观设置中随主题更新的高亮色板。

use antheia_theme::{HighlightPreset, Theme};
use cpui::Ui;

use super::look::{hover, rgb, selected_bg};

pub(super) fn picker(
    ui: &mut Ui<'_>,
    t: &Theme,
    current: HighlightPreset,
    width: f32,
) -> Option<HighlightPreset> {
    let mut picked = None;
    let cols = if width >= 352.0 {
        4
    } else if width >= 265.0 {
        3
    } else {
        2
    };
    let card_hover = hover(t);
    let hair = super::look::hair(ui);
    ui.grid_cols(cols).w_fill().gap(8).children(|ui| {
        for (preset, name) in HighlightPreset::ALL {
            let selected = preset == current;
            let color = rgb(preset.color(t.appearance));
            let text = if selected { t.accent } else { t.text_muted };
            let response = ui
                .row()
                .w_fill()
                .min_w(82)
                .h(34)
                .gap(8)
                .px(8)
                .items_center()
                .rounded(super::frame::SMALL_R)
                .bg(if selected {
                    selected_bg(t)
                } else {
                    rgb(t.surface)
                })
                .border(
                    hair,
                    if selected {
                        rgb(t.accent)
                    } else {
                        rgb(t.border)
                    },
                )
                .hover(move |style| style.bg(card_hover))
                .children_with_response(|ui| {
                    ui.row()
                        .size(16, 16)
                        .rounded(3)
                        .bg(color)
                        .border(1, rgb(t.border))
                        .children(|_| {});
                    ui.text(name)
                        .text_size(12)
                        .text_color(rgb(text))
                        .font_medium();
                })
                .1;
            super::tip::tip(&response, name);
            if response.clicked() && preset != current {
                picked = Some(preset);
            }
        }
    });
    picked
}
