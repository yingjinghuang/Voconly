//! Conservative decisions for the built-in light dictation preset only.
//! No second model, no network probe and no transcript in the decision log.
use crate::llm::light_polish::weekday_values;

const MAX_HAN: usize = 18;

fn ready(text: &str) -> bool {
    let line = text.trim();
    let body = line.strip_suffix(['。', '！', '？']).unwrap_or(line);
    if body.is_empty()
        || body.chars().count() > MAX_HAN
        || !body.chars().all(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
    {
        return false;
    }
    // With no punctuation, only pass through common acknowledgements.
    if matches!(
        body,
        "好" | "好的"
            | "可以"
            | "收到"
            | "知道了"
            | "明白了"
            | "谢谢"
            | "谢谢你"
            | "谢谢啦"
            | "没问题"
            | "辛苦了"
    ) {
        return true;
    }
    if body == line
        || body.chars().count() < 3
        || body.contains(|c| {
            "零〇一二两三四五六七八九十百千万亿年月日周星点元块号不没别未无勿嗯呃额唔欸诶哎啊"
                .contains(c)
        })
        || [
            "那个",
            "这个",
            "就是",
            "然后",
            "其实",
            "怎么说",
            "什么来着",
            "我的意思",
            "应该是",
            "更正",
            "算了",
            "礼拜",
            "明天",
            "今天",
            "昨天",
        ]
        .iter()
        .any(|term| body.contains(*term))
    {
        return false;
    }
    // Repetitions and restarts are worth sending to the editor.
    let chars: Vec<_> = body.chars().collect();
    if chars.windows(2).any(|p| p[0] == p[1])
        || chars
            .windows(2)
            .enumerate()
            .any(|(i, p)| chars[i + 2..].windows(2).any(|q| p == q))
    {
        return false;
    }
    // Require a conversational ending or common request. A short string
    // alone could be a name, a heading, or an unfinished sentence.
    body.ends_with(['吧', '吗', '呢', '了', '啦', '呀', '嘛', '哦'])
        || body.starts_with("请帮我")
        || body.starts_with("麻烦你")
}

fn fold(c: char) -> char {
    match c {
        '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap(),
        '−' => '-',
        _ => c,
    }
}

// Only normalize unambiguous counts and years for comparison. The light
// prompt explicitly allows 十二次 -> 12次 and 二零二六年 -> 2026年.
// Do not transform the transcript itself or parse arbitrary Chinese prose.
fn count_value(s: &str) -> Option<String> {
    let digits = |part: &str| {
        part.chars()
            .map(|c| match c {
                '〇' => Some('0'),
                '两' => Some('2'),
                _ => "零一二三四五六七八九"
                    .chars()
                    .position(|d| d == c)
                    .and_then(|i| char::from_digit(i as u32, 10)),
            })
            .collect::<Option<String>>()
    };
    if let Some((tens, ones)) = s.split_once('十') {
        if tens.chars().count() > 1 || ones.chars().count() > 1 {
            return None;
        }
        let a = if tens.is_empty() {
            "1".to_owned()
        } else {
            digits(tens)?
        };
        let b = if ones.is_empty() {
            "0".to_owned()
        } else {
            digits(ones)?
        };
        return Some(a + &b);
    }
    digits(s)
}

fn comparable_counts(text: &str) -> String {
    let mut normalized = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let numeral = |c: &char| "零〇一二两三四五六七八九十".contains(*c);
        if !numeral(&c) {
            normalized.push(c);
            continue;
        }
        let mut group = c.to_string();
        while chars.peek().is_some_and(numeral) {
            group.push(chars.next().unwrap());
        }
        let quantity = chars
            .peek()
            .is_some_and(|c| "次个位人年月日号组条份篇台元岁天名项页周节本".contains(*c));
        if quantity
            && !normalized.ends_with('周')
            && !normalized.ends_with("星期")
            && !normalized.ends_with("礼拜")
        {
            normalized.push_str(&count_value(&group).unwrap_or(group));
        } else {
            normalized.push_str(&group);
        }
    }
    normalized
}

// Compare in order, preserving duplicate values, decimals, signs and ratios.
// Ignore whitespace around units, but never merge two separate numbers.
fn values(text: &str) -> Vec<String> {
    let comparable = comparable_counts(text);
    let mut chars = comparable.chars().map(fold).peekable();
    let mut result = Vec::new();
    while let Some(c) = chars.next() {
        if !c.is_ascii_digit() {
            if matches!(c, '%' | '‰' | '€' | '$' | '¥' | '£')
                || (matches!(c, '-' | '+') && chars.peek().is_some_and(char::is_ascii_digit))
            {
                result.push(c.to_string());
            }
            continue;
        }
        let mut token = c.to_string();
        while let Some(&next) = chars.peek() {
            if next.is_ascii_digit() {
                token.push(chars.next().unwrap());
            } else if matches!(next, '.' | ':' | '/')
                && chars.clone().nth(1).is_some_and(|x| x.is_ascii_digit())
            {
                token.push(chars.next().unwrap());
            } else {
                break;
            }
        }
        result.push(token);
    }
    result
}

fn negations(text: &str) -> Vec<char> {
    // Match in sequence. Do not equate removing 没 and adding 不 elsewhere.
    text.replace("特别", "")
        .replace("区别", "")
        .replace("分别", "")
        .replace("并非", "不")
        .replace("不要", "别")
        .chars()
        .filter(|c| "不没别勿未无甭".contains(*c))
        .collect()
}

// Preserve acronyms, mixed-case names and English words embedded in Chinese.
// A configured alias may legitimately be replaced by its canonical spelling.
fn latin(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_ascii_alphabetic())
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

#[derive(Default)]
pub(super) struct Guard {
    words: Vec<String>,
    aliases: Vec<(String, String)>,
}

impl Guard {
    pub fn remember(&mut self, text: &str, word: &str, aliases: &[String]) {
        if word.is_empty() {
            return;
        }
        if text.contains(word) {
            self.words.push(word.to_owned());
        }
        for alias in aliases {
            if !alias.is_empty() && text.contains(alias) {
                self.aliases.push((alias.clone(), word.to_owned()));
            }
        }
    }

    pub fn skip(&self, text: &str) -> bool {
        self.words.is_empty() && self.aliases.is_empty() && ready(text)
    }

    pub fn check(&self, raw: &str, edited: &str) -> Option<&'static str> {
        if raw == edited {
            return None;
        }
        if self
            .words
            .iter()
            .any(|word| raw.matches(word.as_str()).count() > edited.matches(word.as_str()).count())
        {
            return Some("dictionary");
        }
        if weekday_values(raw) != weekday_values(edited) {
            return Some("weekday");
        }
        if values(raw) != values(edited) {
            return Some("number");
        }
        if negations(raw) != negations(edited) {
            return Some("negation");
        }
        let mut source = std::borrow::Cow::Borrowed(raw);
        for (alias, word) in &self.aliases {
            if edited.contains(word) && !edited.contains(alias) {
                source = std::borrow::Cow::Owned(source.replace(alias, word));
            }
        }
        if latin(&source) != latin(edited) {
            return Some("latin");
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_complete_simple_chinese() {
        for s in [
            "那你继续推进吧。",
            "好的",
            "谢谢！",
            "我们可以开始了吗？",
            " 请帮我看下文件。 ",
        ] {
            assert!(ready(s), "{s}");
        }
        for s in [
            "",
            "？",
            "那你继续推进吧",
            "那你你继续推进吧。",
            "我们我们继续吧。",
            "呃你继续吧。",
            "那个先别发给学生啊。",
            "周二交作业吧。",
            "这个 API 今天只测了12次。",
            "请帮我查一下。",
            "请帮我发给 GeoData。",
            "这是一段比较长的听写需要检查一下有没有遗漏了。",
            "好吧。继续吧。",
            "我觉得可以，然后继续吧。",
            "今天是几号？",
            "Thanks!",
            "不要发给他们。",
        ] {
            assert!(!ready(s), "{s}");
        }
    }
    #[test]
    fn light_edit_keeps_facts() {
        let guard = Guard::default();
        let data="那个，先别把 GeoData 的作业发给学生啊。周二交的是 proposal，周五才交 final，每组3个人。";
        let fixed =
            "先别把 GeoData 的作业发给学生啊。周二交的是 proposal，周五才交 final，每组3个人。";
        assert_eq!(guard.check(data, fixed), None);
        assert_eq!(
            guard.check(
                "二零二六年测了十二次，每组三个人。",
                "2026年测了12次，每组3个人。"
            ),
            None
        );
        assert_eq!(guard.check("八位来宾", "9位来宾"), Some("number"));
        assert_eq!(guard.check("测了12次", "测了十二次"), None);
        assert_eq!(guard.check("先别发", "先不要发。"), None);
        assert_eq!(guard.check("先不要发", "先发。"), Some("negation"));
        for (old, new, why) in [
            ("周五", "周四", "weekday"),
            ("别", "请", "negation"),
            ("3", "5", "number"),
            ("GeoData", "GeoDate", "latin"),
            ("proposal", "报告", "latin"),
        ] {
            assert_eq!(guard.check(data, &fixed.replace(old, new)), Some(why));
        }
        for (before, after) in [
            ("12次", "21次"),
            ("12:30", "1230"),
            ("6.1", "61"),
            ("20%", "20"),
            ("-3", "3"),
            ("12 5", "5 12"),
            ("2,2", "2"),
            ("€5", "$5"),
        ] {
            assert_eq!(guard.check(before, after), Some("number"));
        }
        assert_eq!(guard.check("我想问一下，这个 API 今天只测了12次，还没测完，你觉得可以先把 Codex 的日志发给我吗？",
            "我想问一下，这个 API 今天只测了12次，还没测完。你觉得可以先把 Codex 的日志发给我吗？"),None);
        assert_eq!(guard.check("我觉得这个结果可能跟采样时间有关，但现在还不能下结论。你能帮我核对一下 Vienna 和 Singapore 的数据吗？",
             "这个结果可能跟采样时间有关，但现在还不能下结论。你能帮我核对一下 Vienna 和 Singapore 的数据吗？"),None);
    }
    #[test]
    fn dictionary_overrides_shortcut() {
        let mut g = Guard::default();
        g.remember("请帮我发给小李吧。", "小李", &[]);
        assert!(!g.skip("请帮我发给小李吧。"));
        assert_eq!(g.check("小李", "小黎"), Some("dictionary"));
        g.remember("Hoffer", "Hofer", &["Hoffer".into()]);
        assert_eq!(g.check("我去 Hoffer。", "我去 Hofer。"), None);
    }
}
