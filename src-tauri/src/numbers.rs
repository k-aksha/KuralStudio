//! Reading numbers aloud in ta/hi/kn/ml/te, the way people say them:
//! amounts (₹2,40,000 → two lakh forty thousand rupees), decimals, percentages,
//! dates (15/03 → 15 March), times (10:30) and phone numbers (digit by digit).
//! The voice model only ever sees words, never digits.

use crate::db::ScriptLanguage::{self, Hi, Kn, Ml, Ta, Te};

const LAKH: u64 = 100_000;
const CRORE: u64 = 10_000_000;

pub fn number_to_words(value: u64, language: ScriptLanguage) -> String {
    match language {
        Ta => crate::tamil_text::number_to_tamil(value),
        Hi => hindi(value),
        Kn => kannada(value),
        Ml => malayalam(value),
        Te => telugu(value),
    }
}

/// Replaces every number in `text` with words in `language`.
pub fn expand_numbers(text: &str, language: ScriptLanguage) -> String {
    let c: Vec<char> = text.chars().map(ascii_digit).collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if let Some((spoken, end)) = read_at(&c, i, language) {
            out.push_str(&spoken);
            i = end;
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}

// ---------------------------------------------------------------- reading

fn read_at(c: &[char], i: usize, lang: ScriptLanguage) -> Option<(String, usize)> {
    let w = words(lang);
    if let Some(start) = currency_prefix(c, i) {
        if let Some(amount) = parse_amount(c, start) {
            return Some((speak_rupees(&amount, lang), skip_slash_dash(c, amount.end)));
        }
    }
    if c[i] == '+' && is_digit_at(c, i + 1) && !(i > 0 && c[i - 1].is_alphanumeric()) {
        let (digits, end) = digit_groups(c, i + 1, true, lang);
        return Some((format!("{} {digits}", w.plus), end));
    }
    // -5 or −5 standing alone (not 10-12, COVID-19 or a phone's hyphen).
    if matches!(c[i], '-' | '−')
        && is_digit_at(c, i + 1)
        && (i == 0 || c[i - 1].is_whitespace() || matches!(c[i - 1], '(' | '[' | ':' | '='))
    {
        let (spoken, end) = read_at(c, i + 1, lang)?;
        return Some((format!("{} {spoken}", w.minus), end));
    }
    if !c[i].is_ascii_digit() {
        return None;
    }
    if let Some(found) = date(c, i, lang) {
        return Some(found);
    }
    if let Some(found) = time(c, i, lang) {
        return Some(found);
    }
    if let Some(found) = phone(c, i, lang) {
        return Some(found);
    }
    let amount = parse_amount(c, i)?;
    // "10 AM", "7pm": an hour without minutes.
    if amount.fraction.is_none() && amount.whole.len() <= 2 {
        if let Some((pm, end)) = am_pm(c, amount.end) {
            let h: u64 = amount.whole.parse().ok()?;
            if (1..=12).contains(&h) {
                let pm = (!period_precedes(c, i, lang)).then_some(pm);
                return Some((speak_time(h, 0, pm, root_follows(c, end, lang), lang), end));
            }
        }
    }
    if amount.fraction.is_none() && amount.whole.len() <= 6 && !amount.whole.starts_with('0') {
        if let Some((spoken, end)) = ordinal(c, &amount, lang) {
            return Some((spoken, end));
        }
    }
    let mut spoken = speak_amount(&amount, lang);
    let mut end = amount.end;
    let mut j = end;
    if c.get(j) == Some(&' ') {
        j += 1;
    }
    if c.get(j) == Some(&'%') {
        spoken = format!("{spoken} {}", w.percent);
        end = j + 1;
    }
    Some((spoken, end))
}

struct Amount {
    whole: String,
    fraction: Option<String>,
    end: usize,
}

/// Digits with optional grouping commas (2,40,000 or 240,000) and decimals.
/// Commas count as grouping only when every group after the first has two or
/// three digits and the last has three, so a list like 10,20,30 stays a list.
fn parse_amount(c: &[char], i: usize) -> Option<Amount> {
    let (mut whole, mut j) = digit_run(c, i);
    if whole.is_empty() {
        return None;
    }
    if whole.len() <= 3 {
        let mut groups = String::new();
        let mut k = j;
        let mut last = 0;
        while c.get(k) == Some(&',') {
            let (group, end) = digit_run(c, k + 1);
            if !(group.len() == 2 || group.len() == 3) {
                break;
            }
            last = group.len();
            groups.push_str(&group);
            k = end;
        }
        if last == 3 {
            whole.push_str(&groups);
            j = k;
        }
    }
    let mut fraction = None;
    if c.get(j) == Some(&'.') && is_digit_at(c, j + 1) {
        let (digits, end) = digit_run(c, j + 1);
        fraction = Some(digits);
        j = end;
    }
    Some(Amount { whole, fraction, end: j })
}

fn speak_amount(amount: &Amount, lang: ScriptLanguage) -> String {
    let whole = if amount.whole.len() > 1 && amount.whole.starts_with('0') {
        spell_digits(&amount.whole, lang)
    } else {
        match amount.whole.parse::<u64>() {
            Ok(value) if amount.whole.len() <= 15 => number_to_words(value, lang),
            _ => spell_digits(&amount.whole, lang),
        }
    };
    match &amount.fraction {
        Some(fraction) => format!(
            "{whole} {} {}",
            words(lang).point,
            spell_digits(fraction, lang)
        ),
        None => whole,
    }
}

fn speak_rupees(amount: &Amount, lang: ScriptLanguage) -> String {
    let w = words(lang);
    if let Some(paise) = amount.fraction.as_deref().filter(|p| p.len() == 2) {
        let rupees = Amount {
            whole: amount.whole.clone(),
            fraction: None,
            end: amount.end,
        };
        let rupees = format!("{} {}", speak_amount(&rupees, lang), w.rupees);
        let value: u64 = paise.parse().unwrap_or(0);
        if value == 0 {
            return rupees;
        }
        return format!("{rupees} {} {}", number_to_words(value, lang), w.paise);
    }
    format!("{} {}", speak_amount(amount, lang), w.rupees)
}

/// `₹`, `Rs`, `Rs.` (any case) right before a number: the index of its first digit.
fn currency_prefix(c: &[char], i: usize) -> Option<usize> {
    let mut j = if c[i] == '₹' {
        i + 1
    } else if matches!(c[i], 'R' | 'r')
        && matches!(c.get(i + 1), Some('s' | 'S'))
        && !(i > 0 && c[i - 1].is_alphanumeric())
    {
        let mut j = i + 2;
        if c.get(j) == Some(&'.') {
            j += 1;
        }
        j
    } else {
        return None;
    };
    if c.get(j) == Some(&' ') {
        j += 1;
    }
    is_digit_at(c, j).then_some(j)
}

/// The Indian `₹500/-` style: the trailing `/-` is not spoken.
fn skip_slash_dash(c: &[char], end: usize) -> usize {
    if c.get(end) == Some(&'/') && c.get(end + 1) == Some(&'-') {
        end + 2
    } else {
        end
    }
}

/// dd/mm, dd/mm/yyyy, dd-mm-yyyy, dd.mm.yyyy (day first, as written in India).
/// `-` and `.` need a year, so ranges (10-12) and decimals (3.5) are left alone;
/// a bare `/` needs a two-digit day or month, so a fraction like 3/4 is too.
fn date(c: &[char], i: usize, lang: ScriptLanguage) -> Option<(String, usize)> {
    let (day, j) = digit_run(c, i);
    let sep = *c.get(j)?;
    if day.len() > 2 || !matches!(sep, '/' | '-' | '.') {
        return None;
    }
    let (month, k) = digit_run(c, j + 1);
    if month.is_empty() || month.len() > 2 {
        return None;
    }
    let mut end = k;
    let mut year = None;
    if c.get(k) == Some(&sep) && is_digit_at(c, k + 1) {
        let (y, e) = digit_run(c, k + 1);
        if y.len() != 2 && y.len() != 4 {
            return None;
        }
        year = Some(y);
        end = e;
    } else if sep != '/' || (day.len() < 2 && month.len() < 2) {
        return None;
    }
    if c.get(end) == Some(&sep) && is_digit_at(c, end + 1) {
        return None;
    }
    let d: u64 = day.parse().ok()?;
    let m: usize = month.parse().ok()?;
    if !(1..=31).contains(&d) || !(1..=12).contains(&m) {
        return None;
    }
    let w = words(lang);
    let day_words = number_to_words(d, lang);
    let month_name = w.months[m - 1];
    let mut spoken = if lang == Hi {
        format!("{day_words} {month_name}")
    } else {
        format!("{month_name} {day_words}")
    };
    if let Some(y) = year {
        let y: u64 = y.parse().ok()?;
        let sep = if lang == Hi { " " } else { ", " };
        spoken = format!("{spoken}{sep}{}", number_to_words(y, lang));
    }
    Some((spoken, end))
}

/// h:mm, with optional AM/PM. A time with seconds is left to the plain reading.
fn time(c: &[char], i: usize, lang: ScriptLanguage) -> Option<(String, usize)> {
    let (hour, j) = digit_run(c, i);
    if hour.len() > 2 || c.get(j) != Some(&':') {
        return None;
    }
    let (minute, mut end) = digit_run(c, j + 1);
    if minute.len() != 2 || c.get(end) == Some(&':') {
        return None;
    }
    let h: u64 = hour.parse().ok()?;
    let m: u64 = minute.parse().ok()?;
    if h > 23 || m > 59 {
        return None;
    }
    let mut pm = None;
    if let Some((is_pm, after)) = am_pm(c, end) {
        if (1..=12).contains(&h) {
            pm = Some(is_pm);
            end = after;
        }
    }
    if period_precedes(c, i, lang) {
        // "शाम 6:30 PM": the text already says evening; read the clock only.
        let h = if h > 12 { h - 12 } else { h };
        return Some((speak_time(h, m, None, root_follows(c, end, lang), lang), end));
    }
    Some((speak_time(h, m, pm, root_follows(c, end, lang), lang), end))
}

/// "AM", "pm", "a.m." right after a time (a space between is fine):
/// whether it is PM, and where it ends.
fn am_pm(c: &[char], i: usize) -> Option<(bool, usize)> {
    let mut j = i;
    if c.get(j) == Some(&' ') {
        j += 1;
    }
    let pm = match c.get(j)?.to_ascii_lowercase() {
        'a' => false,
        'p' => true,
        _ => return None,
    };
    let mut k = j + 1;
    if c.get(k) == Some(&'.') {
        k += 1;
    }
    if !matches!(c.get(k), Some('m' | 'M')) {
        return None;
    }
    k += 1;
    if c.get(k) == Some(&'.') {
        k += 1;
    }
    if c.get(k).is_some_and(|ch| ch.is_alphanumeric()) {
        return None;
    }
    Some((pm, k))
}

/// Whether the word right before a time is already a part of the day (शाम, மாலை…).
fn period_precedes(c: &[char], i: usize, lang: ScriptLanguage) -> bool {
    let before: String = c[..i].iter().rev().skip_while(|ch| **ch == ' ').take_while(|ch| !ch.is_whitespace()).collect();
    let word: String = before.chars().rev().collect();
    !word.is_empty() && words(lang).periods.iter().any(|period| word == *period)
}

/// Whether the text right after a time already names the hour (மணிக்கு, बजे…).
fn root_follows(c: &[char], end: usize, lang: ScriptLanguage) -> bool {
    let after: String = c[end..].iter().skip_while(|ch| **ch == ' ').take(8).collect();
    after.starts_with(words(lang).hour_root)
}

/// A clock time the way people say it: "शाम साढ़े छह बजे", "காலை பத்தரை மணி".
/// AM/PM, or a 24-hour time past noon, becomes the part of the day; when the
/// text names the hour itself (10:30 மணிக்கு), the hour word is left to it.
fn speak_time(h: u64, m: u64, pm: Option<bool>, root_follows: bool, lang: ScriptLanguage) -> String {
    let w = words(lang);
    let (h12, h24) = match pm {
        Some(pm) => (h, h % 12 + if pm { 12 } else { 0 }),
        None if h == 0 || h > 12 => (if h == 0 { 12 } else { h - 12 }, h),
        None => (h, h),
    };
    let period = (pm.is_some() || h == 0 || h > 12).then(|| match h24 {
        0..=3 | 19..=23 => w.periods[3],
        4..=11 => w.periods[0],
        12..=15 => w.periods[1],
        _ => w.periods[2],
    });
    let hour_words = number_to_words(h12, lang);
    let clock = if m == 0 {
        if root_follows {
            hour_words
        } else {
            format!("{hour_words} {}", w.hour)
        }
    } else if let Some(natural) = natural_time(h12, m, lang) {
        if root_follows {
            natural
        } else {
            format!("{natural} {}", w.hour)
        }
    } else if root_follows {
        format!("{hour_words} {}", number_to_words(m, lang))
    } else {
        format!(
            "{hour_words} {} {} {}",
            w.hour_with_minutes,
            number_to_words(m, lang),
            w.minutes
        )
    };
    match period {
        Some(period) => format!("{period} {clock}"),
        None => clock,
    }
}

/// Quarter past, half past and quarter to, without the hour word:
/// साढ़े दस, பத்தரை, ಹತ್ತೂವರೆ, പത്തര, పదిన్నర.
fn natural_time(h12: u64, m: u64, lang: ScriptLanguage) -> Option<String> {
    let hour = number_to_words(h12, lang);
    match lang {
        Hi => Some(match (m, h12) {
            (15, _) => format!("सवा {hour}"),
            (30, 1) => "डेढ़".into(),
            (30, 2) => "ढाई".into(),
            (30, _) => format!("साढ़े {hour}"),
            (45, _) => format!("पौने {}", hindi(h12 % 12 + 1)),
            _ => return None,
        }),
        Ta => {
            let base = hour.strip_suffix('ு')?;
            Some(match m {
                15 => format!("{base}ே கால்"),
                30 => format!("{base}ரை"),
                45 => format!("{base}ே முக்கால்"),
                _ => return None,
            })
        }
        Kn => {
            let base = hour.strip_suffix('ು')?;
            Some(match m {
                15 => format!("{base}ೂಕಾಲು"),
                30 => format!("{base}ೂವರೆ"),
                45 => format!("{base}ೂಮುಕ್ಕಾಲು"),
                _ => return None,
            })
        }
        Ml => {
            let base = hour.strip_suffix('്')?;
            Some(match m {
                15 => format!("{base}േകാൽ"),
                30 => format!("{base}ര"),
                45 => format!("{base}േമുക്കാൽ"),
                _ => return None,
            })
        }
        Te => (m == 30).then(|| format!("{hour}న్నర")),
    }
}

/// 5th, 21st; or the language's own ending written after the digits
/// (5ஆம், 5வது, 5वीं, 5ನೇ, 5ാം, 5వ). The ending is consumed and the number
/// is spoken as an ordinal word.
fn ordinal(c: &[char], amount: &Amount, lang: ScriptLanguage) -> Option<(String, usize)> {
    let n: u64 = amount.whole.parse().ok()?;
    if n == 0 {
        return None;
    }
    let end = amount.end;
    let ends_word = |k: usize| !c.get(k).is_some_and(|ch| ch.is_alphanumeric());
    // English: 1st, 2nd, 3rd, 4th…
    let two: String = c.iter().skip(end).take(2).collect::<String>().to_lowercase();
    if matches!(two.as_str(), "st" | "nd" | "rd" | "th") && ends_word(end + 2) {
        return Some((ordinal_words(n, lang, false)?, end + 2));
    }
    // The language's own ending, with or without a hyphen.
    let start = if c.get(end) == Some(&'-') { end + 1 } else { end };
    let rest: String = c.iter().skip(start).take(4).collect();
    let endings: &[&str] = match lang {
        Ta => &["ஆவது", "வது", "ஆம்", "ம்"],
        Hi => &["वाँ", "वां", "वीं", "वें", "वे", "वी"],
        Kn => &["ನೇ"],
        Ml => &["ആം", "ാം"],
        Te => &["వ"],
    };
    for ending in endings {
        let len = ending.chars().count();
        if rest.starts_with(ending) && ends_word(start + len) {
            let spoken = if lang == Hi {
                // Hindi keeps the written ending: पाँचवीं, पाँचवें.
                format!("{}{ending}", hindi(n))
            } else {
                ordinal_words(n, lang, ending.contains("வது"))?
            };
            return Some((spoken, start + len));
        }
    }
    None
}

fn ordinal_words(n: u64, lang: ScriptLanguage, tamil_avathu: bool) -> Option<String> {
    let words = number_to_words(n, lang);
    Some(match lang {
        Hi => match n {
            1 => "पहला".into(),
            2 => "दूसरा".into(),
            3 => "तीसरा".into(),
            4 => "चौथा".into(),
            6 => "छठा".into(),
            _ => format!("{words}वाँ"),
        },
        Ta => {
            let ending = if tamil_avathu { "ாவது" } else { "ாம்" };
            if n == 1 {
                return Some(format!("முதல{ending}"));
            }
            if let Some(base) = words.strip_suffix('ு') {
                format!("{base}{ending}")
            } else if let Some(base) = words.strip_suffix('்') {
                format!("{base}{ending}")
            } else {
                format!("{words}{ending}")
            }
        }
        Kn => match n {
            1 => "ಮೊದಲನೇ".into(),
            _ => format!("{}ನೇ", words.strip_suffix('ು').unwrap_or(&words)),
        },
        Ml => format!("{}ാം", words.strip_suffix('്')?),
        Te => match n {
            1 => "మొదటి".into(),
            _ => {
                let base = words
                    .strip_suffix('ు')
                    .or_else(|| words.strip_suffix('ి'))
                    .unwrap_or(&words);
                format!("{base}వ")
            }
        },
    })
}

/// Phone and ID numbers are read digit by digit: ten or more digits, a leading
/// zero (044-2345678), or an Indian mobile written 98765 43210.
fn phone(c: &[char], i: usize, lang: ScriptLanguage) -> Option<(String, usize)> {
    let (run, end) = digit_run(c, i);
    let leading_zero = run.len() >= 2 && run.starts_with('0') && c.get(end) != Some(&'.');
    if run.len() >= 10 || leading_zero {
        return Some(digit_groups(c, i, false, lang));
    }
    let mobile_split = run.len() == 5
        && matches!(run.as_bytes()[0], b'6'..=b'9')
        && c.get(end) == Some(&' ')
        && digit_run(c, end + 1).0.len() == 5
        && !is_digit_at(c, end + 6);
    if mobile_split {
        return Some(digit_groups(c, i, true, lang));
    }
    None
}

/// Digit runs joined by `-` (or spaces, when `spaces`), each run spelled out,
/// with a comma between runs so the voice pauses where the writer grouped.
fn digit_groups(c: &[char], i: usize, spaces: bool, lang: ScriptLanguage) -> (String, usize) {
    let (first, mut end) = digit_run(c, i);
    let mut groups = vec![spell_digits(&first, lang)];
    loop {
        let sep_ok = match c.get(end) {
            Some('-') => true,
            Some(' ') => spaces,
            _ => false,
        };
        if !sep_ok {
            break;
        }
        let (next, next_end) = digit_run(c, end + 1);
        if next.len() < 2 {
            break;
        }
        groups.push(spell_digits(&next, lang));
        end = next_end;
    }
    (groups.join(", "), end)
}

fn spell_digits(digits: &str, lang: ScriptLanguage) -> String {
    digits
        .chars()
        .filter_map(|d| d.to_digit(10))
        .map(|d| ones(lang)[d as usize])
        .collect::<Vec<_>>()
        .join(" ")
}

fn digit_run(c: &[char], i: usize) -> (String, usize) {
    let mut j = i;
    while j < c.len() && c[j].is_ascii_digit() {
        j += 1;
    }
    (c[i.min(c.len())..j].iter().collect(), j)
}

fn is_digit_at(c: &[char], i: usize) -> bool {
    c.get(i).is_some_and(|ch| ch.is_ascii_digit())
}

/// Native digits (௨, २, ೨, ൨, ౨) read like ASCII ones.
fn ascii_digit(ch: char) -> char {
    for zero in ['௦', '०', '೦', '൦', '౦'] {
        let offset = u32::from(ch).wrapping_sub(u32::from(zero));
        if offset < 10 {
            return char::from_digit(offset, 10).unwrap_or(ch);
        }
    }
    ch
}

// ---------------------------------------------------------------- words

struct Words {
    rupees: &'static str,
    paise: &'static str,
    point: &'static str,
    percent: &'static str,
    plus: &'static str,
    hour: &'static str,
    /// The start of the hour word as people write it after a time.
    hour_root: &'static str,
    hour_with_minutes: &'static str,
    minutes: &'static str,
    minus: &'static str,
    /// Morning, afternoon, evening, night.
    periods: [&'static str; 4],
    months: [&'static str; 12],
}

fn words(lang: ScriptLanguage) -> &'static Words {
    match lang {
        Ta => &Words {
            rupees: "ரூபாய்",
            paise: "பைசா",
            point: "புள்ளி",
            percent: "சதவீதம்",
            plus: "பிளஸ்",
            hour: "மணி",
            hour_root: "மணி",
            hour_with_minutes: "மணி",
            minutes: "நிமிடம்",
            minus: "மைனஸ்",
            periods: ["காலை", "மதியம்", "மாலை", "இரவு"],
            months: [
                "ஜனவரி", "பிப்ரவரி", "மார்ச்", "ஏப்ரல்", "மே", "ஜூன்", "ஜூலை", "ஆகஸ்ட்",
                "செப்டம்பர்", "அக்டோபர்", "நவம்பர்", "டிசம்பர்",
            ],
        },
        Hi => &Words {
            rupees: "रुपये",
            paise: "पैसे",
            point: "दशमलव",
            percent: "प्रतिशत",
            plus: "प्लस",
            hour: "बजे",
            hour_root: "बज",
            hour_with_minutes: "बजकर",
            minutes: "मिनट",
            minus: "माइनस",
            periods: ["सुबह", "दोपहर", "शाम", "रात"],
            months: [
                "जनवरी", "फ़रवरी", "मार्च", "अप्रैल", "मई", "जून", "जुलाई", "अगस्त", "सितंबर",
                "अक्टूबर", "नवंबर", "दिसंबर",
            ],
        },
        Kn => &Words {
            rupees: "ರೂಪಾಯಿ",
            paise: "ಪೈಸೆ",
            point: "ಪಾಯಿಂಟ್",
            percent: "ಶೇಕಡಾ",
            plus: "ಪ್ಲಸ್",
            hour: "ಗಂಟೆ",
            hour_root: "ಗಂಟೆ",
            hour_with_minutes: "ಗಂಟೆ",
            minutes: "ನಿಮಿಷ",
            minus: "ಮೈನಸ್",
            periods: ["ಬೆಳಿಗ್ಗೆ", "ಮಧ್ಯಾಹ್ನ", "ಸಂಜೆ", "ರಾತ್ರಿ"],
            months: [
                "ಜನವರಿ", "ಫೆಬ್ರವರಿ", "ಮಾರ್ಚ್", "ಏಪ್ರಿಲ್", "ಮೇ", "ಜೂನ್", "ಜುಲೈ", "ಆಗಸ್ಟ್",
                "ಸೆಪ್ಟೆಂಬರ್", "ಅಕ್ಟೋಬರ್", "ನವೆಂಬರ್", "ಡಿಸೆಂಬರ್",
            ],
        },
        Ml => &Words {
            rupees: "രൂപ",
            paise: "പൈസ",
            point: "പോയിന്റ്",
            percent: "ശതമാനം",
            plus: "പ്ലസ്",
            hour: "മണി",
            hour_root: "മണി",
            hour_with_minutes: "മണി",
            minutes: "മിനിറ്റ്",
            minus: "മൈനസ്",
            periods: ["രാവിലെ", "ഉച്ചയ്ക്ക്", "വൈകുന്നേരം", "രാത്രി"],
            months: [
                "ജനുവരി", "ഫെബ്രുവരി", "മാർച്ച്", "ഏപ്രിൽ", "മേയ്", "ജൂൺ", "ജൂലൈ", "ഓഗസ്റ്റ്",
                "സെപ്റ്റംബർ", "ഒക്ടോബർ", "നവംബർ", "ഡിസംബർ",
            ],
        },
        Te => &Words {
            rupees: "రూపాయలు",
            paise: "పైసలు",
            point: "పాయింట్",
            percent: "శాతం",
            plus: "ప్లస్",
            hour: "గంటలు",
            hour_root: "గంట",
            hour_with_minutes: "గంటల",
            minutes: "నిమిషాలు",
            minus: "మైనస్",
            periods: ["ఉదయం", "మధ్యాహ్నం", "సాయంత్రం", "రాత్రి"],
            months: [
                "జనవరి", "ఫిబ్రవరి", "మార్చి", "ఏప్రిల్", "మే", "జూన్", "జూలై", "ఆగస్టు",
                "సెప్టెంబర్", "అక్టోబర్", "నవంబర్", "డిసెంబర్",
            ],
        },
    }
}

fn ones(lang: ScriptLanguage) -> &'static [&'static str; 10] {
    match lang {
        Ta => &[
            "பூஜ்யம்", "ஒன்று", "இரண்டு", "மூன்று", "நான்கு", "ஐந்து", "ஆறு", "ஏழு", "எட்டு",
            "ஒன்பது",
        ],
        Hi => &["शून्य", "एक", "दो", "तीन", "चार", "पाँच", "छह", "सात", "आठ", "नौ"],
        Kn => &KN_ONES,
        Ml => &ML_ONES,
        Te => &TE_ONES,
    }
}

/// Splits a value into crores, lakhs, thousands, hundreds and the rest, and lets
/// each language word each part; `true` means more follows (the joining form).
struct Scale {
    crores: fn(u64, bool) -> String,
    lakhs: fn(u64, bool) -> String,
    thousands: fn(u64, bool) -> String,
    hundreds: fn(usize, bool) -> String,
    below_hundred: fn(usize) -> String,
}

fn compose(value: u64, scale: &Scale) -> String {
    let mut parts = Vec::new();
    let mut rest = value;
    if rest >= CRORE {
        let n = rest / CRORE;
        rest %= CRORE;
        parts.push((scale.crores)(n, rest > 0));
    }
    if rest >= LAKH {
        let n = rest / LAKH;
        rest %= LAKH;
        parts.push((scale.lakhs)(n, rest > 0));
    }
    if rest >= 1_000 {
        let n = rest / 1_000;
        rest %= 1_000;
        parts.push((scale.thousands)(n, rest > 0));
    }
    if rest >= 100 {
        let n = (rest / 100) as usize;
        rest %= 100;
        parts.push((scale.hundreds)(n, rest > 0));
    }
    if rest > 0 {
        parts.push((scale.below_hundred)(rest as usize));
    }
    parts.join(" ")
}

// Hindi: every number below 100 is its own word (25 is पच्चीस, not "बीस पाँच").
const HI_0_99: [&str; 100] = [
    "शून्य", "एक", "दो", "तीन", "चार", "पाँच", "छह", "सात", "आठ", "नौ",
    "दस", "ग्यारह", "बारह", "तेरह", "चौदह", "पंद्रह", "सोलह", "सत्रह", "अठारह", "उन्नीस",
    "बीस", "इक्कीस", "बाईस", "तेईस", "चौबीस", "पच्चीस", "छब्बीस", "सत्ताईस", "अट्ठाईस", "उनतीस",
    "तीस", "इकतीस", "बत्तीस", "तैंतीस", "चौंतीस", "पैंतीस", "छत्तीस", "सैंतीस", "अड़तीस", "उनतालीस",
    "चालीस", "इकतालीस", "बयालीस", "तैंतालीस", "चवालीस", "पैंतालीस", "छियालीस", "सैंतालीस", "अड़तालीस", "उनचास",
    "पचास", "इक्यावन", "बावन", "तिरपन", "चौवन", "पचपन", "छप्पन", "सत्तावन", "अट्ठावन", "उनसठ",
    "साठ", "इकसठ", "बासठ", "तिरसठ", "चौंसठ", "पैंसठ", "छियासठ", "सड़सठ", "अड़सठ", "उनहत्तर",
    "सत्तर", "इकहत्तर", "बहत्तर", "तिहत्तर", "चौहत्तर", "पचहत्तर", "छिहत्तर", "सतहत्तर", "अठहत्तर", "उन्यासी",
    "अस्सी", "इक्यासी", "बयासी", "तिरासी", "चौरासी", "पचासी", "छियासी", "सत्तासी", "अट्ठासी", "नवासी",
    "नब्बे", "इक्यानबे", "बानबे", "तिरानबे", "चौरानबे", "पचानबे", "छियानबे", "सत्तानबे", "अट्ठानबे", "निन्यानबे",
];

fn hindi(value: u64) -> String {
    if value == 0 {
        return HI_0_99[0].into();
    }
    compose(
        value,
        &Scale {
            crores: |n, _| format!("{} करोड़", hindi(n)),
            lakhs: |n, _| format!("{} लाख", HI_0_99[n as usize]),
            thousands: |n, _| format!("{} हज़ार", HI_0_99[n as usize]),
            hundreds: |n, _| format!("{} सौ", HI_0_99[n]),
            below_hundred: |n| HI_0_99[n].into(),
        },
    )
}

// Kannada: 25 is ಇಪ್ಪತ್ತೈದು, 200 is ಇನ್ನೂರು, 2,500 is ಎರಡು ಸಾವಿರದ ಐನೂರು.
const KN_ONES: [&str; 10] = [
    "ಸೊನ್ನೆ", "ಒಂದು", "ಎರಡು", "ಮೂರು", "ನಾಲ್ಕು", "ಐದು", "ಆರು", "ಏಳು", "ಎಂಟು", "ಒಂಬತ್ತು",
];
const KN_TEENS: [&str; 10] = [
    "ಹತ್ತು", "ಹನ್ನೊಂದು", "ಹನ್ನೆರಡು", "ಹದಿಮೂರು", "ಹದಿನಾಲ್ಕು", "ಹದಿನೈದು", "ಹದಿನಾರು", "ಹದಿನೇಳು",
    "ಹದಿನೆಂಟು", "ಹತ್ತೊಂಬತ್ತು",
];
const KN_TENS: [&str; 10] = [
    "", "", "ಇಪ್ಪತ್ತು", "ಮೂವತ್ತು", "ನಲವತ್ತು", "ಐವತ್ತು", "ಅರವತ್ತು", "ಎಪ್ಪತ್ತು", "ಎಂಬತ್ತು", "ತೊಂಬತ್ತು",
];
const KN_HUNDREDS: [&str; 10] = [
    "", "ನೂರು", "ಇನ್ನೂರು", "ಮುನ್ನೂರು", "ನಾನೂರು", "ಐನೂರು", "ಆರುನೂರು", "ಏಳುನೂರು", "ಎಂಟುನೂರು",
    "ಒಂಬೈನೂರು",
];

fn kannada(value: u64) -> String {
    if value == 0 {
        return KN_ONES[0].into();
    }
    compose(
        value,
        &Scale {
            crores: |n, _| format!("{} ಕೋಟಿ", kannada(n)),
            lakhs: |n, more| format!("{} {}", kn_below_hundred(n as usize), if more { "ಲಕ್ಷದ" } else { "ಲಕ್ಷ" }),
            thousands: |n, more| {
                format!("{} {}", kn_below_hundred(n as usize), if more { "ಸಾವಿರದ" } else { "ಸಾವಿರ" })
            },
            // ನೂರು → ನೂರ when more follows (ನೂರ ಇಪ್ಪತ್ತು).
            hundreds: |n, more| {
                let word = KN_HUNDREDS[n];
                if more {
                    word.strip_suffix('ು').unwrap_or(word).to_string()
                } else {
                    word.to_string()
                }
            },
            below_hundred: kn_below_hundred,
        },
    )
}

fn kn_below_hundred(n: usize) -> String {
    match n {
        0..=9 => KN_ONES[n].into(),
        10..=19 => KN_TEENS[n - 10].into(),
        _ => {
            let tens = KN_TENS[n / 10];
            let one = KN_ONES[n % 10];
            if n % 10 == 0 {
                return tens.into();
            }
            // ಇಪ್ಪತ್ತು + ಐದು → ಇಪ್ಪತ್ತೈದು; ಇಪ್ಪತ್ತು + ಮೂರು → ಇಪ್ಪತ್ಮೂರು.
            let base = tens.strip_suffix("ತು").unwrap_or(tens);
            let mut rest = one.chars();
            let sign = match rest.next() {
                Some('ಒ') => Some('ೊ'),
                Some('ಎ') => Some('ೆ'),
                Some('ಐ') => Some('ೈ'),
                Some('ಆ') => Some('ಾ'),
                Some('ಏ') => Some('ೇ'),
                _ => None,
            };
            match sign {
                Some(sign) => format!("{base}ತ{sign}{}", rest.as_str()),
                None => format!("{base}{one}"),
            }
        }
    }
}

// Malayalam: 25 is ഇരുപത്തഞ്ച്, 2,500 is രണ്ടായിരത്തി അഞ്ഞൂറ്.
const ML_ONES: [&str; 10] = [
    "പൂജ്യം", "ഒന്ന്", "രണ്ട്", "മൂന്ന്", "നാല്", "അഞ്ച്", "ആറ്", "ഏഴ്", "എട്ട്", "ഒമ്പത്",
];
const ML_TEENS: [&str; 10] = [
    "പത്ത്", "പതിനൊന്ന്", "പന്ത്രണ്ട്", "പതിമൂന്ന്", "പതിനാല്", "പതിനഞ്ച്", "പതിനാറ്", "പതിനേഴ്",
    "പതിനെട്ട്", "പത്തൊമ്പത്",
];
const ML_TENS: [&str; 10] = [
    "", "", "ഇരുപത്", "മുപ്പത്", "നാൽപ്പത്", "അമ്പത്", "അറുപത്", "എഴുപത്", "എൺപത്", "തൊണ്ണൂറ്",
];
const ML_TENS_JOIN: [&str; 10] = [
    "", "", "ഇരുപത്ത", "മുപ്പത്ത", "നാൽപ്പത്ത", "അമ്പത്ത", "അറുപത്ത", "എഴുപത്ത", "എൺപത്ത", "തൊണ്ണൂറ്റ",
];
const ML_ONES_JOIN: [&str; 10] = [
    "", "ിയൊന്ന്", "ിരണ്ട്", "ിമൂന്ന്", "ിനാല്", "ഞ്ച്", "ിയാറ്", "ിയേഴ്", "ിയെട്ട്", "ിയൊമ്പത്",
];
const ML_HUNDREDS: [&str; 10] = [
    "", "നൂറ്", "ഇരുനൂറ്", "മുന്നൂറ്", "നാനൂറ്", "അഞ്ഞൂറ്", "അറുനൂറ്", "എഴുനൂറ്", "എണ്ണൂറ്",
    "തൊള്ളായിരം",
];
const ML_HUNDREDS_JOIN: [&str; 10] = [
    "", "നൂറ്റി", "ഇരുനൂറ്റി", "മുന്നൂറ്റി", "നാനൂറ്റി", "അഞ്ഞൂറ്റി", "അറുനൂറ്റി", "എഴുനൂറ്റി",
    "എണ്ണൂറ്റി", "തൊള്ളായിരത്തി",
];
const ML_THOUSANDS: [&str; 10] = [
    "", "ആയിരം", "രണ്ടായിരം", "മൂവായിരം", "നാലായിരം", "അയ്യായിരം", "ആറായിരം", "ഏഴായിരം",
    "എണ്ണായിരം", "ഒമ്പതിനായിരം",
];

fn malayalam(value: u64) -> String {
    if value == 0 {
        return ML_ONES[0].into();
    }
    compose(
        value,
        &Scale {
            crores: |n, _| {
                let head = if n == 1 { "ഒരു".to_string() } else { malayalam(n) };
                format!("{head} കോടി")
            },
            lakhs: |n, more| {
                let head = if n == 1 { "ഒരു".to_string() } else { ml_below_hundred(n as usize) };
                format!("{head} {}", if more { "ലക്ഷത്തി" } else { "ലക്ഷം" })
            },
            // ആയിരം → ആയിരത്തി when more follows.
            thousands: |n, more| {
                let word = if n <= 9 {
                    ML_THOUSANDS[n as usize].to_string()
                } else {
                    format!("{} ആയിരം", ml_below_hundred(n as usize))
                };
                if more {
                    format!("{}ത്തി", word.strip_suffix('ം').unwrap_or(&word))
                } else {
                    word
                }
            },
            hundreds: |n, more| if more { ML_HUNDREDS_JOIN[n] } else { ML_HUNDREDS[n] }.into(),
            below_hundred: ml_below_hundred,
        },
    )
}

fn ml_below_hundred(n: usize) -> String {
    match n {
        0..=9 => ML_ONES[n].into(),
        10..=19 => ML_TEENS[n - 10].into(),
        _ if n % 10 == 0 => ML_TENS[n / 10].into(),
        _ => format!("{}{}", ML_TENS_JOIN[n / 10], ML_ONES_JOIN[n % 10]),
    }
}

// Telugu: 250 is రెండు వందల యాభై, 2,40,000 is రెండు లక్షల నలభై వేలు.
const TE_ONES: [&str; 10] = [
    "సున్నా", "ఒకటి", "రెండు", "మూడు", "నాలుగు", "ఐదు", "ఆరు", "ఏడు", "ఎనిమిది", "తొమ్మిది",
];
const TE_TEENS: [&str; 10] = [
    "పది", "పదకొండు", "పన్నెండు", "పదమూడు", "పద్నాలుగు", "పదిహేను", "పదహారు", "పదిహేడు",
    "పద్దెనిమిది", "పందొమ్మిది",
];
const TE_TENS: [&str; 10] = [
    "", "", "ఇరవై", "ముప్పై", "నలభై", "యాభై", "అరవై", "డెబ్బై", "ఎనభై", "తొంభై",
];

fn telugu(value: u64) -> String {
    if value == 0 {
        return TE_ONES[0].into();
    }
    compose(
        value,
        &Scale {
            crores: |n, more| match n {
                1 => "ఒక కోటి".into(),
                _ => format!("{} {}", telugu(n), if more { "కోట్ల" } else { "కోట్లు" }),
            },
            lakhs: |n, more| match n {
                1 => "ఒక లక్ష".into(),
                _ => format!("{} {}", te_below_hundred(n as usize), if more { "లక్షల" } else { "లక్షలు" }),
            },
            thousands: |n, more| match n {
                1 => "వెయ్యి".into(),
                _ => format!("{} {}", te_below_hundred(n as usize), if more { "వేల" } else { "వేలు" }),
            },
            hundreds: |n, more| match (n, more) {
                (1, false) => "వంద".into(),
                (1, true) => "నూట".into(),
                _ => format!("{} {}", TE_ONES[n], if more { "వందల" } else { "వందలు" }),
            },
            below_hundred: te_below_hundred,
        },
    )
}

fn te_below_hundred(n: usize) -> String {
    match n {
        0..=9 => TE_ONES[n].into(),
        10..=19 => TE_TEENS[n - 10].into(),
        _ if n % 10 == 0 => TE_TENS[n / 10].into(),
        _ => format!("{} {}", TE_TENS[n / 10], TE_ONES[n % 10]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say(text: &str, lang: ScriptLanguage) -> String {
        expand_numbers(text, lang)
    }

    #[test]
    fn hindi_numbers_below_hundred_are_single_words() {
        assert_eq!(hindi(25), "पच्चीस");
        assert_eq!(hindi(99), "निन्यानबे");
        assert_eq!(hindi(240_000), "दो लाख चालीस हज़ार");
        assert_eq!(hindi(15_000_000), "एक करोड़ पचास लाख");
    }

    #[test]
    fn kannada_malayalam_telugu_join_like_speech() {
        assert_eq!(kannada(25), "ಇಪ್ಪತ್ತೈದು");
        assert_eq!(kannada(23), "ಇಪ್ಪತ್ಮೂರು");
        assert_eq!(kannada(250), "ಇನ್ನೂರ ಐವತ್ತು");
        assert_eq!(kannada(240_000), "ಎರಡು ಲಕ್ಷದ ನಲವತ್ತು ಸಾವಿರ");
        assert_eq!(malayalam(25), "ഇരുപത്തഞ്ച്");
        assert_eq!(malayalam(21), "ഇരുപത്തിയൊന്ന്");
        assert_eq!(malayalam(2_500), "രണ്ടായിരത്തി അഞ്ഞൂറ്");
        assert_eq!(telugu(250), "రెండు వందల యాభై");
        assert_eq!(telugu(120), "నూట ఇరవై");
        assert_eq!(telugu(240_000), "రెండు లక్షల నలభై వేలు");
    }

    #[test]
    fn rupee_amounts_with_indian_or_western_commas() {
        assert_eq!(
            say("விலை ₹2,40,000 மட்டுமே", Ta),
            "விலை இரண்டு இலட்சத்து நாற்பது ஆயிரம் ரூபாய் மட்டுமே"
        );
        assert_eq!(say("Rs. 1,000,000", Hi), "दस लाख रुपये");
        assert_eq!(say("₹500/- मात्र", Hi), "पाँच सौ रुपये मात्र");
        assert_eq!(say("₹99.50", Hi), "निन्यानबे रुपये पचास पैसे");
        assert_eq!(say("₹1,50,00,000", Te), "ఒక కోటి యాభై లక్షలు రూపాయలు");
    }

    #[test]
    fn decimals_percent_and_lists() {
        assert_eq!(say("3.5", Ta), "மூன்று புள்ளி ஐந்து");
        assert_eq!(say("12.5%", Hi), "बारह दशमलव पाँच प्रतिशत");
        assert_eq!(say("50 %", Ml), "അമ്പത് ശതമാനം");
        // A list stays a list.
        assert_eq!(say("10,20,30", Hi), "दस,बीस,तीस");
    }

    #[test]
    fn dates_are_day_first() {
        assert_eq!(say("15/03 को", Hi), "पंद्रह मार्च को");
        assert_eq!(
            say("15/03/2026", Ta),
            "மார்ச் பதினைந்து, இரண்டாயிரத்து இருபத்து ஆறு"
        );
        assert_eq!(say("5-8-2025", Te), "ఆగస్టు ఐదు, రెండు వేల ఇరవై ఐదు");
        // Fractions and ranges are not dates.
        assert_eq!(say("3/4", Hi), "तीन/चार");
        assert_eq!(say("10-12", Hi), "दस-बारह");
        assert_eq!(say("31/13", Hi), "इकतीस/तेरह");
    }

    #[test]
    fn times_name_the_hour() {
        assert_eq!(say("10:30", Hi), "साढ़े दस बजे");
        assert_eq!(say("10:20", Hi), "दस बजकर बीस मिनट");
        assert_eq!(say("9:00", Ta), "ஒன்பது மணி");
        assert_eq!(say("10:20 மணிக்கு", Ta), "பத்து இருபது மணிக்கு");
        assert_eq!(say("5:00 बजे", Hi), "पाँच बजे");
    }

    #[test]
    fn half_and_quarter_hours_are_said_naturally() {
        assert_eq!(say("1:30", Hi), "डेढ़ बजे");
        assert_eq!(say("2:30", Hi), "ढाई बजे");
        assert_eq!(say("4:15", Hi), "सवा चार बजे");
        assert_eq!(say("4:45", Hi), "पौने पाँच बजे");
        assert_eq!(say("10:30", Ta), "பத்தரை மணி");
        assert_eq!(say("10:30 மணிக்கு", Ta), "பத்தரை மணிக்கு");
        assert_eq!(say("6:15", Ta), "ஆறே கால் மணி");
        assert_eq!(say("10:30", Kn), "ಹತ್ತೂವರೆ ಗಂಟೆ");
        assert_eq!(say("10:30", Ml), "പത്തര മണി");
        assert_eq!(say("10:30", Te), "పదిన్నర గంటలు");
    }

    #[test]
    fn am_pm_and_24_hour_times_name_the_part_of_day() {
        assert_eq!(say("6:30 PM", Hi), "शाम साढ़े छह बजे");
        assert_eq!(say("10 am को", Hi), "सुबह दस बजे को");
        assert_eq!(say("7p.m.", Ta), "இரவு ஏழு மணி");
        assert_eq!(say("18:30", Hi), "शाम साढ़े छह बजे");
        assert_eq!(say("14:00", Te), "మధ్యాహ్నం రెండు గంటలు");
        assert_eq!(say("9:00 AM", Kn), "ಬೆಳಿಗ್ಗೆ ಒಂಬತ್ತು ಗಂಟೆ");
        // The text already names the part of the day.
        assert_eq!(say("மாலை 6:30 PM மணிக்கு", Ta), "மாலை ஆறரை மணிக்கு");
        assert_eq!(say("शाम 18:30", Hi), "शाम साढ़े छह बजे");
        assert_eq!(say("रात 9 pm", Hi), "रात नौ बजे");
        // "am" glued to a word is not a time.
        assert_eq!(say("10 amazing", Hi), "दस amazing");
    }

    #[test]
    fn ordinals_in_english_or_native_endings() {
        assert_eq!(say("1st", Hi), "पहला");
        assert_eq!(say("5th", Hi), "पाँचवाँ");
        assert_eq!(say("5वीं कक्षा", Hi), "पाँचवीं कक्षा");
        assert_eq!(say("15-ஆம் தேதி", Ta), "பதினைந்தாம் தேதி");
        assert_eq!(say("5வது", Ta), "ஐந்தாவது");
        assert_eq!(say("21st", Ta), "இருபத்து ஒன்றாம்");
        assert_eq!(say("5ನೇ", Kn), "ಐದನೇ");
        assert_eq!(say("5ാം", Ml), "അഞ്ചാം");
        assert_eq!(say("10వ", Te), "పదవ");
        // Not an ending: a word that only starts like one.
        assert_eq!(say("5వరకు", Te), "ఐదువరకు");
    }

    #[test]
    fn negative_numbers_but_not_ranges() {
        assert_eq!(say("-5°", Hi), "माइनस पाँच°");
        assert_eq!(say("तापमान −3.5 है", Hi), "तापमान माइनस तीन दशमलव पाँच है");
        assert_eq!(say("10-12", Hi), "दस-बारह");
        assert_eq!(say("COVID-19", Hi), "COVID-उन्नीस");
    }

    #[test]
    fn phone_numbers_are_spelled_out() {
        assert_eq!(
            say("98765 43210", Hi),
            "नौ आठ सात छह पाँच, चार तीन दो एक शून्य"
        );
        assert_eq!(
            say("+91 98765 43210", Hi),
            "प्लस नौ एक, नौ आठ सात छह पाँच, चार तीन दो एक शून्य"
        );
        assert_eq!(say("9876543210", Kn), "ಒಂಬತ್ತು ಎಂಟು ಏಳು ಆರು ಐದು ನಾಲ್ಕು ಮೂರು ಎರಡು ಒಂದು ಸೊನ್ನೆ");
        assert_eq!(
            say("044-2345678", Ta),
            "பூஜ்யம் நான்கு நான்கு, இரண்டு மூன்று நான்கு ஐந்து ஆறு ஏழு எட்டு"
        );
    }

    #[test]
    fn native_digits_read_too() {
        assert_eq!(say("₹२,४०,०००", Hi), "दो लाख चालीस हज़ार रुपये");
    }
}
