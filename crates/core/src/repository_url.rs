//! A GitHub page address is local metadata, never a fetch or Git instruction.

/// Canonicalize a GitHub repository URL copied from the page or HTTPS clone box.
/// The returned page has exactly two unencoded path segments and no userinfo,
/// port, query, fragment, control characters or Git transport suffix.
pub fn github_repo_url(input: &str) -> Option<&str> {
    if input.chars().any(char::is_control) {
        return None;
    }
    let trimmed = input.trim_matches(' ');
    let page = trimmed.strip_suffix('/').unwrap_or(trimmed);
    let page = page.strip_suffix(".git").unwrap_or(page);
    let (owner, repo) = page.strip_prefix("https://github.com/")?.split_once('/')?;
    if owner.is_empty()
        || owner.len() > 39
        || owner.starts_with('-')
        || owner.ends_with('-')
        || !owner
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || repo.is_empty()
        || repo.len() > 100
        || matches!(repo, "." | "..")
        || !repo
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return None;
    }
    let lower = owner.to_ascii_lowercase();
    let reserved = [
        "about",
        "account",
        "apps",
        "codespaces",
        "collections",
        "contact",
        "copilot",
        "dashboard",
        "enterprise",
        "events",
        "explore",
        "features",
        "gists",
        "issues",
        "join",
        "login",
        "logout",
        "marketplace",
        "new",
        "notifications",
        "organizations",
        "orgs",
        "pricing",
        "pulls",
        "resources",
        "search",
        "security",
        "sessions",
        "settings",
        "signup",
        "site",
        "sponsors",
        "topics",
        "trending",
        "users",
    ];
    (!reserved.contains(&lower.as_str())).then_some(page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_repository_page_addresses() {
        let expected = "https://github.com/fictitious-example/sample_repo.v1";
        for value in [
            expected.into(),
            format!(" {expected}/ "),
            format!("{expected}.git"),
        ] {
            assert_eq!(github_repo_url(&value), Some(expected));
        }
        for candidate in [
            "http://github.com/test/repo",
            "git@github.com:test/repo.git",
            "https://github.com.evil.test/test/repo",
            "https://github.com@evil.test/test/repo",
            "https://token@github.com/test/repo",
            "https://github.com:443/test/repo",
            "https://github.com/test/repo?token=secret",
            "https://github.com/test/repo#x",
            "https://github.com/test/repo/issues",
            "https://github.com/test",
            "https://github.com/test/%2e%2e",
            "https://github.com/test/..",
            "https://github.com/test/.",
            "https://github.com/test/.git",
            "https://github.com/test/repo\\windows",
            "https://github.com//repo",
            "https://github.com/Settings/profile",
            "https://github.com/login/device",
            "https://github.com/user\n/repo",
        ] {
            assert_eq!(github_repo_url(candidate), None, "{candidate:?}");
        }
    }
}
