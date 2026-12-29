pub(super) fn line(value: &str, limit: usize) -> String {
    let words: Vec<&str> = value.split_whitespace().collect();
    visible(&words.join(" "), limit, |_| false)
}

pub(super) fn block(value: &str, limit: usize) -> String {
    visible(value.trim(), limit, |c| matches!(c, '\n' | '\t'))
}

fn visible(value: &str, limit: usize, allowed: impl Fn(char) -> bool) -> String {
    value
        .chars()
        .filter(|&c| allowed(c) || !(c.is_control() || changes_direction(c)))
        .take(limit)
        .collect()
}

fn changes_direction(c: char) -> bool {
    matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}
