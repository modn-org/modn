use super::tests::fake::{Answer, FakeTransport};
use super::{
    Listing, Provider, ProviderClient, ProviderPackage, ProviderPackageVersion, SearchPage,
    SearchQuery,
};
use crate::error::{code_of, ErrorCode};
use crate::game_modules::valid_provider_community;
use crate::progress::OperationControl;

pub(super) struct Contract<'a> {
    pub(super) provider: &'a dyn Provider,
    pub(super) network: &'a dyn Fn() -> FakeTransport,
    pub(super) query: SearchQuery,
    pub(super) package: ProviderPackage,
    pub(super) version: ProviderPackageVersion,
}

impl Contract<'_> {
    pub(super) fn check(&self) {
        self.names_are_stable();
        self.answers_agree_with_their_urls();
        self.broken_answers_are_refused();
    }

    fn names_are_stable(&self) {
        assert!(valid_provider_community(self.provider.id()));
        assert!(!self.provider.name().is_empty());
        assert!(!self.provider.hosts().is_empty());
        for host in self.provider.hosts() {
            assert!(
                host.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".-".contains(&b)),
                "{host}"
            );
        }
        assert_eq!(self.provider.package_of_url("https://example.com/"), None);
    }

    fn answers_agree_with_their_urls(&self) {
        let network = (self.network)();
        self.with_client(&network, |client| {
            let listing: Listing<SearchPage> = client.search(&self.query).expect("search");
            assert!(!listing.value.entries.is_empty(), "the search is empty");
            assert_eq!(listing.stale, None);
            for entry in &listing.value.entries {
                assert_eq!(
                    self.provider.package_of_url(&entry.page_url).as_ref(),
                    Some(&entry.package)
                );
            }
            let community = &self.query.community;
            let categories = client.categories(community).expect("categories");
            assert!(!categories.value.is_empty(), "no categories");
            let page = client.package(community, &self.package).expect("package");
            assert!(
                page.value
                    .versions
                    .iter()
                    .any(|version| version.version == self.version),
                "the page does not list {}",
                self.version
            );
            let release = client
                .release(community, &self.package, &self.version)
                .expect("release");
            assert_eq!(
                self.provider.package_of_url(&release.download_url).as_ref(),
                Some(&self.package)
            );
        });
        assert!(!network.calls().is_empty());
    }

    fn broken_answers_are_refused(&self) {
        for bytes in [&b""[..], b"not json", b"{}", b"[]", b"null", b"\xff\xfe"] {
            let network = FakeTransport::always(Answer::Body(bytes.to_vec()));
            self.with_client(&network, |client| {
                let community = &self.query.community;
                for error in [
                    client.search(&self.query).err(),
                    client.categories(community).err(),
                    client.package(community, &self.package).err(),
                    client
                        .release(community, &self.package, &self.version)
                        .err(),
                ] {
                    let error = error.unwrap_or_else(|| panic!("{bytes:?} was accepted"));
                    assert_eq!(
                        code_of(&error),
                        Some(ErrorCode::ProviderAnswerInvalid),
                        "{bytes:?}: {error:#}"
                    );
                }
            });
        }
    }

    fn with_client(&self, network: &FakeTransport, run: impl FnOnce(&ProviderClient<'_>)) {
        let cache = tempfile::tempdir().expect("cache");
        let control = OperationControl::default();
        run(&ProviderClient::new(
            self.provider,
            network,
            &control,
            cache.path(),
        ));
    }
}
