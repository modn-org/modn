pub(super) fn line(value: &str, limit: usize) -> String {
    let shown = visible(value, char::is_whitespace);
    let words: Vec<&str> = shown.split_whitespace().collect();
    let short: String = words.join(" ").chars().take(limit).collect();
    short.trim_end().to_owned()
}

pub(super) fn block(value: &str, limit: usize) -> String {
    let shown = visible(value, |c| matches!(c, '\n' | '\t'));
    shown.trim().chars().take(limit).collect()
}

fn visible(value: &str, allowed: impl Fn(char) -> bool) -> String {
    value
        .chars()
        .filter(|&c| allowed(c) || !(c.is_control() || draws_nothing(c)))
        .collect()
}

fn draws_nothing(c: char) -> bool {
    matches!(c,
        '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
        | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}'
        | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}')
}
