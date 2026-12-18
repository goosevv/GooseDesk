use url::Url;

pub(crate) const RELEASES: &str = "https://github.com/goosevv/GooseDesk/releases/latest";

pub(crate) fn is_release(url: &Url) -> bool {
    url.as_str() == RELEASES
}

pub(crate) fn local_url(url: &Url, app: &Url) -> bool {
    url.scheme() == "http"
        && url.host_str() == Some("127.0.0.1")
        && url.port() == app.port()
        && url.username().is_empty()
        && url.password().is_none()
}

pub(crate) fn nav(url: &Url, app: &Url) -> bool {
    local_url(url, app) && url.path() == "/" && url.query().is_none()
}

pub(crate) fn download(url: &Url, app: &Url) -> bool {
    if url.scheme() != "blob" {
        return false;
    }
    Url::parse(url.path()).is_ok_and(|parent| local_url(&parent, app))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permits_only_the_app_root_on_its_own_loopback_origin() {
        let app = Url::parse("http://127.0.0.1:4319/").unwrap();
        assert!(nav(&app, &app));
        for value in [
            "http://127.0.0.1:4318/",
            "http://localhost:4319/",
            "http://127.0.0.1.example.com:4319/",
            "http://127.0.0.1:4319/api/workspace",
            "http://user@127.0.0.1:4319/",
            "http://127.0.0.1:4319/?hello",
            "https://github.com/goosevv/GooseDesk/releases/latest",
            "file:///C:/Windows",
        ] {
            assert!(!nav(&Url::parse(value).unwrap(), &app), "{value}");
        }
    }

    #[test]
    fn opens_one_exact_release_and_only_downloads_own_blobs() {
        let app = Url::parse("http://127.0.0.1:4319/").unwrap();
        assert!(is_release(&Url::parse(RELEASES).unwrap()));
        for value in [
            "https://github.com/goosevv/GooseDesk/releases/latest?x=1",
            "https://github.com/goosevv/GooseDesk/releases/latest/",
            "https://github.com/goosevv/GooseDesk-downloads/releases/latest",
            "https://github.com.evil.test/goosevv/GooseDesk/releases/latest",
        ] {
            assert!(!is_release(&Url::parse(value).unwrap()));
        }
        assert!(download(
            &Url::parse("blob:http://127.0.0.1:4319/abcd").unwrap(),
            &app
        ));
        assert!(!download(
            &Url::parse("blob:https://example.com/abcd").unwrap(),
            &app
        ));
        assert!(!download(
            &Url::parse("http://127.0.0.1:4319/abcd").unwrap(),
            &app
        ));
    }
}
