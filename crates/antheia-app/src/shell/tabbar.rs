//! 标题栏里的多标签：活动标签与卡片同色，顶角圆、底部两只外翻的脚与卡片顶边连成一体；
//! 其余标签只有文字，悬停出现淡底。放不下时先等分收窄到最小宽，再横向滚动并出现「全部标签」。
//! 未保存显示小圆点（悬停换成关闭）；中键关闭；拖动换位；点活动标签的名字弹出文件菜单。

use std::time::{Duration, Instant};

use antheia_theme::motion::FAST;
use cpui::{Response, Scrollbar, Style, Ui};

use super::controls::icon_button;
use super::frame::{CARD_R, ROW_R, TITLE_BUTTON, TITLE_H};
use super::look::{hover, rgb};
use super::{Cmd, Workbench};

mod motion;
mod shape;
use motion::TabMotion;

/// 标签的常规宽度与最小宽度（不含两侧的脚）。
pub(crate) const TAB_W: f32 = 168.0;
pub(crate) const TAB_MIN: f32 = 96.0;
/// 活动标签底部外翻的脚宽；相邻标签之间正好留出两只脚。
pub(crate) const FOOT: f32 = 8.0;
/// 活动标签顶边略低于外框，画布向下盖住卡片的细边。
const TAB_TOP: f32 = 4.0;
const TAB_STRIP_H: f32 = TITLE_H + 2.0;

#[derive(Clone, Copy)]
struct DraggedTab {
    id: u64,
    /// 抓取点相对槽左边缘的距离。
    grab: f32,
}

#[derive(Default)]
struct StripState {
    /// CPUI 的前一次布局记录。滚动节点负责偏移，外层响应负责投放命中。
    viewport: Option<(Response, Response)>,
    grab: Option<DraggedTab>,
    motion: Option<Box<TabMotion>>,
}

/// 拖过两个槽位置的中点时让相邻标签移位。
fn drag_target(x: f32, slot: f32, len: usize) -> usize {
    ((x / slot).round() as usize).min(len.saturating_sub(1))
}

pub(super) fn index_after_move(i: usize, from: usize, to: usize) -> usize {
    if i == from {
        to
    } else if from < i && i <= to {
        i - 1
    } else if to <= i && i < from {
        i + 1
    } else {
        i
    }
}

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
        return Fit {
            w: TAB_W,
            overflow: false,
        };
    }
    let w = (avail / n as f32 - 2.0 * FOOT).floor();
    if w >= TAB_MIN {
        Fit { w, overflow: false }
    } else {
        Fit {
            w: TAB_MIN,
            overflow: true,
        }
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

/// 一个标签这一帧发生的事。
#[derive(Default)]
struct Acts {
    pick: Option<usize>,
    close: Option<usize>,
    menu: Option<(f32, f32)>,
}

impl Workbench {
    /// 标签条，后面跟「新建标签」与溢出时的「全部标签」。
    pub(crate) fn title_tabs(
        &mut self,
        ui: &mut Ui<'_>,
        avail: f32,
        tabs_left: f32,
        card_left: f32,
    ) {
        let t = self.theme.clone();
        let n = self.tabs.len();
        let show_new = avail >= TITLE_BUTTON;
        let new_button_w = if show_new { TITLE_BUTTON } else { 0.0 };
        let mut fit = fit_tabs(n, (avail - new_button_w).max(0.0));
        let show_all = fit.overflow && avail >= 2.0 * TITLE_BUTTON;
        if show_all {
            fit = fit_tabs(n, avail - 2.0 * TITLE_BUTTON);
        }
        let slot = fit.slot();
        let overflow_buttons = if show_all {
            2.0
        } else if show_new {
            1.0
        } else {
            0.0
        };
        let view_w = (slot * n as f32).min((avail - overflow_buttons * TITLE_BUTTON).max(0.0));
        let active_id = self.tabs[self.active].id;
        let seen = ui.local("tab-seen", || 0u64);
        let mut state = ui.local_mut("tab-strip", StripState::default, std::mem::take);
        let first_left = state
            .viewport
            .map_or(tabs_left, |(_, viewport)| viewport.rect().x);
        let scroll_offset = state.viewport.map_or(0.0, |(scroll, _)| {
            ui.scroll_offset(&scroll)
                .clamp(0.0, (slot * n as f32 - view_w).max(0.0))
        });
        let content_left =
            first_left - (scroll_offset * ui.scale_factor()).round() / ui.scale_factor();
        let now = ui.input().time.unwrap_or_else(Instant::now);
        let duration = if self.settings.reduce_motion {
            Duration::ZERO
        } else {
            FAST
        };
        let drag = ui.drag_payload::<DraggedTab>().copied();
        let pointer = ui.pointer();
        let tab_left = |drag: DraggedTab, x: f32| {
            (x - content_left - drag.grab).clamp(0.0, (n.saturating_sub(1) as f32) * slot)
        };
        if !ui.input().down || drag.is_some() {
            state.grab = None;
        }
        let dragged = match drag {
            Some(drag) => self
                .tabs
                .iter()
                .position(|tab| tab.id == drag.id)
                .map(|from| {
                    if state
                        .motion
                        .as_ref()
                        .is_none_or(|m| m.id != drag.id || m.landing.is_some())
                    {
                        state.motion = Some(Box::new(TabMotion::new(
                            drag.id,
                            drag.grab,
                            from as f32 * slot,
                        )));
                    }
                    let motion = state.motion.as_mut().expect("drag motion");
                    if let Some((x, _)) = pointer {
                        motion.lifted_x = tab_left(drag, x);
                    }
                    (from, drag_target(motion.lifted_x, slot, n))
                }),
            None => {
                if let Some(motion) = state.motion.as_mut().filter(|m| m.landing.is_none())
                    && let Some(from) = self.tabs.iter().position(|tab| tab.id == motion.id)
                {
                    // 投放才提交；即使松手位置已经离开标签栏，也按指针横坐标落位。
                    let dropped = state
                        .viewport
                        .and_then(|(_, viewport)| ui.drop_target::<DraggedTab>(&viewport).drop())
                        .or_else(|| {
                            ui.input().released.then_some(DraggedTab {
                                    id: motion.id,
                                    grab: motion.grab,
                            })
                        });
                    let to = dropped
                        .zip(pointer)
                        .filter(|(drag, _)| drag.id == motion.id)
                        .map_or(from, |(drag, (x, _))| {
                            drag_target(tab_left(drag, x), slot, n)
                        });
                    motion.land(&self.tabs, from, to, slot, duration, now);
                    self.reorder_tab(motion.id, to);
                }
                None
            }
        };
        if state.motion.as_ref().is_some_and(|motion| {
            (motion.landing.is_some() && (duration.is_zero() || !motion.running(now)))
                || !self.tabs.iter().any(|tab| tab.id == motion.id)
        }) {
            state.motion = None;
        }
        let lifted = state
            .motion
            .as_ref()
            .filter(|motion| motion.landing.is_none_or(|landing| landing.running(now)))
            .map(|motion| {
                (
                    motion.id,
                    motion.landing.map_or(motion.lifted_x, |t| t.value(now)),
                )
            });
        let mut acts = Acts::default();
        let (((), scroll), viewport) =
            ui.row()
                .size(view_w, TAB_STRIP_H)
                .children_with_response(|ui| {
                    ui.scroll()
                        .flex_row()
                        .size(view_w, TAB_STRIP_H)
                        .scrollbar(Scrollbar::Never)
                        .children_with_response(|ui| {
                            let mut lifted_index = None;
                            for i in 0..n {
                                let id = self.tabs[i].id;
                                if let Some((lifted_id, x)) = lifted
                                    && lifted_id == id
                                {
                                    lifted_index = Some((i, id, x));
                                    ui.row().size(slot, TAB_STRIP_H).children(|_| {});
                                    continue;
                                }
                                let shift = state.motion.as_mut().map_or(0.0, |motion| {
                                    if let Some((from, to)) = dragged {
                                        let target = index_after_move(i, from, to);
                                        motion.shift(
                                            id,
                                            (target as f32 - i as f32) * slot,
                                            duration,
                                            now,
                                        )
                                    } else {
                                        motion.offsets.get(&id).map_or(0.0, |t| t.value(now))
                                    }
                                });
                                let left = content_left + i as f32 * slot + shift;
                                let joined = left >= card_left + CARD_R;
                                let style = Style::stack().size(slot, TAB_STRIP_H).offset(shift, 0);
                                ui.key(("title-tab", id), |ui| {
                                    let response = self
                                        .one_tab(ui, &t, fit.w, i, style, joined, false, &mut acts);
                                    if response.hovered() && drag.is_none() {
                                        let path = self.tabs[i]
                                            .editor
                                            .path
                                            .as_deref()
                                            .map(antheia_io::display_path);
                                        super::tip::tip(
                                            &response,
                                            path.as_deref().unwrap_or("未命名"),
                                        );
                                    }
                                    if drag.is_none()
                                        && !self.renaming.as_ref().is_some_and(|rename| {
                                            rename.title
                                                && Some(&rename.path)
                                                    == self.tabs[i].editor.path.as_ref()
                                        })
                                    {
                                        let mouse_press = ui.input().pressed && response.pressed();
                                        if mouse_press
                                            || ui.input().touch && response.secondary_clicked()
                                        {
                                            state.grab = pointer.map(|(x, _)| DraggedTab {
                                                id,
                                                grab: x - response.rect().x + FOOT,
                                            });
                                            if mouse_press && self.editor().is_focused() {
                                                self.focus_editor();
                                            }
                                        }
                                        let grab = state
                                            .grab
                                            .filter(|grab| grab.id == id)
                                            .map_or(slot * 0.5, |grab| grab.grab);
                                        ui.drag_source(&response, || DraggedTab { id, grab });
                                    }
                                    if drag.is_none() && i == self.active && seen != id {
                                        ui.scroll_into_view(&response);
                                    }
                                });
                            }
                            if let Some((i, id, x)) = lifted_index {
                                let style = Style::stack()
                                    .size(slot, TAB_STRIP_H)
                                    .absolute()
                                    .top(0)
                                    .left(x);
                                ui.key(("title-tab", id), |ui| {
                                    self.one_tab(ui, &t, fit.w, i, style, false, true, &mut acts);
                                });
                            }
                        })
                });
        state.viewport = Some((scroll, viewport));
        if state
            .motion
            .as_ref()
            .is_some_and(|motion| motion.running(now))
        {
            ui.request_repaint();
        }
        ui.local_mut("tab-strip", StripState::default, |stored| *stored = state);
        ui.local_mut("tab-seen", || 0, |last| *last = active_id);
        ui.row().h(TITLE_H).items_center().children(|ui| {
            if show_new
                && icon_button(
                    ui,
                    &t,
                    "plus",
                    &Cmd::New.label_with_key(),
                    TITLE_BUTTON,
                    false,
                )
                .clicked()
            {
                Cmd::New.run(self, ui);
            }
            if show_all {
                let button = icon_button(ui, &t, "chevron-down", "全部标签", TITLE_BUTTON, false);
                if button.clicked() {
                    let rect = button.rect();
                    self.open_tab_list((rect.x, rect.y + rect.h + 4.0));
                }
            }
        });
        if let Some(i) = acts.close {
            self.close_tab(i);
            ui.request_repaint();
        } else if let Some(i) = acts.pick {
            self.activate_tab(i);
            ui.request_repaint();
        } else if let Some(at) = acts.menu {
            self.open_title_menu(at);
        }
    }

    /// 在标签槽的当前位置绘制标签外形、名字和关闭按钮。
    #[allow(clippy::too_many_arguments)]
    fn one_tab(
        &mut self,
        ui: &mut Ui<'_>,
        t: &antheia_theme::Theme,
        w: f32,
        i: usize,
        style: Style,
        joined: bool,
        lifted: bool,
        acts: &mut Acts,
    ) -> Response {
        let name = self.tab_name(i);
        let dirty = self.tabs[i].editor.dirty();
        let active = i == self.active;
        let hot = ui.local("hot", || false);
        let (card, line, hot_bg) = (rgb(t.bg), rgb(t.border), hover(t));
        let hair = super::look::hair(ui);
        let appearance = if lifted {
            1.0
        } else {
            super::controls::appear(ui, ("born", self.tabs[i].id))
        };
        let mut closing = false;
        let mut response = None;
        ui.container(style.opacity(appearance))
            .disabled(lifted)
            .children(|ui| {
                if active || lifted {
                    ui.canvas(w + 2.0 * FOOT, TAB_STRIP_H)
                        .pointer_events_none()
                        .paint(|paint| {
                            shape::paint_tab(paint, w, joined, lifted, hair, card, line);
                        });
                }
                let (_, r) = ui
                    .row()
                    .w(w)
                    .h(TITLE_BUTTON)
                    .ml(FOOT)
                    .mt((TITLE_H - TITLE_BUTTON) * 0.5)
                    .pl(14)
                    .pr(4)
                    .gap(6)
                    .items_center()
                    .rounded(ROW_R)
                    .hover(move |look| {
                        if active || lifted {
                            look
                        } else {
                            look.bg(hot_bg)
                        }
                    })
                    .children_with_response(|ui| {
                        if let Some(rename) = self.renaming.as_mut().filter(|rename| {
                            rename.title
                                && active
                                && Some(&rename.path) == self.tabs[i].editor.path.as_ref()
                        }) {
                            ui.text_input(&mut rename.name).autofocus().small().w_fill();
                            return;
                        }
                        let color = if active || lifted {
                            rgb(t.text)
                        } else {
                            rgb(t.text_muted)
                        };
                        {
                            let label = ui
                                .text(&name)
                                .text_size(13)
                                .text_color(color)
                                .truncate()
                                .w_fill();
                            if active || lifted {
                                label.font_medium();
                            }
                        }
                        if active || (hot && !lifted) {
                            closing = icon_button(
                                ui,
                                t,
                                "x",
                                &Cmd::CloseTab.label_with_key(),
                                20.0,
                                false,
                            )
                            .clicked();
                        } else if dirty {
                            ui.row().size(20, 20).center().children(|ui| {
                                ui.row()
                                    .size(7, 7)
                                    .rounded_full()
                                    .bg(rgb(t.text_faint))
                                    .children(|_| {});
                            });
                        } else {
                            ui.row().size(20, 20).children(|_| {});
                        }
                    });
                response = Some(r);
            });
        let response = response.expect("the tab row was placed");
        if lifted {
            return response;
        }
        if response.hovered() != hot {
            ui.local_mut("hot", || false, |value| *value = response.hovered());
            ui.request_repaint();
        }
        if closing || (response.hovered() && ui.input().middle_pressed) {
            acts.close = Some(i);
        } else if response.clicked() && !active {
            acts.pick = Some(i);
        } else if response.clicked() {
            let rect = response.rect();
            acts.menu = Some((rect.x, rect.y + rect.h + 6.0));
        }
        response
    }
}

#[cfg(test)]
mod layout_tests;
