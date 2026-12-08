use std::{collections::BTreeMap, sync::OnceLock};
use windows_sys::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};

type Messages = BTreeMap<String, String>;
const SOURCES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/locales.rs"));

fn source(tag: &str) -> Option<&'static str> {
    SOURCES
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(tag))
        .map(|(_, json)| *json)
}

pub fn text(key: &str) -> &'static str {
    static MESSAGES: OnceLock<Messages> = OnceLock::new();
    MESSAGES
        .get_or_init(|| {
            let mut name = [0; 85];
            let length = unsafe {
                LCIDToLocaleName(GetUserDefaultUILanguage().into(), name.as_mut_ptr(), 85, 0)
            };
            let locale =
                String::from_utf16_lossy(&name[..length.saturating_sub(1).max(0) as usize]);
            load(&locale)
        })
        .get(key)
        .map_or("?", String::as_str)
}

fn load(locale: &str) -> Messages {
    let parse = |json| serde_json::from_str::<Messages>(json).ok();
    let mut messages = source("en")
        .and_then(parse)
        .expect("embedded English translations");
    for tag in [locale.split('-').next().unwrap_or_default(), locale] {
        if !tag.eq_ignore_ascii_case("en")
            && let Some(overrides) = source(tag).and_then(parse)
        {
            messages.extend(overrides);
        }
    }
    messages
}

pub fn interpolate(template: &str, args: &[String]) -> String {
    let mut output = String::with_capacity(template.len());
    let mut rest = template;
    while let Some((prefix, tail)) = rest.split_once('{') {
        output.push_str(prefix);
        let Some((index, after)) = tail.split_once('}') else {
            output.push('{');
            rest = tail;
            break;
        };
        if let Some(value) = index.parse::<usize>().ok().and_then(|i| args.get(i)) {
            output.push_str(value);
        } else {
            output.push('{');
            output.push_str(index);
            output.push('}');
        }
        rest = after;
    }
    output.push_str(rest);
    output
}

macro_rules! tr {
    ($key:literal $(,)?) => { $crate::language::text($key) };
    ($key:literal, $($arg:expr),+ $(,)?) => {
        $crate::language::interpolate($crate::language::text($key), &[$($arg.to_string()),+])
    };
}

pub(crate) use tr;

#[cfg(test)]
mod tests {
    use super::{interpolate, load};

    #[test]
    fn locale_fallback_and_ordered_arguments() {
        let english = load("xx-YY");
        let russian = load("ru-RU");
        assert_eq!(english["refresh"], "Refresh");
        assert_ne!(russian["refresh"], english["refresh"]);
        assert_eq!(
            interpolate("{1} {0}", &["{1}".into(), "second".into()]),
            "second {1}"
        );
    }
}
