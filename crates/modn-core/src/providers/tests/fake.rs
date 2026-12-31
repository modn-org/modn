use crate::acquisition::{FetchError, SourceBody, SourcePolicy};
use crate::providers::{
    invalid_answer, PackagePage, Provider, ProviderCategory, ProviderDependency, ProviderEntry,
    ProviderPackage, ProviderPackageVersion, ProviderReads, ProviderRelease, ProviderResponse,
    ProviderTransport, ProviderVersion, SearchPage, SearchQuery,
};
use anyhow::Result;
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{self, Cursor, Read};

pub(crate) const SEARCH: &str = "https://fake.example/api/valheim?q=&page=1";
pub(crate) const CATEGORIES: &str = "https://fake.example/api/valheim/categories";
pub(crate) const PACKAGE: &str = "https://fake.example/api/valheim/team/tool";
pub(crate) const RELEASE: &str = "https://fake.example/api/valheim/team/tool/1.2.0";
pub(crate) const IMAGE: &str = "https://cdn.fake.example/icons/tool.png";

#[derive(Clone)]
pub(crate) enum Answer {
    Body(Vec<u8>),
    Endless,
    Broken,
    Redirect(&'static str),
    Fails(FetchError),
}

#[derive(Default)]
pub(crate) struct FakeTransport {
    answers: RefCell<BTreeMap<String, Answer>>,
    otherwise: Option<Answer>,
    calls: RefCell<Vec<String>>,
}

impl FakeTransport {
    pub(crate) fn new(answers: &[(&str, Answer)]) -> Self {
        let network = Self::default();
        for (url, answer) in answers {
            network.set(url, answer.clone());
        }
        network
    }

    pub(crate) fn always(answer: Answer) -> Self {
        Self {
            otherwise: Some(answer),
            ..Self::default()
        }
    }

    pub(crate) fn set(&self, url: &str, answer: Answer) {
        self.answers.borrow_mut().insert(url.to_owned(), answer);
    }

    pub(crate) fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

struct BrokenBody;

impl Read for BrokenBody {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("connection reset"))
    }
}

impl ProviderTransport for FakeTransport {
    fn get(&self, url: &str, _: &SourcePolicy) -> Result<ProviderResponse, FetchError> {
        self.calls.borrow_mut().push(url.to_owned());
        let answer = self
            .answers
            .borrow()
            .get(url)
            .cloned()
            .or_else(|| self.otherwise.clone())
            .unwrap_or(Answer::Fails(FetchError::Http(404)));
        let body: Box<dyn Read> = match answer {
            Answer::Body(bytes) => Box::new(Cursor::new(bytes)),
            Answer::Endless => Box::new(io::repeat(b' ')),
            Answer::Broken => Box::new(BrokenBody),
            Answer::Redirect(location) => {
                return Ok(ProviderResponse::Redirect(location.to_owned()))
            }
            Answer::Fails(error) => return Err(error),
        };
        Ok(ProviderResponse::Body(SourceBody::new(body, None)))
    }
}

pub(crate) struct Fake;

#[derive(Deserialize)]
struct Item {
    package: String,
    name: String,
    version: String,
    #[serde(default)]
    page: Option<String>,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    updated: Option<String>,
    #[serde(default)]
    download: Option<String>,
    #[serde(default)]
    deprecated: bool,
    #[serde(default)]
    adult: bool,
    #[serde(default)]
    needs: Vec<(String, String)>,
}

#[derive(Deserialize)]
struct Categories {
    categories: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Results {
    items: Vec<Item>,
}

fn parse<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|error| invalid_answer("Fake", &error.to_string()))
}

fn broken(error: anyhow::Error) -> anyhow::Error {
    invalid_answer("Fake", &error.to_string())
}

impl Item {
    fn entry(self) -> Result<ProviderEntry> {
        let package = ProviderPackage::new(&self.package).map_err(broken)?;
        let version = ProviderPackageVersion::new(&self.version).map_err(broken)?;
        let page = self
            .page
            .unwrap_or_else(|| format!("https://fake.example/p/{package}"));
        let mut entry = ProviderEntry::new(package, self.name, "Team".into(), page);
        entry.version = Some(version);
        entry.deprecated = self.deprecated;
        entry.adult = self.adult;
        entry.summary = self.summary;
        entry.image_url = self.icon;
        entry.updated_on = self.updated;
        Ok(entry)
    }
}

impl Provider for Fake {
    fn id(&self) -> &'static str {
        "fake"
    }

    fn name(&self) -> &'static str {
        "Fake"
    }

    fn hosts(&self) -> &'static [&'static str] {
        &["fake.example", "cdn.fake.example"]
    }

    fn search(&self, reads: &ProviderReads<'_>, query: &SearchQuery) -> Result<SearchPage> {
        let url = format!(
            "https://fake.example/api/{}?q={}&page={}",
            query.community, query.text, query.page
        );
        let results: Results = parse(&reads.get(&url)?)?;
        let entries: Result<Vec<_>> = results.items.into_iter().map(Item::entry).collect();
        Ok(SearchPage::new(entries?, false, None))
    }

    fn categories(
        &self,
        reads: &ProviderReads<'_>,
        community: &str,
    ) -> Result<Vec<ProviderCategory>> {
        let url = format!("https://fake.example/api/{community}/categories");
        let answer: Categories = parse(&reads.get(&url)?)?;
        Ok(answer
            .categories
            .into_iter()
            .map(|(id, name)| ProviderCategory::new(id, name))
            .collect())
    }

    fn package(
        &self,
        reads: &ProviderReads<'_>,
        community: &str,
        package: &ProviderPackage,
    ) -> Result<PackagePage> {
        let url = format!("https://fake.example/api/{community}/{package}");
        let entry = parse::<Item>(&reads.get(&url)?)?.entry()?;
        let versions = entry
            .version
            .clone()
            .map(|version| ProviderVersion::new(version, None, None))
            .into_iter()
            .collect();
        Ok(PackagePage::new(entry, None, versions))
    }

    fn release(
        &self,
        reads: &ProviderReads<'_>,
        community: &str,
        package: &ProviderPackage,
        version: &ProviderPackageVersion,
    ) -> Result<ProviderRelease> {
        let url = format!("https://fake.example/api/{community}/{package}/{version}");
        let item: Item = parse(&reads.get(&url)?)?;
        let needs: Result<Vec<_>> = item
            .needs
            .iter()
            .map(|(package, version)| {
                Ok(ProviderDependency::new(
                    ProviderPackage::new(package)?,
                    ProviderPackageVersion::new(version)?,
                ))
            })
            .collect();
        let download = item
            .download
            .unwrap_or_else(|| format!("https://cdn.fake.example/p/{package}/{version}.zip"));
        Ok(ProviderRelease::new(
            ProviderPackage::new(&item.package).map_err(broken)?,
            ProviderPackageVersion::new(&item.version).map_err(broken)?,
            download,
            None,
            needs.map_err(broken)?,
        ))
    }

    fn package_of_url(&self, url: &str) -> Option<ProviderPackage> {
        let path = url
            .strip_prefix("https://fake.example/p/")
            .or_else(|| url.strip_prefix("https://cdn.fake.example/p/"))?;
        let mut parts = path.split('/');
        ProviderPackage::new(&format!("{}/{}", parts.next()?, parts.next()?)).ok()
    }
}
