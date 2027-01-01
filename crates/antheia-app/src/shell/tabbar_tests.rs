//! 标题栏标签：收窄、溢出与 Alt+数字。

use super::tabbar::{FOOT, Fit, TAB_MIN, TAB_W, fit_tabs, nth_tab};

#[test]
fn tabs_keep_full_width_while_they_fit() {
    let slot = TAB_W + 2.0 * FOOT;
    assert_eq!(
        fit_tabs(0, 10.0),
        Fit {
            w: TAB_W,
            overflow: false
        }
    );
    assert_eq!(
        fit_tabs(3, slot * 3.0),
        Fit {
            w: TAB_W,
            overflow: false
        }
    );
}

#[test]
fn tabs_shrink_evenly_then_scroll_at_the_minimum() {
    let slot = TAB_W + 2.0 * FOOT;
    let fit = fit_tabs(4, slot * 3.0);
    assert!(!fit.overflow);
    assert!(
        fit.w < TAB_W && fit.w >= TAB_MIN,
        "放不下先等分收窄：{}",
        fit.w
    );
    assert!(fit.slot() * 4.0 <= slot * 3.0, "收窄后正好放得下");
    let min_slot = TAB_MIN + 2.0 * FOOT;
    assert_eq!(fit_tabs(5, min_slot * 5.0).w, TAB_MIN);
    assert!(
        !fit_tabs(5, min_slot * 5.0).overflow,
        "刚好放下最窄的不滚动"
    );
    let many = fit_tabs(20, 900.0);
    assert_eq!(
        many,
        Fit {
            w: TAB_MIN,
            overflow: true
        },
        "再放不下保持最窄并滚动"
    );
}

#[test]
fn alt_digits_pick_tabs_and_nine_is_the_last() {
    assert_eq!(nth_tab(1, 3), Some(0));
    assert_eq!(nth_tab(3, 3), Some(2));
    assert_eq!(nth_tab(4, 3), None, "超出的不动");
    assert_eq!(nth_tab(9, 3), Some(2));
    assert_eq!(nth_tab(9, 12), Some(11));
    assert_eq!(nth_tab(9, 0), None);
}
