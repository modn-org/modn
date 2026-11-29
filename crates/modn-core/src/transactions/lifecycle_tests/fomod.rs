use super::Fixture;
use crate::fomod::Selections;
use crate::planning::{preview_fomod_install, PlanStatus};
use std::fs;

const CONFIG: &str = r#"<config>
  <installSteps order="Explicit">
    <installStep name="Main">
      <optionalFileGroups order="Explicit">
        <group name="Size" type="SelectExactlyOne">
          <plugins order="Explicit">
            <plugin name="Small">
              <description/>
              <files><file source="opt\small.archive" destination="archive\pc\mod\size.archive"/></files>
              <typeDescriptor><type name="Optional"/></typeDescriptor>
            </plugin>
            <plugin name="Large">
              <description/>
              <files><file source="opt\large.archive" destination="archive\pc\mod\size.archive"/></files>
              <typeDescriptor><type name="Recommended"/></typeDescriptor>
            </plugin>
          </plugins>
        </group>
      </optionalFileGroups>
    </installStep>
  </installSteps>
</config>"#;

const SIZE: &str = "archive/pc/mod/size.archive";

fn selections(option: &str) -> Selections {
    serde_json::from_value(serde_json::json!({ "steps": { "Main": { "Size": [option] } } }))
        .expect("selections")
}

#[test]
fn a_resolved_fomod_installs_uninstalls_and_rolls_back_through_the_transaction_engine() {
    crate::test_support::seeded_roots(|roots| {
        let mut fixture = Fixture::new(roots);
        let archive = fixture.archive(
            "fomod.zip",
            &[
                ("fomod/ModuleConfig.xml", CONFIG.as_bytes()),
                ("opt/small.archive", b"small"),
                ("opt/large.archive", b"large bytes"),
            ],
        );
        let preview = preview_fomod_install(
            Some(&fixture.store),
            &fixture.roots,
            "cyberpunk-2077",
            &fixture.game,
            &archive,
            &selections("Small"),
            None,
        )
        .expect("preview");
        assert_eq!(
            preview.plan.status,
            PlanStatus::Reviewable,
            "{:?}",
            preview.plan.blockers
        );
        let operations: Vec<_> = preview
            .plan
            .operations
            .iter()
            .map(|operation| (operation.source.as_str(), operation.destination.as_str()))
            .collect();
        assert_eq!(operations, [("opt/small.archive", SIZE)]);

        let error = fixture
            .store
            .install_operations_inner(&fixture.game, &archive, &preview.plan, Some(1))
            .expect_err("injected failure");
        assert!(format!("{error:#}").contains("injected"), "{error:#}");
        assert!(
            !fixture.game.join(SIZE).exists(),
            "rollback removes the file"
        );
        assert!(fixture
            .store
            .installed(&fixture.game)
            .expect("installed")
            .is_empty());
        assert!(fixture.store.pending().expect("pending").is_empty());

        let package = fixture
            .store
            .install_operations_zip(&fixture.game, &archive, &preview.plan)
            .expect("install");
        assert_eq!(
            fs::read(fixture.game.join(SIZE)).expect("installed"),
            b"small"
        );
        assert_eq!(package.files.len(), 1);
        assert_eq!(package.files[0].destination, SIZE);
        let entry: String = fixture
            .store
            .connection
            .query_row(
                "SELECT archive_entry FROM file_claims WHERE package_id=?1",
                [&package.id],
                |row| row.get(0),
            )
            .expect("claim");
        assert_eq!(
            entry, "opt/small.archive",
            "ownership names the real archive entry"
        );

        fixture
            .store
            .uninstall(&fixture.game, &package.id)
            .expect("uninstall");
        assert!(!fixture.game.join(SIZE).exists());
        assert!(fixture.store.pending().expect("pending").is_empty());
    });
}

#[test]
fn an_unselected_executable_still_blocks_the_fomod_plan() {
    crate::test_support::seeded_roots(|roots| {
        let fixture = Fixture::new(roots);
        let archive = fixture.archive(
            "fomod-exe.zip",
            &[
                ("fomod/ModuleConfig.xml", CONFIG.as_bytes()),
                ("opt/small.archive", b"small"),
                ("opt/large.archive", b"large"),
                ("opt/setup.exe", b"MZ"),
            ],
        );
        let preview = preview_fomod_install(
            None,
            &fixture.roots,
            "cyberpunk-2077",
            &fixture.game,
            &archive,
            &Selections::default(),
            None,
        )
        .expect("preview");
        assert_eq!(preview.plan.status, PlanStatus::Blocked);
        assert!(preview
            .plan
            .blockers
            .iter()
            .any(|blocker| blocker.code == "EXECUTABLE_PAYLOAD"));
        assert_eq!(preview.choices[0].plugins, ["Large"]);
    });
}
