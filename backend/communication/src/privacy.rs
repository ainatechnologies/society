const CONTACT_REMOVED: &str = "[contact removed]";

pub(super) fn redact(text: &str) -> (String, bool) {
    let mut spans = Vec::new();
    let mut start = None;
    for (index, ch) in text.char_indices().chain([(text.len(), ' ')]) {
        if ch.is_whitespace() {
            if let Some(start) = start.take() {
                if contact_token(&text[start..index]) {
                    spans.push((start, index));
                }
            }
        } else if start.is_none() {
            start = Some(index);
        }
    }

    let mut phone_start = None;
    let mut phone_end = 0;
    let mut digits = 0;
    for (index, ch) in text.char_indices().chain([(text.len(), '\0')]) {
        if ch.is_ascii_digit() {
            phone_start.get_or_insert(index);
            phone_end = index + 1;
            digits += 1;
        } else if matches!(ch, ' ' | '-' | '.' | '(' | ')' | '+' | '\u{a0}') {
            if phone_start.is_none() && matches!(ch, '(' | '+') {
                phone_start = Some(index);
            }
        } else {
            if digits >= 7 {
                if let Some(start) = phone_start {
                    spans.push((start, phone_end));
                }
            }
            phone_start = None;
            digits = 0;
        }
    }

    if spans.is_empty() {
        return (text.to_owned(), false);
    }
    spans.sort_unstable();
    let mut result = String::new();
    let mut cursor = 0;
    let mut merged: Option<(usize, usize)> = None;
    for (start, end) in spans {
        match merged {
            Some((_, ref mut previous_end)) if start <= *previous_end => {
                *previous_end = (*previous_end).max(end);
            }
            _ => {
                if let Some((start, end)) = merged.replace((start, end)) {
                    result.push_str(&text[cursor..start]);
                    result.push_str(CONTACT_REMOVED);
                    cursor = end;
                }
            }
        }
    }
    if let Some((start, end)) = merged {
        result.push_str(&text[cursor..start]);
        result.push_str(CONTACT_REMOVED);
        result.push_str(&text[end..]);
    }
    (result, true)
}

fn contact_token(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    if lower.contains("://")
        || lower.contains("www.")
        || lower.contains("mailto:")
        || lower.contains("tel:")
        || lower.starts_with("u/")
        || lower.contains("＠")
        || lower.match_indices('@').any(|(index, _)| {
            lower[index + 1..].starts_with(|ch: char| ch.is_alphanumeric() || ch == '_')
        })
    {
        return true;
    }
    if lower.contains("..") {
        return false;
    }
    lower
        .split(|ch: char| !(ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-')))
        .any(|part| {
            let part = part.trim_matches('.');
            let Some((host, suffix)) = part.rsplit_once('.') else {
                return false;
            };
            !host.is_empty()
                && (matches!(
                    suffix,
                    "com"
                        | "org"
                        | "net"
                        | "edu"
                        | "gov"
                        | "info"
                        | "biz"
                        | "app"
                        | "dev"
                        | "online"
                        | "social"
                        | "xyz"
                        | "site"
                        | "example"
                ) || (suffix.len() == 2 && suffix.bytes().all(|ch| ch.is_ascii_alphabetic())))
        })
}

pub(super) fn name_key(name: &str) -> String {
    name.bytes()
        .filter(u8::is_ascii_alphabetic)
        .map(|ch| ch.to_ascii_lowercase() as char)
        .collect::<String>()
        .replace("rn", "m")
        .replace("vv", "w")
        .replace('l', "i")
}

pub(super) fn similar_name(first: &str, second: &str) -> bool {
    let first = first.as_bytes();
    let second = second.as_bytes();
    if first.len().abs_diff(second.len()) > 1 {
        return false;
    }
    let (short, long) = if first.len() <= second.len() {
        (first, second)
    } else {
        (second, first)
    };
    let mismatch = short.iter().zip(long).position(|(a, b)| a != b);
    let Some(i) = mismatch else {
        return true;
    };
    if short.len() == long.len() {
        short[i + 1..] == long[i + 1..]
            || (i + 1 < short.len()
                && short[i] == long[i + 1]
                && short[i + 1] == long[i]
                && short[i + 2..] == long[i + 2..])
    } else {
        short[i..] == long[i + 1..]
    }
}
