//! Deterministic Unicode-safe ADR filename slugification.
//!
//! Converts free-form ADR titles into strictly lowercase ASCII kebab-case slugs
//! (`[a-z0-9-]+`) that remain idempotent (`slugify(&slugify(x)) == slugify(x)`)
//! and match legacy `pyadr` / MADR filename expectations.

use unicode_normalization::UnicodeNormalization;

/// Converts an arbitrary ADR title into a deterministic ASCII kebab-case slug
/// compatible with `pyadr` / MADR filenames.
///
/// Applies NFKD decomposition so accented Latin letters (e.g. `Café`) fold to
/// their ASCII base characters while stripping combining diacritic marks rather
/// than splitting words on accents.
pub fn slugify(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut prev_hyphen = true; // suppresses leading hyphens

    for ch in transliterate(&title.nfkd().collect::<String>()).chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_hyphen = false;
        } else if !prev_hyphen {
            // Preserve combining diacritics safely by ignoring non-ASCII mark chars
            // without injecting hyphens inside decomposed characters.
            if !unicode_normalization::char::is_combining_mark(ch) {
                out.push('-');
                prev_hyphen = true;
            }
        }
    }

    while out.ends_with('-') {
        out.pop();
    }

    out
}

/// Spells Latin letters that NFKD leaves undecomposed the way `unidecode`
/// (behind `pyadr`'s `python-slugify`) does, so slugs match pyadr filenames.
fn transliterate(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    for ch in title.chars() {
        match ch {
            'ß' | 'ẞ' => out.push_str("ss"),
            'ø' | 'Ø' => out.push('o'),
            'ł' | 'Ł' => out.push('l'),
            'ı' => out.push('i'),
            'æ' | 'Æ' => out.push_str("ae"),
            'œ' | 'Œ' => out.push_str("oe"),
            'đ' | 'Đ' | 'ð' | 'Ð' => out.push('d'),
            'þ' | 'Þ' => out.push_str("th"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::slugify;
    use proptest::prelude::*;

    #[test]
    fn slugify_handles_standard_adr_titles() {
        assert_eq!(
            slugify("Use Idempotency Keys & Async Backoff!"),
            "use-idempotency-keys-async-backoff"
        );
        assert_eq!(slugify("Café API v2 — Deprecate"), "cafe-api-v2-deprecate");
        assert_eq!(slugify("  ---Hello___World---  "), "hello-world");
    }

    // Issue #7: letters with no NFKD decomposition must transliterate the way
    // pyadr's python-slugify does, so existing pyadr filenames stay stable.
    #[test]
    fn slugify_transliterates_non_decomposing_latin_letters() {
        assert_eq!(slugify("Straße Øl"), "strasse-ol");
        assert_eq!(slugify("Łódź Æther Œuvre"), "lodz-aether-oeuvre");
        assert_eq!(slugify("Þing Ðoor đ"), "thing-door-d");
        assert_eq!(slugify("Kırık"), "kirik");
        assert_eq!(slugify("GROẞ"), "gross");
        // Precomposed ǿ (U+01FF) and its decomposed form both reach `o`.
        assert_eq!(slugify("S\u{01FF}l"), "sol");
        assert_eq!(slugify("S\u{00F8}\u{0301}l"), "sol");
    }

    proptest! {
        #[test]
        fn slugify_is_idempotent_and_strict_ascii_kebab(input in ".*") {
            let s1 = slugify(&input);
            let s2 = slugify(&s1);
            prop_assert_eq!(&s1, &s2);
            prop_assert!(!s1.starts_with('-'));
            prop_assert!(!s1.ends_with('-'));
            prop_assert!(!s1.contains("--"));
            prop_assert!(s1.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'));
        }
    }
}
