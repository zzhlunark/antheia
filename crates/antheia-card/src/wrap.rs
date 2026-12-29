//! 断行：中文按字断，西文按词断；遵守常见禁则（标点不出现在行首，开括号不留在行尾），
//! 行首禁则的标点放不下时允许悬挂出行尾。

/// 不能出现在行首的字。
const NO_START: &str = "，。、；：？！）」』》〉】〕〗’”…—·～%‰,.;:?!)]}>%·ー々ゝゞ";
/// 不能留在行尾的字。
const NO_END: &str = "（「『《〈【〔〖‘“([{<";

fn no_start(c: char) -> bool {
    NO_START.contains(c)
}

fn no_end(c: char) -> bool {
    NO_END.contains(c)
}

/// 宽字符（中日韩文字与全角符号），每个字之间都能断。
fn wide(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x20000..=0x3FFFD)
        || c == '—'
        || c == '…'
}

/// 在 `i` 之前能不能断（`chars[i-1]` 与 `chars[i]` 之间）。
fn can_break(chars: &[char], i: usize) -> bool {
    if i == 0 || i >= chars.len() {
        return false;
    }
    let (a, b) = (chars[i - 1], chars[i]);
    if no_start(b) || no_end(a) {
        return false;
    }
    // 破折号、省略号成对出现时不拆开。
    if a == b && (a == '—' || a == '…') {
        return false;
    }
    a.is_whitespace() || wide(a) || wide(b)
}

/// 按宽度 `width` 把一段字断成行，返回每行的 `[start, end)`；行首空白跳过，行尾空白不计宽。
pub fn lines(chars: &[char], adv: &[f32], width: f32) -> Vec<(usize, usize)> {
    let n = chars.len();
    let mut out = Vec::new();
    let mut start = 0;
    while start < n {
        while start < n && chars[start].is_whitespace() {
            start += 1;
        }
        if start >= n {
            break;
        }
        let mut w = 0.0;
        let mut end = start;
        let mut last_break = None;
        while end < n {
            if end > start && can_break(chars, end) {
                last_break = Some(end);
            }
            let next = w + adv[end];
            // 行尾空白不算宽度。
            if next > width + 0.01 && !chars[end].is_whitespace() && end > start {
                break;
            }
            w = next;
            end += 1;
        }
        if end >= n {
            out.push((start, trim_end(chars, start, n)));
            break;
        }
        // 放不下的是行首禁则标点：悬挂在本行行尾（最多两个，如「。」」）。
        let mut hang = end;
        while hang < n && hang - end < 2 && no_start(chars[hang]) {
            hang += 1;
        }
        let cut = if hang > end && (hang >= n || can_break(chars, hang)) {
            hang
        } else {
            match last_break {
                Some(b) if b > start => b,
                // 一个词比整行还长：只好硬断。
                _ => end.max(start + 1),
            }
        };
        out.push((start, trim_end(chars, start, cut)));
        start = cut;
    }
    out
}

fn trim_end(chars: &[char], start: usize, mut end: usize) -> usize {
    while end > start && chars[end - 1].is_whitespace() {
        end -= 1;
    }
    end
}
