//! `MAJOR.MINOR.PATCH` versions, as in the `Cargo.toml` and the release tags (`vX.Y.Z`).

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl Version {
    /// Parses `1.2.3` or `v1.2.3`. Anything else (pre-releases included) is `None`.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        let s = s.strip_prefix('v').unwrap_or(s);
        let mut parts = s.split('.');
        let mut next = || parts.next()?.parse::<u32>().ok();
        let v = Self {
            major: next()?,
            minor: next()?,
            patch: next()?,
        };
        parts.next().is_none().then_some(v)
    }

    /// The version of this build (the workspace version).
    ///
    /// # Panics
    /// Never: the workspace version is checked by a test.
    pub fn current() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).expect("workspace version is MAJOR.MINOR.PATCH")
    }

    /// The release tag for this version.
    pub fn tag(self) -> String {
        format!("v{self}")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    #[test]
    fn parses_with_and_without_prefix() {
        assert_eq!(v("v1.2.3"), v("1.2.3"));
        assert_eq!(v("0.10.0").to_string(), "0.10.0");
        assert_eq!(v("0.2.0").tag(), "v0.2.0");
    }

    #[test]
    fn rejects_other_shapes() {
        for bad in ["", "v1", "1.2", "1.2.3.4", "1.2.3-beta", "x.y.z", "v-1.0.0"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn orders_numerically() {
        assert!(v("0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        assert!(v("0.1.1") > v("0.1.0"));
    }

    #[test]
    fn current_matches_cargo() {
        assert_eq!(Version::current().to_string(), env!("CARGO_PKG_VERSION"));
    }
}
