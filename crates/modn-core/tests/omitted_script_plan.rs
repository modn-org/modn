use modn_core::archive::inspect;
use modn_core::fomod::Selections;
use modn_core::manager_roots::ManagerRoots;
use modn_core::planning::{preview_fomod_install, resolve, PlanStatus, ResolveRequest};
use modn_core::state::Store;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::tempdir;
use zip::write::SimpleFileOptions;

fn zip_fixture(path: &Path, entries: &[(&str, &[u8])]) {
    let mut writer = zip::ZipWriter::new(File::create(path).expect("zip file"));
    for (name, data) in entries {
        writer
            .start_file(*name, SimpleFileOptions::default())
            .expect("zip entry");
        writer.write_all(data).expect("zip bytes");
    }
    writer.finish().expect("zip finish");
}

fn setup_fixture(root: &Path, lua_script: &str) -> (ManagerRoots, PathBuf, PathBuf) {
    let state = root.join("state");
    let module_dir = root.join("modules/script-game");
    fs::create_dir_all(&module_dir).expect("module dir");
    fs::write(
        module_dir.join("module.json"),
        br#"{"game_id":"script-game","version":"1.0.0","api_version":3,"entrypoint":"module.lua"}"#,
    )
    .expect("module.json");
    fs::write(module_dir.join("module.lua"), lua_script).expect("module.lua");

    let game = root.join("game");
    fs::create_dir_all(&game).expect("game dir");
    fs::write(game.join("Game.exe"), b"marker").expect("marker");

    let roots = ManagerRoots::new(&state, None).with_development_modules(Some(module_dir));
    (roots, state, game)
}

const OMIT_PS1_MODULE: &str = r#"
local fs = mods_host.fs
return {
    game_id = "script-game",
    api_version = mods_host.api_version,
    version = "1.0.0",
    marker = "Game.exe",
    validate = function()
        local ok, info = pcall(fs.metadata, 1, "Game.exe")
        return ok and info.kind == "file"
    end,
    scan = function()
        return { mods = {}, framework_signals = {}, incomplete = false, redmod_available = false }
    end,
    doctor = function() return {} end,
    plan = function(files)
        local operations = {}
        for _, file in ipairs(files) do
            if string.sub(string.lower(file.source), -4) ~= ".ps1" then
                table.insert(operations, {
                    source = file.source,
                    destination = "mods/" .. file.source,
                    kind = "mod-file",
                    package_root = "",
                })
            end
        end
        return { schema_version = 1, operations = operations, blockers = {} }
    end,
}
"#;

const SELECT_ALL_MODULE: &str = r#"
local fs = mods_host.fs
return {
    game_id = "script-game",
    api_version = mods_host.api_version,
    version = "1.0.0",
    marker = "Game.exe",
    validate = function()
        local ok, info = pcall(fs.metadata, 1, "Game.exe")
        return ok and info.kind == "file"
    end,
    scan = function()
        return { mods = {}, framework_signals = {}, incomplete = false, redmod_available = false }
    end,
    doctor = function() return {} end,
    plan = function(files)
        local operations = {}
        for _, file in ipairs(files) do
            table.insert(operations, {
                source = file.source,
                destination = "mods/" .. file.source,
                kind = "mod-file",
                package_root = "",
            })
        end
        return { schema_version = 1, operations = operations, blockers = {} }
    end,
}
"#;

const RENAME_PS1_MODULE: &str = r#"
local fs = mods_host.fs
return {
    game_id = "script-game",
    api_version = mods_host.api_version,
    version = "1.0.0",
    marker = "Game.exe",
    validate = function()
        local ok, info = pcall(fs.metadata, 1, "Game.exe")
        return ok and info.kind == "file"
    end,
    scan = function()
        return { mods = {}, framework_signals = {}, incomplete = false, redmod_available = false }
    end,
    doctor = function() return {} end,
    plan = function(files)
        local operations = {}
        for _, file in ipairs(files) do
            local dest = string.gsub(file.source, "%.ps1$", ".txt")
            table.insert(operations, {
                source = file.source,
                destination = "mods/" .. dest,
                kind = "mod-file",
                package_root = "",
            })
        end
        return { schema_version = 1, operations = operations, blockers = {} }
    end,
}
"#;

const SKIP_GENERATED_PS1_MODULE: &str = r#"
local fs = mods_host.fs
return {
    game_id = "script-game",
    api_version = mods_host.api_version,
    version = "1.0.0",
    marker = "Game.exe",
    validate = function()
        local ok, info = pcall(fs.metadata, 1, "Game.exe")
        return ok and info.kind == "file"
    end,
    scan = function()
        return { mods = {}, framework_signals = {}, incomplete = false, redmod_available = false }
    end,
    doctor = function() return {} end,
    plan = function(files)
        local operations = {}
        local skipped = {}
        for _, file in ipairs(files) do
            if string.sub(string.lower(file.source), -4) == ".ps1" then
                table.insert(skipped, file.source)
            else
                table.insert(operations, {
                    source = file.source,
                    destination = "mods/" .. file.source,
                    kind = "mod-file",
                    package_root = "",
                })
            end
        end
        return {
            schema_version = 1,
            operations = operations,
            blockers = {},
            skipped_generated_files = skipped,
        }
    end,
}
"#;

#[test]
fn omitted_ps1_script_allows_review_and_install_without_writing_script() {
    let dir = tempdir().expect("tempdir");
    let (roots, state, game) = setup_fixture(dir.path(), OMIT_PS1_MODULE);
    let archive = dir.path().join("mod-with-release-script.zip");
    zip_fixture(
        &archive,
        &[
            ("main.lua", b"return true"),
            ("release.ps1", b"Write-Host 'build'"),
        ],
    );

    let inspection = inspect(&archive).expect("inspect");
    let plan = resolve(&ResolveRequest::new(
        &roots,
        "script-game",
        &inspection,
        &game,
    ))
    .expect("resolve");
    assert_eq!(plan.status, PlanStatus::Reviewable, "{:?}", plan.blockers);
    assert_eq!(plan.operations.len(), 1);
    assert_eq!(plan.operations[0].destination, "mods/main.lua");

    let mut store = Store::open(&state.join("state.sqlite")).expect("open store");
    let installed = store
        .install_operations_zip(&game, &archive, &plan)
        .expect("install");
    assert_eq!(installed.files.len(), 1);
    assert!(game.join("mods/main.lua").is_file());
    assert!(!game.join("mods/release.ps1").exists());
    assert!(!game.join("release.ps1").exists());
}

#[test]
fn selected_ps1_script_still_blocks_with_executable_payload() {
    let dir = tempdir().expect("tempdir");
    let (roots, _state, game) = setup_fixture(dir.path(), SELECT_ALL_MODULE);
    let archive = dir.path().join("selected-ps1.zip");
    zip_fixture(
        &archive,
        &[
            ("main.lua", b"return true"),
            ("release.ps1", b"Write-Host 'build'"),
        ],
    );

    let inspection = inspect(&archive).expect("inspect");
    let plan = resolve(&ResolveRequest::new(
        &roots,
        "script-game",
        &inspection,
        &game,
    ))
    .expect("resolve");
    assert_eq!(plan.status, PlanStatus::Blocked);
    assert!(
        plan.blockers
            .iter()
            .any(|issue| issue.code == "EXECUTABLE_PAYLOAD"),
        "{:?}",
        plan.blockers
    );
}

#[test]
fn renamed_ps1_source_still_blocks_with_executable_payload() {
    let dir = tempdir().expect("tempdir");
    let (roots, _state, game) = setup_fixture(dir.path(), RENAME_PS1_MODULE);
    let archive = dir.path().join("renamed-ps1.zip");
    zip_fixture(
        &archive,
        &[
            ("main.lua", b"return true"),
            ("release.ps1", b"Write-Host 'build'"),
        ],
    );

    let inspection = inspect(&archive).expect("inspect");
    let plan = resolve(&ResolveRequest::new(
        &roots,
        "script-game",
        &inspection,
        &game,
    ))
    .expect("resolve");
    assert_eq!(plan.status, PlanStatus::Blocked);
    assert!(
        plan.blockers
            .iter()
            .any(|issue| issue.code == "EXECUTABLE_PAYLOAD"),
        "{:?}",
        plan.blockers
    );
}

#[test]
fn skipped_generated_ps1_script_still_blocks_with_executable_payload() {
    let dir = tempdir().expect("tempdir");
    let (roots, _state, game) = setup_fixture(dir.path(), SKIP_GENERATED_PS1_MODULE);
    let archive = dir.path().join("skipped-ps1.zip");
    zip_fixture(
        &archive,
        &[
            ("main.lua", b"return true"),
            ("release.ps1", b"Write-Host 'build'"),
        ],
    );

    let inspection = inspect(&archive).expect("inspect");
    let plan = resolve(&ResolveRequest::new(
        &roots,
        "script-game",
        &inspection,
        &game,
    ))
    .expect("resolve");
    assert_eq!(plan.status, PlanStatus::Blocked);
    assert!(
        plan.blockers
            .iter()
            .any(|issue| issue.code == "EXECUTABLE_PAYLOAD"),
        "{:?}",
        plan.blockers
    );
}

const FOMOD_CONFIG: &str = r#"<config>
  <installSteps order="Explicit">
    <installStep name="Main">
      <optionalFileGroups order="Explicit">
        <group name="Option" type="SelectExactlyOne">
          <plugins order="Explicit">
            <plugin name="Safe">
              <description/>
              <files><file source="opt\main.lua" destination="main.lua"/></files>
              <typeDescriptor><type name="Optional"/></typeDescriptor>
            </plugin>
            <plugin name="RenamedScript">
              <description/>
              <files><file source="opt\release.ps1" destination="notes.txt"/></files>
              <typeDescriptor><type name="Optional"/></typeDescriptor>
            </plugin>
          </plugins>
        </group>
      </optionalFileGroups>
    </installStep>
  </installSteps>
</config>"#;

fn fomod_selections(option: &str) -> Selections {
    serde_json::from_value(serde_json::json!({ "steps": { "Main": { "Option": [option] } } }))
        .expect("selections")
}

#[test]
fn fomod_omitted_ps1_script_allows_review_without_blocking() {
    let dir = tempdir().expect("tempdir");
    let (roots, _state, game) = setup_fixture(dir.path(), OMIT_PS1_MODULE);
    let archive = dir.path().join("fomod-omitted-ps1.zip");
    zip_fixture(
        &archive,
        &[
            ("fomod/ModuleConfig.xml", FOMOD_CONFIG.as_bytes()),
            ("opt/main.lua", b"return true"),
            ("opt/release.ps1", b"Write-Host 'build'"),
        ],
    );

    let preview = preview_fomod_install(
        None,
        &roots,
        "script-game",
        &game,
        &archive,
        &fomod_selections("Safe"),
        None,
    )
    .expect("preview");
    assert_eq!(
        preview.plan.status,
        PlanStatus::Reviewable,
        "{:?}",
        preview.plan.blockers
    );
    assert_eq!(preview.plan.operations.len(), 1);
    assert_eq!(preview.plan.operations[0].source, "opt/main.lua");
    assert_eq!(preview.plan.operations[0].destination, "mods/main.lua");
}

#[test]
fn fomod_selected_and_renamed_ps1_source_blocks_with_executable_payload() {
    let dir = tempdir().expect("tempdir");
    let (roots, _state, game) = setup_fixture(dir.path(), OMIT_PS1_MODULE);
    let archive = dir.path().join("fomod-renamed-ps1.zip");
    zip_fixture(
        &archive,
        &[
            ("fomod/ModuleConfig.xml", FOMOD_CONFIG.as_bytes()),
            ("opt/main.lua", b"return true"),
            ("opt/release.ps1", b"Write-Host 'build'"),
        ],
    );

    let preview = preview_fomod_install(
        None,
        &roots,
        "script-game",
        &game,
        &archive,
        &fomod_selections("RenamedScript"),
        None,
    )
    .expect("preview");
    assert_eq!(preview.plan.status, PlanStatus::Blocked);
    assert!(
        preview
            .plan
            .blockers
            .iter()
            .any(|issue| issue.code == "EXECUTABLE_PAYLOAD"),
        "{:?}",
        preview.plan.blockers
    );
}
