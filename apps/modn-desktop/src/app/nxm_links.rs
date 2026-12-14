//! Clicked `nxm://` links (#247).
//!
//! A link carries a Nexus download key. The desktop keeps each link in Rust
//! and gives the webview only an opaque handle, so the key never reaches
//! JavaScript, the DOM or a theme.

use std::collections::BTreeMap;
use std::sync::Mutex;

/// The most links the desktop holds at once; a new link drops the oldest.
const MAX_LINKS: usize = 8;
const MAX_LINK_BYTES: usize = 2048;

/// The first launch argument that is an `nxm://` link, if any.
pub(crate) fn link_in<S: AsRef<str>>(args: &[S]) -> Option<&str> {
    args.iter().map(AsRef::as_ref).find(|arg| is_link(arg))
}

/// Whether `value` has the shape of an `nxm://` link. The CLI validates the
/// link itself when the desktop resolves or installs it.
pub(crate) fn is_link(value: &str) -> bool {
    value.len() <= MAX_LINK_BYTES
        && value
            .get(..6)
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("nxm://"))
        && !value
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
}

#[derive(Default)]
struct Inner {
    sequence: u64,
    links: BTreeMap<u64, String>,
    reviewed: BTreeMap<u64, String>,
    unseen: Vec<u64>,
}

/// The links the desktop received, by handle.
#[derive(Default)]
pub(crate) struct NxmLinks {
    inner: Mutex<Inner>,
}

impl NxmLinks {
    /// Hold `link` and return its handle, or `None` when it is not a link.
    pub(crate) fn receive(&self, link: &str) -> Option<String> {
        if !is_link(link) {
            return None;
        }
        let mut inner = self.inner.lock().ok()?;
        inner.sequence += 1;
        let id = inner.sequence;
        inner.links.insert(id, link.to_owned());
        inner.unseen.push(id);
        while inner.links.len() > MAX_LINKS {
            let oldest = *inner.links.keys().next()?;
            inner.links.remove(&oldest);
            inner.reviewed.remove(&oldest);
            inner.unseen.retain(|unseen| *unseen != oldest);
        }
        Some(handle(id))
    }

    /// The handles that the webview has not taken yet, oldest first.
    pub(crate) fn take_unseen(&self) -> Vec<String> {
        let Ok(mut inner) = self.inner.lock() else {
            return Vec::new();
        };
        std::mem::take(&mut inner.unseen)
            .into_iter()
            .map(handle)
            .collect()
    }

    /// The link behind `handle`.
    pub(crate) fn link(&self, handle: &str) -> Option<String> {
        let id = parse(handle)?;
        self.inner.lock().ok()?.links.get(&id).cloned()
    }

    /// The game domain, mod ID and file ID the link behind `handle` names.
    /// The key and expiry never leave the stored link.
    pub(crate) fn file(&self, handle: &str) -> Option<(String, u64, u64)> {
        file_parts(&self.link(handle)?)
    }

    /// Remember `identity` as the plan the review showed for `handle`.
    pub(crate) fn note_review(&self, handle: &str, identity: &str) {
        if let (Some(id), Ok(mut inner)) = (parse(handle), self.inner.lock())
            && inner.links.contains_key(&id)
        {
            inner.reviewed.insert(id, identity.to_owned());
        }
    }

    /// The review identity remembered for `handle`, if a plan was shown.
    pub(crate) fn reviewed_identity(&self, handle: &str) -> Option<String> {
        let id = parse(handle)?;
        self.inner.lock().ok()?.reviewed.get(&id).cloned()
    }

    /// Forget the link behind `handle`.
    pub(crate) fn remove(&self, handle: &str) {
        if let (Some(id), Ok(mut inner)) = (parse(handle), self.inner.lock()) {
            inner.links.remove(&id);
            inner.reviewed.remove(&id);
            inner.unseen.retain(|unseen| *unseen != id);
        }
    }
}

fn file_parts(link: &str) -> Option<(String, u64, u64)> {
    let rest = link.get(6..)?;
    let (domain, path) = rest.split_once('/')?;
    if domain.is_empty()
        || domain.contains(['@', ':', '?', '#'])
        || !domain
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return None;
    }
    let mut segments = path.split('/');
    if segments.next()? != "mods" {
        return None;
    }
    let mod_id: u64 = segments.next()?.parse().ok()?;
    if segments.next()? != "files" {
        return None;
    }
    let file_text = segments.next()?;
    let file_id: u64 = file_text.split('?').next()?.parse().ok()?;
    if mod_id == 0 || file_id == 0 || segments.next().is_some() {
        return None;
    }
    Some((domain.to_owned(), mod_id, file_id))
}

fn handle(id: u64) -> String {
    format!("nxm-{id}")
}

fn parse(handle: &str) -> Option<u64> {
    handle.strip_prefix("nxm-")?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str = "nxm://cyberpunk2077/mods/1/files/2?key=SECRET&expires=9";

    #[test]
    fn a_launch_argument_link_is_found_by_shape() {
        let args = [
            "--backend",
            "C:/modn.exe",
            "NXM://a/mods/1/files/2?key=k&expires=1",
        ];
        assert_eq!(link_in(&args), Some(args[2]));
        assert_eq!(link_in(&["https://example.com", "nxm:/x"]), None);
        assert!(!is_link("nxm://a b"));
        assert!(!is_link(&format!("nxm://{}", "a".repeat(MAX_LINK_BYTES))));
    }

    #[test]
    fn handles_hide_links_and_are_taken_once() {
        let links = NxmLinks::default();
        assert_eq!(links.receive("not a link"), None);
        let handle = links.receive(LINK).expect("handle");
        assert!(!handle.contains("SECRET"));
        assert_eq!(links.take_unseen(), std::slice::from_ref(&handle));
        assert!(links.take_unseen().is_empty());
        assert_eq!(links.link(&handle).as_deref(), Some(LINK));
        links.remove(&handle);
        assert_eq!(links.link(&handle), None);
        assert_eq!(links.link("nxm-x"), None);
    }

    #[test]
    fn file_parts_name_the_domain_and_ids_without_the_query() {
        let links = NxmLinks::default();
        let handle = links.receive(LINK).expect("handle");
        assert_eq!(
            links.file(&handle),
            Some(("cyberpunk2077".to_owned(), 1, 2))
        );
        let premium = links
            .receive("nxm://cyberpunk2077/mods/9/files/8")
            .expect("handle");
        assert_eq!(
            links.file(&premium),
            Some(("cyberpunk2077".to_owned(), 9, 8))
        );
        assert_eq!(links.file("nxm-404"), None);
        for bad in [
            "nxm://cyberpunk2077/mods/x/files/2?key=SECRET&expires=9",
            "nxm://cyberpunk2077/mods/1/files/0?key=SECRET&expires=9",
            "nxm:///mods/1/files/2?key=SECRET&expires=9",
            "nxm://user@cyberpunk2077/mods/1/files/2?key=SECRET&expires=9",
            "nxm://cyberpunk2077/mods/1/files/2/extra?key=SECRET&expires=9",
        ] {
            let handle = links.receive(bad).expect("handle");
            assert_eq!(links.file(&handle), None, "{bad}");
        }
    }

    #[test]
    fn a_reviewed_identity_is_remembered_until_the_link_is_forgotten() {
        let links = NxmLinks::default();
        let handle = links.receive(LINK).expect("handle");
        assert_eq!(links.reviewed_identity(&handle), None);
        links.note_review(&handle, "identity-1");
        assert_eq!(
            links.reviewed_identity(&handle).as_deref(),
            Some("identity-1")
        );
        links.note_review("nxm-404", "identity-2");
        assert_eq!(links.reviewed_identity("nxm-404"), None);
        links.remove(&handle);
        assert_eq!(links.reviewed_identity(&handle), None);
        links.note_review(&handle, "identity-3");
        assert_eq!(
            links.reviewed_identity(&handle),
            None,
            "a forgotten link remembers no review"
        );
    }

    #[test]
    fn the_oldest_link_is_dropped_past_the_limit() {
        let links = NxmLinks::default();
        let first = links.receive(LINK).expect("handle");
        for _ in 0..MAX_LINKS {
            links.receive(LINK).expect("handle");
        }
        assert_eq!(links.link(&first), None);
        assert_eq!(links.take_unseen().len(), MAX_LINKS);
    }
}
