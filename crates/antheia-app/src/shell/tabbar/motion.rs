//! 拖动时相邻标签让位，松手后从当前显示位置滑向最终位置。

use std::collections::HashMap;
use std::time::{Duration, Instant};

use antheia_theme::motion::{Tween, ease_out_cubic};

use super::super::Tab;
use super::index_after_move;

/// 只在拖动或落位时存在。偏移以标签 ID 标识，方便中途反向和松手后接续。
pub(super) struct TabMotion {
    pub id: u64,
    pub grab: f32,
    pub lifted_x: f32,
    pub offsets: HashMap<u64, Tween>,
    pub landing: Option<Tween>,
}

impl TabMotion {
    pub fn new(id: u64, grab: f32, lifted_x: f32) -> Self {
        Self {
            id,
            grab,
            lifted_x,
            offsets: HashMap::new(),
            landing: None,
        }
    }

    pub fn shift(&mut self, id: u64, to: f32, duration: Duration, now: Instant) -> f32 {
        if to == 0.0 && !self.offsets.contains_key(&id) {
            return 0.0;
        }
        if duration.is_zero() {
            return to;
        }
        let offset = self.offsets.entry(id).or_insert_with(|| Tween::new(0.0));
        offset.set(to, duration, ease_out_cubic, now);
        offset.value(now)
    }

    pub fn land(
        &mut self,
        tabs: &[Tab],
        from: usize,
        to: usize,
        slot: f32,
        duration: Duration,
        now: Instant,
    ) {
        if !duration.is_zero() {
            for (i, tab) in tabs.iter().enumerate().filter(|(_, tab)| tab.id != self.id) {
                let base_shift = (i as f32 - index_after_move(i, from, to) as f32) * slot;
                if base_shift != 0.0 || self.offsets.contains_key(&tab.id) {
                    let offset = self
                        .offsets
                        .entry(tab.id)
                        .or_insert_with(|| Tween::new(0.0));
                    *offset = Tween::new(offset.value(now) + base_shift);
                    offset.set(0.0, duration, ease_out_cubic, now);
                }
            }
        }
        let mut landing = Tween::new(self.lifted_x);
        landing.set(to as f32 * slot, duration, ease_out_cubic, now);
        self.landing = Some(landing);
    }

    pub fn running(&self, now: Instant) -> bool {
        self.landing.is_some_and(|landing| landing.running(now))
            || self.offsets.values().any(|offset| offset.running(now))
    }
}
