//! Shared policy for built-in light dictation.
use serde_json::Value;
use std::sync::LazyLock;

fn preset(source: &str) -> String {
    let locale: Value = serde_json::from_str(source).expect("bundled locale");
    locale["llmConfig"]["presets"]["lightPolish"]
        .as_str()
        .expect("light preset")
        .to_owned()
}

static ZH: LazyLock<String> =
    LazyLock::new(|| preset(include_str!("../../../src/locales/zh.json")));
static EN: LazyLock<String> =
    LazyLock::new(|| preset(include_str!("../../../src/locales/en.json")));
static LEGACY: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("legacy_light.json")).expect("old defaults")
});

pub(crate) fn chinese() -> &'static str {
    ZH.as_str()
}

pub(crate) fn upgrade_default(saved: &mut String) -> bool {
    if saved.is_empty() {
        return false;
    }
    let old = saved.replace("\r\n", "\n");
    let new = if LEGACY["zh"].as_str() == Some(&old) {
        &*ZH
    } else if LEGACY["en"].as_str() == Some(&old) {
        &*EN
    } else {
        return false;
    };
    saved.clone_from(new);
    true
}

pub(crate) fn is_builtin(kind: &str, custom: Option<&str>, instruction: &str) -> bool {
    matches!(kind, "lightPolish" | "")
        && custom.is_none_or(|s| s.trim().is_empty())
        && (instruction == chinese() || instruction == EN.as_str())
}

struct Day<'a> {
    prefix: &'a str,
    value: u8,
    symbol: char,
    start: usize,
    end: usize,
}

fn day_tokens(text: &str) -> Vec<Day<'_>> {
    let mut days = Vec::new();
    for (index, c) in text.char_indices() {
        let prefix = match c {
            '周' => "周",
            '週' => "週",
            '星' if text[index..].starts_with("星期") => "星期",
            '礼' if text[index..].starts_with("礼拜") => "礼拜",
            '禮' if text[index..].starts_with("禮拜") => "禮拜",
            _ => continue,
        };
        let start = index + prefix.len();
        let rest = text[start..].trim_start_matches([' ', '　']);
        let Some(symbol) = rest.chars().next() else {
            continue;
        };
        let value = match symbol {
            '一' | '1' | '１' => 1,
            '二' | '2' | '２' => 2,
            '三' | '3' | '３' => 3,
            '四' | '4' | '４' => 4,
            '五' | '5' | '５' => 5,
            '六' | '6' | '６' => 6,
            '日' | '天' | '7' | '７' => 7,
            _ => continue,
        };
        let end = text.len() - rest.len() + symbol.len_utf8();
        let suffix = &text[end..];
        // Never reinterpret frequencies, durations, multi-digit values or decimals.
        if suffix
            .starts_with(|c: char| c.is_numeric() || "十百千万亿零〇一二三四五六七八九".contains(c))
            || [
                "次", "天", "个", "年", "月", "周", "週", "份", "节", "场", "人", "元", "组", "篇",
                "趟", "杯", "小时", "小時", "分钟", "分鐘", "公里", "%", "％", "块", "件", "课",
                "单", "套",
            ]
            .iter()
            .any(|unit| suffix.trim_start().starts_with(*unit))
            || (suffix.starts_with(['.', '．'])
                && suffix.chars().nth(1).is_some_and(char::is_numeric))
        {
            continue;
        }
        days.push(Day {
            prefix,
            value,
            symbol,
            start,
            end,
        });
    }
    days
}

pub(crate) fn weekday_values(text: &str) -> Vec<u8> {
    day_tokens(text).into_iter().map(|day| day.value).collect()
}

/// Repair spelling only when every weekday still has the same value,
/// prefix and position in the sequence. Never guess a missing or changed date.
pub(crate) fn restore_weekdays(source: &str, output: &mut String) -> usize {
    let before = day_tokens(source);
    if before.is_empty() {
        return 0;
    }
    let after = day_tokens(output);
    if before.len() != after.len()
        || before
            .iter()
            .zip(&after)
            .any(|(a, b)| a.prefix != b.prefix || a.value != b.value)
    {
        return 0;
    }
    let fixes: Vec<_> = before
        .iter()
        .zip(&after)
        .filter_map(|(a, b)| {
            if !a.symbol.is_numeric() && b.symbol.is_numeric() {
                Some((b.start..b.end, a.symbol))
            } else {
                None
            }
        })
        .collect();
    let count = fixes.len();
    for (range, symbol) in fixes.into_iter().rev() {
        output.replace_range(range, &symbol.to_string());
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_exact_defaults_migrate_and_custom_instructions_are_exempt() {
        for lang in ["zh", "en"] {
            let mut old = LEGACY[lang].as_str().unwrap().replace('\n', "\r\n");
            let mut edited = format!("{old} Keep custom edits.");
            assert!(!upgrade_default(&mut edited));
            assert!(edited.ends_with(" Keep custom edits."));
            assert!(upgrade_default(&mut old));
            assert!(!upgrade_default(&mut old));
            assert!(is_builtin("lightPolish", None, &old));
            assert!(!is_builtin("translate", None, &old));
            assert!(!is_builtin("lightPolish", Some("custom"), &old));
            assert!(!is_builtin("lightPolish", None, &edited));
        }
        assert!(chinese().chars().count() < 350);
        assert!(chinese().contains("星期"));
        assert!(!chinese().contains("所有中文数字"));
    }

    #[test]
    fn fixes_both_weekdays_without_rewriting_other_edits() {
        let source =
            "那个先别把 GeoData 的作业发给学生啊周二交的是 proposal 周五才交 final 每组三个人";
        let mut result =
            "先别把 GeoData 的作业发给学生啊，周2交的是 proposal，周5才交 final，每组3个人。"
                .to_owned();
        assert_eq!(restore_weekdays(source, &mut result), 2);
        assert_eq!(
            result,
            "先别把 GeoData 的作业发给学生啊，周二交的是 proposal，周五才交 final，每组3个人。"
        );
        assert_eq!(restore_weekdays(source, &mut result), 0);
    }

    #[test]
    fn supports_other_weekdays_and_preserves_ordinals_and_numbers() {
        let mut result = "下星期 ３见，礼拜7来。週6跑12公里。".to_string();
        assert_eq!(
            restore_weekdays("下星期三见礼拜天来週六跑十二公里", &mut result),
            3
        );
        assert_eq!(result, "下星期三见，礼拜天来。週六跑12公里。");
    }

    #[test]
    fn ambiguous_or_changed_values_are_never_guessed() {
        for (src, out) in [
            ("每周二次，每周三小时", "每周2次，每周3小时"),
            ("一周二十次", "1周20次"),
            ("周二", "周2.5"),
            ("周二", "周23"),
            ("周二交周五发", "周5交，周2发"),
            ("周二交周五发", "周2交"),
            ("周二交", "周3交"),
            ("周二交", "星期2交"),
            ("周2是代码", "周2是代码"),
            ("API 今天只测了十二次", "API 今天只测了12次"),
        ] {
            let mut result = out.to_owned();
            assert_eq!(restore_weekdays(src, &mut result), 0);
            assert_eq!(result, out);
        }
    }
}
