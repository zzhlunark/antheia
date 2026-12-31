//! 标题栏里的多标签：活动标签与卡片同色，顶角圆、底部两只外翻的脚与卡片顶边连成一体；
//! 其余标签只有文字，悬停出现淡底。放不下时先等分收窄到最小宽，再横向滚动并出现「全部标签」。
//! 未保存显示小圆点（悬停换成关闭）；中键关闭；拖动换位；点活动标签的名字弹出文件菜单。

use cpui::{FillRule, Path, StrokeStyle, Ui};

use super::controls::icon_button;
use super::frame::{ROW_R, TITLE_BUTTON};
use super::look::{hover, rgb};
use super::{Cmd, Workbench};

/// 标签的常规宽度与最小宽度（不含两侧的脚）。
pub(crate) const TAB_W: f32 = 168.0;
pub(crate) const TAB_MIN: f32 = 96.0;
/// 活动标签底部外翻的脚宽；相邻标签之间正好留出两只脚。
pub(crate) const FOOT: f32 = 8.0;
/// 标签高度（标签顶到卡片顶边）。
const TAB_H: f32 = 32.0;

/// 标签条怎么排：每个标签的宽度，放不下时是否要滚动。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fit {
    pub w: f32,
    pub overflow: bool,
}

impl Fit {
    /// 一个标签槽（标签加两只脚）的宽度。
    pub(crate) fn slot(self) -> f32 {
        self.w + 2.0 * FOOT
    }
}

/// `n` 个标签放进宽 `avail` 的地方：放得下用常规宽；放不下等分收窄，最窄 `TAB_MIN`；
/// 再放不下就保持最窄并滚动。
pub(crate) fn fit_tabs(n: usize, avail: f32) -> Fit {
    let slot = TAB_W + 2.0 * FOOT;
    if n == 0 || n as f32 * slot <= avail {
        return Fit { w: TAB_W, overflow: false };
    }
    let w = (avail / n as f32 - 2.0 * FOOT).floor();
    if w >= TAB_MIN {
        Fit { w, overflow: false }
    } else {
        Fit { w: TAB_MIN, overflow: true }
    }
}

/// 第 `n` 个标签（从 1 起）的下标：9 总是最后一个，超出的不动。
pub(crate) fn nth_tab(key: u8, len: usize) -> Option<usize> {
    match key {
        9 if len > 0 => Some(len - 1),
        1..=8 if (key as usize) <= len => Some(key as usize - 1),
        _ => None,
    }
}

/// 活动标签的外形：宽 `w` 的标签加两只脚，底边落在 `base`（卡片顶边）上。
fn tab_path(w: f32, base: f32, inset: f32) -> Path {
    let (l, r) = (FOOT + inset, FOOT + w - inset);
    let top = inset;
    let rr = super::frame::CARD_R;
    let mut p = Path::new();
    p.move_to(0.0, base)
        .quad_to(l, base, l, base - FOOT)
        .line_to(l, top + rr)
        .quad_to(l, top, l + rr, top)
        .line_to(r - rr, top)
        .quad_to(r, top, r, top + rr)
        .line_to(r, base - FOOT)
        .quad_to(r, base, w + 2.0 * FOOT, base);
    p
}

/// 一个标签这一帧发生的事。
#[derive(Default)]
struct Acts {
    pick: Option<usize>,
    close: Option<usize>,
    moved: Option<(usize, usize)>,
    menu: Option<(f32, f32)>,
}

impl Workbench {
    /// 标签条：从 `x`（相对标题栏）开始，最多用 `avail` 宽；后面跟「新建标签」与溢出时的「全部标签」。
    pub(crate) fn title_tabs(&mut self, ui: &mut Ui<'_>, avail: f32) {
        let t = self.theme.clone();
        let n = self.tabs.len();
        // 先按不带「全部标签」按钮排，溢出了再让出它的位置。
        let mut fit = fit_tabs(n, avail - TITLE_BUTTON);
        if fit.overflow {
            fit = fit_tabs(n, avail - 2.0 * TITLE_BUTTON);
        }
        let view_w = (fit.slot() * n as f32).min((avail - 2.0 * TITLE_BUTTON).max(fit.slot()));
        let names: Vec<(String, bool, u64, String)> = (0..n)
            .map(|i| {
                let path = self.tabs[i].editor.path.as_deref().map(antheia_io::display_path).unwrap_or_default();
                (self.tab_name(i), self.tabs[i].editor.dirty(), self.tabs[i].id, path)
            })
            .collect();
        let mut acts = Acts::default();
        let dragging = ui.local("tab-drag", || false) && ui.input().down;
        let mut pressed_any = false;
        let active_id = self.tabs[self.active].id;
        let seen = ui.local("tab-seen", || 0u64);
        ui.scroll().flex_row().w(view_w).h(TAB_H + 2.0).children(|ui| {
            for (i, (name, dirty, id, path)) in names.iter().enumerate() {
                let active = i == self.active;
                ui.key(("title-tab", *id), |ui| {
                    let r = self.one_tab(ui, &t, fit.w, i, name, *dirty, active, &mut acts);
                    super::tip::tip(&r, if path.is_empty() { name } else { path });
                    pressed_any |= r.pressed();
                    if dragging && r.hovered() && !active && ui.input().pointer.is_some() {
                        acts.moved = Some((self.active, i));
                    }
                    if r.hovered() && ui.input().middle_pressed {
                        acts.close = Some(i);
                    }
                    // 活动标签变了（快捷键、侧栏）：滚到看得见。
                    if active && seen != *id {
                        ui.scroll_into_view(&r);
                    }
                });
            }
        });
        ui.local_mut("tab-seen", || 0, |v| *v = active_id);
        if pressed_any || !ui.input().down {
            ui.local_mut("tab-drag", || false, |v| *v = pressed_any);
        }
        if icon_button(ui, &t, "plus", &Cmd::New.label_with_key(), TITLE_BUTTON, false).clicked() {
            Cmd::New.run(self, ui);
        }
        if fit.overflow {
            let r = icon_button(ui, &t, "chevron-down", "全部标签", TITLE_BUTTON, false);
            if r.clicked() {
                let rect = r.rect();
                self.open_tab_list((rect.x, rect.y + rect.h + 4.0));
            }
        }
        if let Some(i) = acts.close {
            self.close_tab(i);
        } else if let Some((from, to)) = acts.moved {
            self.move_tab(from, to);
        } else if let Some(i) = acts.pick
            && i != self.active
        {
            self.activate_tab(i);
        } else if let Some(at) = acts.menu {
            self.open_title_menu(at);
        }
    }

    /// 一个标签槽：活动时先画与卡片相连的外形，再放名字与关闭 / 未保存点。
    #[allow(clippy::too_many_arguments)]
    fn one_tab(
        &mut self,
        ui: &mut Ui<'_>,
        t: &antheia_theme::Theme,
        w: f32,
        i: usize,
        name: &str,
        dirty: bool,
        active: bool,
        acts: &mut Acts,
    ) -> cpui::Response {
        let hot = ui.local("hot", || false);
        let (card, line, h) = (rgb(t.bg), rgb(t.border), hover(t));
        let hair = super::look::hair(ui);
        let born = super::controls::appear(ui, "born");
        let mut closing = false;
        let mut resp = None;
        ui.stack().w(w + 2.0 * FOOT).h(TAB_H + 2.0).opacity(born).children(|ui| {
            if active {
                ui.canvas(w + 2.0 * FOOT, TAB_H + 2.0).pointer_events_none().paint(|p| {
                    // 先铺卡片色（盖住卡片顶边的那段细线），再描外沿。
                    let mut fill = tab_path(w, TAB_H, 0.0);
                    fill.line_to(w + 2.0 * FOOT, TAB_H + 2.0).line_to(0.0, TAB_H + 2.0).close();
                    p.fill_path(&fill, FillRule::NonZero, card);
                    let edge = tab_path(w, TAB_H + hair / 2.0, hair / 2.0);
                    p.stroke_path(&edge, StrokeStyle::new(hair), line);
                });
            }
            let (_, r) = ui
                .row()
                .w(w)
                .h(TAB_H - 4.0)
                .ml(FOOT)
                .mt(2)
                .pl(14)
                .pr(4)
                .gap(6)
                .items_center()
                .rounded(ROW_R)
                .hover(move |s| if active { s } else { s.bg(h) })
                .children_with_response(|ui| {
                    if let Some(rn) = self.renaming.as_mut().filter(|r| r.title && active && Some(&r.path) == self.tabs[i].editor.path.as_ref()) {
                        ui.text_input(&mut rn.name).autofocus().small().w_fill();
                        return;
                    }
                    let color = if active { rgb(t.text) } else { rgb(t.text_muted) };
                    {
                        let label = ui.text(name).text_size(13).text_color(color).truncate().w_fill();
                        if active {
                            label.font_medium();
                        }
                    }
                    if active || hot {
                        closing = icon_button(ui, t, "x", &Cmd::CloseTab.label_with_key(), 20.0, false).clicked();
                    } else if dirty {
                        ui.row().size(20, 20).center().children(|ui| {
                            ui.row().size(7, 7).rounded_full().bg(rgb(t.text_faint)).children(|_| {});
                        });
                    } else {
                        ui.row().size(20, 20).children(|_| {});
                    }
                });
            resp = Some(r);
        });
        let r = resp.expect("标签已画");
        let over = super::controls::over(ui, &r);
        if over != hot {
            ui.local_mut("hot", || false, |v| *v = over);
            ui.request_repaint();
        }
        // 按下时是不是活动标签：按下切换过来的那次松开不弹菜单。
        if r.pressed() {
            ui.local_mut("press-active", || false, |v| *v = active);
        }
        if closing {
            acts.close = Some(i);
        } else if r.pressed() && !active {
            acts.pick = Some(i);
        } else if r.clicked() && active && ui.local("press-active", || false) {
            let rect = r.rect();
            acts.menu = Some((rect.x, rect.y + rect.h + 6.0));
        }
        r
    }
}
