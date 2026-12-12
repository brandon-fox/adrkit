use std::cmp::Ordering;
use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BumpLevel {
    None,
    Patch,
    Minor,
    Major,
}

impl BumpLevel {
    pub fn parse_cut_bump(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "patch" => Some(Self::Patch),
            "minor" => Some(Self::Minor),
            "major" => Some(Self::Major),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Patch => "patch",
            Self::Minor => "minor",
            Self::Major => "major",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreIdent {
    Numeric(u64),
    AlphaNum(String),
}

impl Ord for PreIdent {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Numeric(a), Self::Numeric(b)) => a.cmp(b),
            (Self::Numeric(_), Self::AlphaNum(_)) => Ordering::Less,
            (Self::AlphaNum(_), Self::Numeric(_)) => Ordering::Greater,
            (Self::AlphaNum(a), Self::AlphaNum(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreIdent {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for PreIdent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Numeric(n) => write!(f, "{n}"),
            Self::AlphaNum(s) => f.write_str(s),
        }
    }
}

#[derive(Debug, Clone, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Vec<PreIdent>,
    pub build: Option<String>,
}

impl PartialEq for SemVer {
    fn eq(&self, other: &Self) -> bool {
        self.major == other.major
            && self.minor == other.minor
            && self.patch == other.patch
            && self.pre == other.pre
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => {
                    for (a, b) in self.pre.iter().zip(other.pre.iter()) {
                        let ord = a.cmp(b);
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                    self.pre.len().cmp(&other.pre.len())
                }
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            f.write_str("-")?;
            for (idx, part) in self.pre.iter().enumerate() {
                if idx > 0 {
                    f.write_str(".")?;
                }
                write!(f, "{part}")?;
            }
        }
        if let Some(ref b) = self.build {
            write!(f, "+{b}")?;
        }
        Ok(())
    }
}

fn parse_u64_no_leading_zero(part: &str, label: &str) -> Result<u64, String> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("invalid {label} component '{part}'"));
    }
    if part.len() > 1 && part.starts_with('0') {
        return Err(format!(
            "SemVer {label} component '{part}' cannot have leading zeros"
        ));
    }
    part.parse::<u64>()
        .map_err(|e| format!("invalid {label} '{part}': {e}"))
}

impl SemVer {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("version string cannot be empty".to_string());
        }
        if trimmed.starts_with('v') || trimmed.starts_with('V') {
            return Err(format!(
                "SemVer version '{trimmed}' must not start with 'v' prefix"
            ));
        }
        let (without_build, build) = match trimmed.split_once('+') {
            Some((left, right)) => {
                if right.is_empty()
                    || right
                        .split('.')
                        .any(|seg| seg.is_empty() || !seg.bytes().all(is_ident_char))
                {
                    return Err(format!("invalid SemVer build metadata in '{trimmed}'"));
                }
                (left, Some(right.to_string()))
            }
            None => (trimmed, None),
        };

        let (core, pre_raw) = match without_build.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (without_build, None),
        };

        let parts: Vec<&str> = core.split('.').collect();
        if parts.len() != 3 {
            return Err(format!(
                "expected MAJOR.MINOR.PATCH version, got '{trimmed}'"
            ));
        }
        let major = parse_u64_no_leading_zero(parts[0], "major")?;
        let minor = parse_u64_no_leading_zero(parts[1], "minor")?;
        let patch = parse_u64_no_leading_zero(parts[2], "patch")?;

        let mut pre = Vec::new();
        if let Some(p_str) = pre_raw {
            if p_str.is_empty() {
                return Err(format!("empty prerelease identifier in '{trimmed}'"));
            }
            for seg in p_str.split('.') {
                if seg.is_empty() || !seg.bytes().all(is_ident_char) {
                    return Err(format!(
                        "invalid prerelease identifier '{seg}' in '{trimmed}'"
                    ));
                }
                if seg.bytes().all(|b| b.is_ascii_digit()) {
                    let num = parse_u64_no_leading_zero(seg, "prerelease")?;
                    pre.push(PreIdent::Numeric(num));
                } else {
                    pre.push(PreIdent::AlphaNum(seg.to_string()));
                }
            }
        }

        Ok(Self {
            major,
            minor,
            patch,
            pre,
            build,
        })
    }

    pub fn parse_tag(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        let rest = trimmed
            .strip_prefix('v')
            .ok_or_else(|| format!("release tag '{trimmed}' must start with lowercase 'v'"))?;
        Self::parse(rest)
    }

    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }

    /// Maps this SemVer to its PEP 440 spelling, or `None` when no valid PEP 440 form exists.
    ///
    /// Supported prerelease shapes are `<label>` and `<label>.<n>` where `<label>` is one of
    /// `alpha`/`a`, `beta`/`b`, `rc`/`c`/`pre`/`preview` (PEP 440 rc spellings) or `dev`.
    /// Anything else (e.g. `-foo.1`, `-alpha.beta`) has no PEP 440 equivalent and would fail
    /// Python packaging, so it is rejected rather than mapped to an invalid string.
    pub fn to_pep440(&self) -> Option<String> {
        let base = format!("{}.{}.{}", self.major, self.minor, self.patch);
        let (label, n) = match self.pre.as_slice() {
            [] => return Some(base),
            [PreIdent::AlphaNum(tag)] => (tag, 0),
            [PreIdent::AlphaNum(tag), PreIdent::Numeric(n)] => (tag, *n),
            _ => return None,
        };
        let mapped = match label.to_ascii_lowercase().as_str() {
            "alpha" | "a" => format!("{base}a{n}"),
            "beta" | "b" => format!("{base}b{n}"),
            "rc" | "c" | "pre" | "preview" => format!("{base}rc{n}"),
            "dev" => format!("{base}.dev{n}"),
            _ => return None,
        };
        Some(mapped)
    }

    pub fn matches_pep440(&self, raw: &str) -> bool {
        self.to_pep440().is_some_and(|v| raw.trim() == v)
    }

    pub fn next_for_bump(&self, bump: BumpLevel) -> Result<Self, String> {
        match bump {
            BumpLevel::None => Err("cannot compute next version for BumpLevel::None".to_string()),
            BumpLevel::Patch => {
                if !self.pre.is_empty() {
                    Ok(Self {
                        major: self.major,
                        minor: self.minor,
                        patch: self.patch,
                        pre: Vec::new(),
                        build: None,
                    })
                } else {
                    Ok(Self {
                        major: self.major,
                        minor: self.minor,
                        patch: self.patch + 1,
                        pre: Vec::new(),
                        build: None,
                    })
                }
            }
            BumpLevel::Minor => Ok(Self {
                major: self.major,
                minor: self.minor + 1,
                patch: 0,
                pre: Vec::new(),
                build: None,
            }),
            BumpLevel::Major => Ok(Self {
                major: self.major + 1,
                minor: 0,
                patch: 0,
                pre: Vec::new(),
                build: None,
            }),
        }
    }

    pub fn resolve_target(&self, spec: &str) -> Result<Self, String> {
        let trimmed = spec.trim();
        if let Some(bump) = BumpLevel::parse_cut_bump(trimmed) {
            return self.next_for_bump(bump);
        }
        Self::parse(trimmed)
    }
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-'
}

pub fn bump_between(prev: &SemVer, next: &SemVer) -> Option<BumpLevel> {
    if next <= prev {
        return None;
    }
    if next.major > prev.major {
        Some(BumpLevel::Major)
    } else if next.minor > prev.minor {
        Some(BumpLevel::Minor)
    } else {
        Some(BumpLevel::Patch)
    }
}

pub fn breaking_bump_for(current: &SemVer) -> BumpLevel {
    if current.major == 0 {
        BumpLevel::Minor
    } else {
        BumpLevel::Major
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn semver_ordering_and_pep440_mapping() {
        let a1 = SemVer::parse("1.0.0-alpha.1").expect("alpha.1");
        let ab = SemVer::parse("1.0.0-alpha.beta").expect("alpha.beta");
        let beta = SemVer::parse("1.0.0-beta").expect("beta");
        let rc1 = SemVer::parse("1.0.0-rc.1").expect("rc.1");
        let rel = SemVer::parse("1.0.0").expect("1.0.0");

        assert!(a1 < ab);
        assert!(ab < beta);
        assert!(beta < rc1);
        assert!(rc1 < rel);

        assert_eq!(a1.to_pep440().as_deref(), Some("1.0.0a1"));
        assert_eq!(beta.to_pep440().as_deref(), Some("1.0.0b0"));
        assert_eq!(rc1.to_pep440().as_deref(), Some("1.0.0rc1"));
        assert_eq!(rel.to_pep440().as_deref(), Some("1.0.0"));
        assert!(rc1.matches_pep440("1.0.0rc1"));

        assert!(SemVer::parse("v0.1.0").is_err());
        assert_eq!(SemVer::parse_tag("v0.1.0").unwrap().to_string(), "0.1.0");
        assert!(SemVer::parse("01.0.0").is_err());
    }

    #[test]
    fn prerelease_without_pep440_mapping_is_rejected() {
        let preview = SemVer::parse("0.2.0-preview.1").unwrap();
        assert_eq!(preview.to_pep440().as_deref(), Some("0.2.0rc1"));
        for raw in ["0.2.0-foo.1", "1.0.0-alpha.beta", "1.0.0-x", "1.0.0-rc.1.2"] {
            let sv = SemVer::parse(raw).unwrap();
            assert_eq!(sv.to_pep440(), None, "{raw} must have no PEP 440 form");
            assert!(!sv.matches_pep440(&format!("{}.{}.{}", sv.major, sv.minor, sv.patch)));
        }
    }

    #[test]
    fn zero_major_breaking_bump_maps_to_minor() {
        let zero = SemVer::parse("0.1.0").unwrap();
        let one = SemVer::parse("1.0.0").unwrap();
        assert_eq!(breaking_bump_for(&zero), BumpLevel::Minor);
        assert_eq!(breaking_bump_for(&one), BumpLevel::Major);
    }

    #[test]
    fn parse_rejects_malformed_versions_with_a_reason() {
        let cases = [
            ("", "cannot be empty"),
            ("   ", "cannot be empty"),
            ("V1.0.0", "'v' prefix"),
            ("1.0", "MAJOR.MINOR.PATCH"),
            ("1.0.0.0", "MAJOR.MINOR.PATCH"),
            ("1.x.0", "invalid minor"),
            ("1.0.00", "leading zeros"),
            ("99999999999999999999.0.0", "invalid major"),
            ("1.0.0+", "build metadata"),
            ("1.0.0+a..b", "build metadata"),
            ("1.0.0+a_b", "build metadata"),
            ("1.0.0-", "empty prerelease"),
            ("1.0.0-a..b", "invalid prerelease identifier"),
            ("1.0.0-a_b", "invalid prerelease identifier"),
            ("1.0.0-01", "leading zeros"),
        ];
        for (raw, expect) in cases {
            let err = SemVer::parse(raw).expect_err(raw);
            assert!(err.contains(expect), "{raw:?}: {err}");
        }
    }

    #[test]
    fn parse_tag_requires_a_lowercase_v() {
        assert!(SemVer::parse_tag("0.1.0")
            .unwrap_err()
            .contains("lowercase 'v'"));
        assert!(SemVer::parse_tag("V0.1.0").is_err());
        assert_eq!(SemVer::parse_tag(" v1.2.3 ").unwrap().to_string(), "1.2.3");
    }

    #[test]
    fn build_metadata_is_kept_but_ignored_for_equality_and_order() {
        let plain = SemVer::parse("1.0.0-rc.1").unwrap();
        let built = SemVer::parse("1.0.0-rc.1+build.5").unwrap();
        assert_eq!(built.build.as_deref(), Some("build.5"));
        assert_eq!(built.to_string(), "1.0.0-rc.1+build.5");
        assert_eq!(plain, built);
        assert_eq!(plain.cmp(&built), Ordering::Equal);
        assert!(built.is_prerelease());
        assert!(!SemVer::parse("1.0.0+x").unwrap().is_prerelease());
    }

    #[test]
    fn prerelease_identifiers_order_per_semver_spec() {
        let ordered = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
        ];
        for pair in ordered.windows(2) {
            let (lo, hi) = (
                SemVer::parse(pair[0]).unwrap(),
                SemVer::parse(pair[1]).unwrap(),
            );
            assert!(lo < hi, "{} < {}", pair[0], pair[1]);
            assert!(hi > lo);
            assert_eq!(lo.partial_cmp(&hi), Some(Ordering::Less));
        }
        assert_eq!(PreIdent::Numeric(7).to_string(), "7");
        assert_eq!(PreIdent::AlphaNum("rc".into()).to_string(), "rc");
    }

    #[test]
    fn pep440_covers_every_label_spelling() {
        for (raw, want) in [
            ("1.0.0-a.2", "1.0.0a2"),
            ("1.0.0-b", "1.0.0b0"),
            ("1.0.0-c.3", "1.0.0rc3"),
            ("1.0.0-pre", "1.0.0rc0"),
            ("1.0.0-RC.4", "1.0.0rc4"),
            ("1.0.0-dev.5", "1.0.0.dev5"),
        ] {
            assert_eq!(
                SemVer::parse(raw).unwrap().to_pep440().as_deref(),
                Some(want),
                "{raw}"
            );
        }
        assert!(SemVer::parse("1.0.0").unwrap().matches_pep440(" 1.0.0 "));
        assert!(!SemVer::parse("1.0.0-rc.1").unwrap().matches_pep440("1.0.0"));
    }

    #[test]
    fn next_for_bump_resets_lower_components_and_drops_prerelease() {
        let v = SemVer::parse("1.2.3").unwrap();
        assert_eq!(
            v.next_for_bump(BumpLevel::Patch).unwrap().to_string(),
            "1.2.4"
        );
        assert_eq!(
            v.next_for_bump(BumpLevel::Minor).unwrap().to_string(),
            "1.3.0"
        );
        assert_eq!(
            v.next_for_bump(BumpLevel::Major).unwrap().to_string(),
            "2.0.0"
        );
        assert!(v.next_for_bump(BumpLevel::None).is_err());
        let pre = SemVer::parse("1.2.3-rc.1+b").unwrap();
        assert_eq!(
            pre.next_for_bump(BumpLevel::Patch).unwrap().to_string(),
            "1.2.3"
        );
    }

    #[test]
    fn resolve_target_accepts_a_bump_word_or_an_explicit_version() {
        let v = SemVer::parse("0.4.1").unwrap();
        assert_eq!(v.resolve_target(" Minor ").unwrap().to_string(), "0.5.0");
        assert_eq!(
            v.resolve_target("2.0.0-rc.1").unwrap().to_string(),
            "2.0.0-rc.1"
        );
        assert!(v.resolve_target("sideways").is_err());
    }

    #[test]
    fn bump_between_names_the_highest_changed_component() {
        let p = |s: &str| SemVer::parse(s).unwrap();
        assert_eq!(
            bump_between(&p("1.2.3"), &p("2.0.0")),
            Some(BumpLevel::Major)
        );
        assert_eq!(
            bump_between(&p("1.2.3"), &p("1.3.0")),
            Some(BumpLevel::Minor)
        );
        assert_eq!(
            bump_between(&p("1.2.3"), &p("1.2.4")),
            Some(BumpLevel::Patch)
        );
        assert_eq!(bump_between(&p("1.2.3"), &p("1.2.3")), None);
        assert_eq!(bump_between(&p("1.2.3"), &p("1.2.2")), None);
        assert_eq!(BumpLevel::parse_cut_bump(" PATCH "), Some(BumpLevel::Patch));
        assert_eq!(BumpLevel::parse_cut_bump("none"), None);
        assert_eq!(BumpLevel::None.as_str(), "none");
        assert!(BumpLevel::Major > BumpLevel::Minor);
    }

    proptest! {
        #[test]
        fn prop_semver_roundtrip_and_monotonic_bumps(
            major in 0u64..100,
            minor in 0u64..100,
            patch in 0u64..100,
        ) {
            let v = SemVer {
                major,
                minor,
                patch,
                pre: Vec::new(),
                build: None,
            };
            let reparsed = SemVer::parse(&v.to_string()).expect("roundtrip");
            prop_assert_eq!(&reparsed, &v);
            for bump in [BumpLevel::Patch, BumpLevel::Minor, BumpLevel::Major] {
                let next = v.next_for_bump(bump).expect("next");
                prop_assert!(next > v);
                prop_assert!(bump_between(&v, &next).unwrap() >= bump);
            }
        }
    }
}
