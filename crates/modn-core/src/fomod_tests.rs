#[path = "fomod_tests/duplicates.rs"]
mod duplicates;

use super::*;
use crate::error::ErrorCode;
use std::io::Write;
use tempfile::TempDir;
use zip::write::SimpleFileOptions;

const CONFIG: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<config xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <moduleName>Demo</moduleName>
  <requiredInstallFiles>
    <file source="core\base.archive" destination="archive\pc\mod\base.archive"/>
  </requiredInstallFiles>
  <installSteps order="Explicit">
    <installStep name="Main">
      <optionalFileGroups order="Explicit">
        <group name="Size" type="SelectExactlyOne">
          <plugins order="Explicit">
            <plugin name="Small">
              <description/>
              <files><file source="size\small.archive" destination="archive\pc\mod\size.archive"/></files>
              <conditionFlags><flag name="size">small</flag></conditionFlags>
              <typeDescriptor><type name="Optional"/></typeDescriptor>
            </plugin>
            <plugin name="Large">
              <description/>
              <files><file source="size\large.archive" destination="archive\pc\mod\size.archive"/></files>
              <conditionFlags><flag name="size">large</flag></conditionFlags>
              <typeDescriptor><type name="Recommended"/></typeDescriptor>
            </plugin>
          </plugins>
        </group>
        <group name="Extras" type="SelectAny">
          <plugins order="Explicit">
            <plugin name="Red">
              <description/>
              <files><folder source="extras\red" destination="archive\pc\mod\red"/></files>
              <typeDescriptor><type name="Optional"/></typeDescriptor>
            </plugin>
            <plugin name="Blue">
              <description/>
              <files><file source="extras\blue.archive" destination="archive\pc\mod\blue.archive"/></files>
              <typeDescriptor><type name="Optional"/></typeDescriptor>
            </plugin>
            <plugin name="Broken">
              <description/>
              <typeDescriptor><type name="NotUsable"/></typeDescriptor>
            </plugin>
          </plugins>
        </group>
      </optionalFileGroups>
    </installStep>
    <installStep name="Large patches">
      <visible><flagDependency flag="size" value="large"/></visible>
      <optionalFileGroups>
        <group name="Patch" type="SelectAtMostOne">
          <plugins>
            <plugin name="Patch A">
              <description/>
              <files><file source="patch\a.archive" destination="archive\pc\mod\patch.archive"/></files>
              <typeDescriptor><type name="Optional"/></typeDescriptor>
            </plugin>
          </plugins>
        </group>
      </optionalFileGroups>
    </installStep>
  </installSteps>
  <conditionalFileInstalls>
    <patterns>
      <pattern>
        <dependencies operator="And"><flagDependency flag="size" value="small"/></dependencies>
        <files><file source="size\small.xl" destination="archive\pc\mod\small.xl"/></files>
      </pattern>
    </patterns>
  </conditionalFileInstalls>
</config>"#;

const ENTRIES: &[&str] = &[
    "Demo/core/base.archive",
    "Demo/size/small.archive",
    "Demo/size/large.archive",
    "Demo/size/small.xl",
    "Demo/extras/red/one.archive",
    "Demo/extras/red/deep/two.archive",
    "Demo/extras/blue.archive",
    "Demo/patch/a.archive",
];

struct Fixture {
    _dir: TempDir,
    inspection: Inspection,
}

fn fixture(config: &[u8], extra: &[(&str, &[u8])]) -> Fixture {
    let dir = tempfile::tempdir().expect("temp");
    let path = dir.path().join("demo.zip");
    let mut zip = zip::ZipWriter::new(File::create(&path).expect("archive"));
    zip.start_file("Demo/fomod/ModuleConfig.xml", SimpleFileOptions::default())
        .expect("config");
    zip.write_all(config).expect("config bytes");
    for name in ENTRIES {
        zip.start_file(*name, SimpleFileOptions::default())
            .expect("entry");
        zip.write_all(name.as_bytes()).expect("bytes");
    }
    for (name, bytes) in extra {
        zip.start_file(*name, SimpleFileOptions::default())
            .expect("entry");
        zip.write_all(bytes).expect("bytes");
    }
    zip.finish().expect("finish");
    let inspection = crate::archive::inspect(&path).expect("inspect");
    Fixture {
        _dir: dir,
        inspection,
    }
}

impl Fixture {
    fn resolve(&self, selections: &Selections) -> Result<Resolution> {
        let entry = locate(&self.inspection)
            .expect("one installer")
            .expect("installer");
        let bytes = read_config(&self.inspection.archive, &self.inspection, entry)?;
        resolve(&self.inspection, entry, &bytes, selections)
    }
}

fn pick(choices: &[(&str, &str, &[&str])]) -> Selections {
    let mut selections = Selections::default();
    for (step, group, plugins) in choices {
        selections
            .steps
            .entry((*step).to_owned())
            .or_default()
            .insert(
                (*group).to_owned(),
                plugins.iter().map(|name| (*name).to_owned()).collect(),
            );
    }
    selections
}

fn installed(resolution: &Resolution) -> Vec<(String, String)> {
    resolution
        .files
        .iter()
        .map(|file| (file.destination.clone(), file.source.clone()))
        .collect()
}

fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(destination, source)| ((*destination).to_owned(), (*source).to_owned()))
        .collect()
}

fn refusal(result: Result<Resolution>) -> (Option<ErrorCode>, String) {
    let error = result.expect_err("refused");
    (crate::error::code_of(&error), format!("{error:#}"))
}

#[test]
fn defaults_take_required_and_recommended_options_and_follow_flags() {
    let fixture = fixture(CONFIG.as_bytes(), &[]);
    let resolution = fixture.resolve(&Selections::default()).expect("resolve");
    assert_eq!(
        installed(&resolution),
        pairs(&[
            ("archive/pc/mod/base.archive", "Demo/core/base.archive"),
            ("archive/pc/mod/size.archive", "Demo/size/large.archive"),
        ])
    );
    let steps: Vec<_> = resolution
        .choices
        .iter()
        .map(|choice| {
            (
                choice.step.as_str(),
                choice.group.as_str(),
                choice.plugins.clone(),
            )
        })
        .collect();
    assert_eq!(
        steps,
        [
            ("Main", "Size", vec!["Large".to_owned()]),
            ("Main", "Extras", Vec::new()),
            ("Large patches", "Patch", Vec::new()),
        ]
    );
    assert_eq!(
        fixture.resolve(&Selections::default()).expect("again"),
        resolution,
        "the same input resolves the same way"
    );
}

#[test]
fn explicit_multi_option_groups_folders_and_conditional_installs() {
    let fixture = fixture(CONFIG.as_bytes(), &[]);
    let resolution = fixture
        .resolve(&pick(&[
            ("Main", "Size", &["Small"]),
            ("Main", "Extras", &["Blue", "Red"]),
        ]))
        .expect("resolve");
    assert_eq!(
        installed(&resolution),
        pairs(&[
            ("archive/pc/mod/base.archive", "Demo/core/base.archive"),
            ("archive/pc/mod/blue.archive", "Demo/extras/blue.archive"),
            (
                "archive/pc/mod/red/deep/two.archive",
                "Demo/extras/red/deep/two.archive"
            ),
            (
                "archive/pc/mod/red/one.archive",
                "Demo/extras/red/one.archive"
            ),
            ("archive/pc/mod/size.archive", "Demo/size/small.archive"),
            ("archive/pc/mod/small.xl", "Demo/size/small.xl"),
        ])
    );
    assert_eq!(
        resolution.choices.len(),
        2,
        "the large-only step is hidden after choosing Small"
    );
    assert_eq!(resolution.choices[1].plugins, ["Red", "Blue"]);
}

#[test]
fn a_visible_step_accepts_a_choice() {
    let fixture = fixture(CONFIG.as_bytes(), &[]);
    let resolution = fixture
        .resolve(&pick(&[("Large patches", "Patch", &["Patch A"])]))
        .expect("resolve");
    assert!(installed(&resolution).contains(&(
        "archive/pc/mod/patch.archive".to_owned(),
        "Demo/patch/a.archive".to_owned()
    )));
}

#[test]
fn invalid_or_conflicting_selections_are_refused() {
    let fixture = fixture(CONFIG.as_bytes(), &[]);
    let cases: &[(Selections, &str)] = &[
        (
            pick(&[("Main", "Size", &["Small", "Large"])]),
            "needs exactly one option, but 2 are selected",
        ),
        (pick(&[("Main", "Size", &[])]), "needs exactly one option"),
        (
            pick(&[("Main", "Size", &["Huge"])]),
            "has no option \"Huge\"",
        ),
        (pick(&[("Main", "Extras", &["Broken"])]), "is not usable"),
        (
            pick(&[("Main", "Extras", &["Red", "Red"])]),
            "selected twice",
        ),
        (
            pick(&[("Main", "Colour", &["Red"])]),
            "no visible group \"Colour\"",
        ),
        (pick(&[("Later", "Size", &["Red"])]), "no visible group"),
        (
            pick(&[
                ("Main", "Size", &["Small"]),
                ("Large patches", "Patch", &["Patch A"]),
            ]),
            "hidden by earlier choices",
        ),
    ];
    for (selections, expected) in cases {
        let (code, message) = refusal(fixture.resolve(selections));
        assert_eq!(code, Some(ErrorCode::InvalidArguments), "{message}");
        assert!(message.contains(expected), "{message} lacks {expected}");
    }
}

#[test]
fn an_omitted_required_option_is_refused() {
    let config = CONFIG.replace(
        r#"<plugin name="Blue">
              <description/>
              <files><file source="extras\blue.archive" destination="archive\pc\mod\blue.archive"/></files>
              <typeDescriptor><type name="Optional"/></typeDescriptor>"#,
        r#"<plugin name="Blue">
              <description/>
              <files><file source="extras\blue.archive" destination="archive\pc\mod\blue.archive"/></files>
              <typeDescriptor><type name="Required"/></typeDescriptor>"#,
    );
    let fixture = fixture(config.as_bytes(), &[]);
    let (_, message) = refusal(fixture.resolve(&pick(&[("Main", "Extras", &["Red"])])));
    assert!(
        message.contains("\"Blue\" in step \"Main\" is required"),
        "{message}"
    );
    let defaults = fixture.resolve(&Selections::default()).expect("defaults");
    assert_eq!(defaults.choices[1].plugins, ["Blue"]);
}

#[test]
fn unsupported_conditions_and_unsafe_paths_are_refused() {
    let file_dependency = CONFIG.replace(
        r#"<flagDependency flag="size" value="large"/>"#,
        r#"<fileDependency file="Other.esp" state="Active"/>"#,
    );
    let (code, message) =
        refusal(fixture(file_dependency.as_bytes(), &[]).resolve(&Selections::default()));
    assert_eq!(code, Some(ErrorCode::InvalidArguments));
    assert!(
        message.contains("unsupported condition: fileDependency"),
        "{message}"
    );

    let escape = CONFIG.replace(
        r#"destination="archive\pc\mod\base.archive""#,
        r#"destination="..\outside.archive""#,
    );
    let (code, message) = refusal(fixture(escape.as_bytes(), &[]).resolve(&Selections::default()));
    assert_eq!(code, Some(ErrorCode::ArchiveInvalid));
    assert!(message.contains("leaves the archive"), "{message}");

    let missing = CONFIG.replace(
        r#"source="core\base.archive""#,
        r#"source="core\gone.archive""#,
    );
    let (_, message) = refusal(fixture(missing.as_bytes(), &[]).resolve(&Selections::default()));
    assert!(message.contains("missing from the archive"), "{message}");

    let doctype = CONFIG.replace(
        r#"<config xmlns"#,
        "<!DOCTYPE config [<!ENTITY a \"b\">]>\n<config xmlns",
    );
    let (code, message) = refusal(fixture(doctype.as_bytes(), &[]).resolve(&Selections::default()));
    assert_eq!(code, Some(ErrorCode::ArchiveInvalid));
    assert!(message.contains("document type"), "{message}");
}

#[test]
fn priority_decides_a_shared_destination_and_a_shared_source_is_refused() {
    let override_config = CONFIG.replace(
        "</requiredInstallFiles>",
        r#"<file source="patch\a.archive" destination="archive\pc\mod\base.archive" priority="5"/>
  </requiredInstallFiles>"#,
    );
    let resolution = fixture(override_config.as_bytes(), &[])
        .resolve(&Selections::default())
        .expect("resolve");
    assert!(installed(&resolution).contains(&(
        "archive/pc/mod/base.archive".to_owned(),
        "Demo/patch/a.archive".to_owned()
    )));

    let twice = CONFIG.replace(
        "</requiredInstallFiles>",
        r#"<file source="core\base.archive" destination="archive\pc\mod\copy.archive"/>
  </requiredInstallFiles>"#,
    );
    let (_, message) = refusal(fixture(twice.as_bytes(), &[]).resolve(&Selections::default()));
    assert!(
        message.contains("installs each archive file once"),
        "{message}"
    );
}

#[test]
fn a_utf16_installer_with_a_byte_order_mark_parses() {
    let text = CONFIG.replace("encoding=\"utf-8\"", "encoding=\"utf-16\"");
    let mut bytes = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        bytes.extend(unit.to_le_bytes());
    }
    let resolution = fixture(&bytes, &[])
        .resolve(&Selections::default())
        .expect("resolve");
    assert_eq!(resolution.files.len(), 2);
}

#[test]
fn two_installers_in_one_archive_are_refused() {
    let fixture = fixture(
        CONFIG.as_bytes(),
        &[("Other/fomod/ModuleConfig.xml", CONFIG.as_bytes())],
    );
    let error = locate(&fixture.inspection).expect_err("two installers");
    assert!(error.to_string().contains("more than one FOMOD installer"));
}

#[test]
fn selections_reject_unknown_fields() {
    let parsed: std::result::Result<Selections, _> =
        serde_json::from_str(r#"{"steps": {}, "auto": true}"#);
    assert!(parsed.is_err());
    let parsed: Selections =
        serde_json::from_str(r#"{"steps": {"Main": {"Size": ["Small"]}}}"#).expect("parse");
    assert_eq!(parsed, pick(&[("Main", "Size", &["Small"])]));
}

#[test]
fn the_schema_lists_steps_rules_types_conditions_and_defaults() {
    let fixture = fixture(CONFIG.as_bytes(), &[]);
    let schema = installer_schema(&fixture.inspection.archive).expect("schema");
    assert_eq!(schema.installer, "Demo/fomod/ModuleConfig.xml");
    let value = serde_json::to_value(&schema).expect("JSON");
    assert_eq!(value["steps"][0]["groups"][0]["rule"], "exactly_one");
    assert_eq!(value["steps"][0]["groups"][1]["rule"], "any");
    let large = &value["steps"][0]["groups"][0]["options"][1];
    assert_eq!(large["name"], "Large");
    assert_eq!(large["default_type"], "recommended");
    assert_eq!(
        large["flags"],
        serde_json::json!([{"name":"size","value":"large"}])
    );
    assert_eq!(large["files"], 1);
    assert_eq!(
        value["steps"][0]["groups"][1]["options"][2]["default_type"],
        "not_usable"
    );
    assert_eq!(
        value["steps"][1]["visible"],
        serde_json::json!({"all":[{"flag":{"name":"size","value":"large"}}]})
    );
    assert!(value["steps"][0]["visible"].is_null());
    let defaults = schema.defaults.expect("valid defaults");
    assert_eq!(defaults[0].plugins, ["Large"]);
    assert!(schema.defaults_error.is_none());
}

#[test]
fn the_schema_reports_unsupported_conditions_instead_of_failing() {
    let config = CONFIG.replace(
        r#"<visible><flagDependency flag="size" value="large"/></visible>"#,
        r#"<visible><fileDependency file="x.esp" state="Active"/></visible>"#,
    );
    let fixture = fixture(config.as_bytes(), &[]);
    let schema = installer_schema(&fixture.inspection.archive).expect("schema");
    let value = serde_json::to_value(&schema).expect("JSON");
    assert_eq!(
        value["steps"][1]["visible"]["all"][0]["unsupported"],
        "fileDependency"
    );
    assert!(schema.defaults.is_none());
    assert!(schema.defaults_error.is_some());
    let none = fixture.inspection.archive.with_file_name("plain.zip");
    let mut zip = zip::ZipWriter::new(File::create(&none).expect("archive"));
    zip.start_file("a.archive", SimpleFileOptions::default())
        .expect("entry");
    zip.finish().expect("finish");
    let error = installer_schema(&none).expect_err("no installer");
    assert_eq!(
        crate::error::code_of(&error),
        Some(ErrorCode::InvalidArguments)
    );
}
