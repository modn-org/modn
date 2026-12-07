use super::super::Selections;
use super::{fixture, pick, refusal, CONFIG};
use crate::error::ErrorCode;

fn duplicate_step_config() -> String {
    CONFIG.replace(
        "</installSteps>",
        r#"<installStep name="Main">
      <optionalFileGroups>
        <group name="Extra" type="SelectAny">
          <plugins>
            <plugin name="More">
              <description/>
              <files><file source="extras\blue.archive" destination="archive\pc\mod\more.archive"/></files>
              <typeDescriptor><type name="Optional"/></typeDescriptor>
            </plugin>
          </plugins>
        </group>
      </optionalFileGroups>
    </installStep>
  </installSteps>"#,
    )
}

fn duplicate_group_config() -> String {
    CONFIG.replace(
        r#"      </optionalFileGroups>
    </installStep>
    <installStep name="Large patches">"#,
        r#"        <group name="Extras" type="SelectAny">
          <plugins>
            <plugin name="Green">
              <description/>
              <files><file source="extras\blue.archive" destination="archive\pc\mod\green.archive"/></files>
              <typeDescriptor><type name="Optional"/></typeDescriptor>
            </plugin>
          </plugins>
        </group>
      </optionalFileGroups>
    </installStep>
    <installStep name="Large patches">"#,
    )
}

#[test]
fn a_duplicate_step_name_is_refused_for_defaults_and_explicit_selections() {
    let fixture = fixture(duplicate_step_config().as_bytes(), &[]);
    let explicit = pick(&[("Main", "Size", &["Small"])]);
    for selections in [Selections::default(), explicit] {
        let (code, message) = refusal(fixture.resolve(&selections));
        assert_eq!(code, Some(ErrorCode::InvalidArguments), "{message}");
        assert!(
            message.contains(r#"more than one step named "Main""#),
            "{message}"
        );
    }
}

#[test]
fn a_duplicate_group_name_in_a_step_is_refused_for_defaults_and_explicit_selections() {
    let fixture = fixture(duplicate_group_config().as_bytes(), &[]);
    let explicit = pick(&[("Main", "Extras", &["Red"])]);
    for selections in [Selections::default(), explicit] {
        let (code, message) = refusal(fixture.resolve(&selections));
        assert_eq!(code, Some(ErrorCode::InvalidArguments), "{message}");
        assert!(
            message.contains(r#"more than one group named "Extras""#),
            "{message}"
        );
    }
}

#[test]
fn an_unset_flag_matches_only_an_empty_value() {
    let unset = CONFIG.replace(
        r#"<visible><flagDependency flag="size" value="large"/></visible>"#,
        r#"<visible><flagDependency flag="missing" value=""/></visible>"#,
    );
    let resolution = fixture(unset.as_bytes(), &[])
        .resolve(&Selections::default())
        .expect("resolve");
    assert_eq!(
        resolution.choices.last().map(|choice| choice.step.as_str()),
        Some("Large patches")
    );

    let mismatch = CONFIG.replace(
        r#"<visible><flagDependency flag="size" value="large"/></visible>"#,
        r#"<visible><flagDependency flag="missing" value="set"/></visible>"#,
    );
    let resolution = fixture(mismatch.as_bytes(), &[])
        .resolve(&Selections::default())
        .expect("resolve");
    assert_eq!(
        resolution.choices.len(),
        2,
        "a non-empty value does not match an unset flag"
    );
}
