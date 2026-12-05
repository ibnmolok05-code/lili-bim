//! Version comparison for dotted numeric versions ("0.2.10" > "0.2.9").
//! Pre-release tags ("0.3.0-beta.1") sort before the matching release.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub nums: Vec<u64>,
    pub pre: Option<String>,
}

impl Version {
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.trim().trim_start_matches('v');
        if s.is_empty() {
            return None;
        }
        let (core, pre) = match s.split_once('-') {
            Some((c, p)) => (c, Some(p.to_string())),
            None => (s, None),
        };
        let mut nums = Vec::new();
        for part in core.split('.') {
            let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.is_empty() {
                return None;
            }
            nums.push(digits.parse().ok()?);
        }
        while nums.len() < 3 {
            nums.push(0);
        }
        Some(Version { nums, pre })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let n = self.nums.len().max(other.nums.len());
        for i in 0..n {
            let a = self.nums.get(i).copied().unwrap_or(0);
            let b = other.nums.get(i).copied().unwrap_or(0);
            match a.cmp(&b) {
                std::cmp::Ordering::Equal => {}
                ord => return ord,
            }
        }
        match (&self.pre, &other.pre) {
            (None, None) => std::cmp::Ordering::Equal,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (Some(_), None) => std::cmp::Ordering::Less,
            (Some(a), Some(b)) => a.cmp(b),
        }
    }
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (Version::parse(candidate), Version::parse(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// Coverage check for a key's `entVer` ("0.2" covers up to 0.2.x).
pub fn covered_by_ent_ver(app_version: &str, ent_ver: &str) -> bool {
    let app = match Version::parse(app_version) {
        Some(v) => v,
        None => return false,
    };
    let ent = match Version::parse(ent_ver) {
        Some(v) => v,
        None => return false,
    };
    let app_minor = (app.nums[0], app.nums[1]);
    let ent_minor = (ent.nums[0], ent.nums[1]);
    app_minor <= ent_minor
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_numerically() {
        assert!(is_newer("0.2.10", "0.2.9"));
        assert!(is_newer("0.3.0", "0.2.99"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
    }

    #[test]
    fn prerelease_sorts_first() {
        assert!(is_newer("0.3.0", "0.3.0-beta.1"));
    }

    #[test]
    fn ent_ver_covers_minor() {
        assert!(covered_by_ent_ver("0.2.7", "0.2"));
        assert!(covered_by_ent_ver("0.2.0", "0.2"));
        assert!(!covered_by_ent_ver("0.3.0", "0.2"));
        assert!(covered_by_ent_ver("0.3.0", "0.3"));
    }
}
