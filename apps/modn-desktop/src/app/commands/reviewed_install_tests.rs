use super::super::Approvals;
use super::super::fomod::{Selections, SelectionsFile};
use super::{Runner, Target, run_pipeline};
use crate::app::error::CommandError;
use crate::app::nxm_links::NxmLinks;
use crate::backend::{BackendError, Game, PlanDocument, Review};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::ffi::OsString;
use std::future::{Future, ready};
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::task::{Context, Poll, Waker};

const LINK: &str = "nxm://balatro/mods/1/files/2?key=SECRET&expires=9";

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let waker = Waker::noop();
    let mut context = Context::from_waker(waker);
    match future.as_mut().poll(&mut context) {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("the reviewed-install pipeline must complete without a runtime"),
    }
}

fn id(seed: char) -> String {
    seed.to_string().repeat(64)
}

fn game() -> Game {
    Game {
        game_id: "balatro".into(),
        path: PathBuf::from(r"C:\games\balatro"),
    }
}

fn plan_with(digest: &str, review: &str) -> PlanDocument {
    PlanDocument::decode(json!({
        "archive_blake3": digest,
        "status": "reviewable",
        "metadata_only": true,
        "operations": [{"source": "a.archive", "destination": "archive/pc/mod/a.archive"}],
        "blockers": [],
        "review_identity": review,
    }))
    .expect("a valid plan")
}

fn plan(digest: char, review: char) -> PlanDocument {
    plan_with(&id(digest), &id(review))
}

fn blocked(executable: Option<&str>) -> PlanDocument {
    let blockers = match executable {
        Some(path) => json!([{
            "code": "EXECUTABLE_PAYLOAD",
            "message": "Executable payload",
            "executable": path,
        }]),
        None => json!([{"code": "CONFLICT", "message": "Another package owns these files"}]),
    };
    PlanDocument::decode(json!({
        "archive_blake3": id('a'),
        "status": "blocked",
        "metadata_only": true,
        "operations": [],
        "blockers": blockers,
        "review_identity": id('1'),
    }))
    .expect("a blocked plan")
}

fn review(game: &Game, archive: &Path, plan: PlanDocument) -> Review {
    Review {
        game: game.clone(),
        archive: archive.to_path_buf(),
        digest: vec![7; 32],
        plan,
    }
}

fn archive_review(game: &Game, plan: PlanDocument) -> Review {
    review(game, Path::new(r"C:\mods\canonical\example.zip"), plan)
}

fn selections_file() -> (SelectionsFile, PathBuf) {
    let selections: Selections =
        serde_json::from_value(json!({"steps": {"Main": {"Size": ["Small"]}}}))
            .expect("valid selections");
    let file = SelectionsFile::write(&selections).expect("selections file");
    let path = file.path().to_path_buf();
    (file, path)
}

fn grants(allow_native_injector: bool, executables: &[&str]) -> Approvals {
    Approvals {
        allow_native_injector,
        allow_executables: executables.iter().map(|path| (*path).to_string()).collect(),
    }
}

fn list(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_string()).collect()
}

fn after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let index = args.iter().position(|arg| arg == flag)?;
    args.get(index + 1).map(String::as_str)
}

fn has_pair(args: &[String], first: &str, second: &str) -> bool {
    args.windows(2)
        .any(|pair| pair[0] == first && pair[1] == second)
}

fn assert_clean(error: &CommandError) {
    for text in [
        serde_json::to_string(error).expect("serializable error"),
        format!("{error:?}"),
    ] {
        assert!(!text.contains("SECRET"));
        assert!(!text.contains("key="));
        assert!(!text.contains("expires="));
        assert!(!text.contains(LINK));
    }
}

#[derive(Default)]
struct FakeRunner {
    reviews: VecDeque<Result<Review, CommandError>>,
    previews: VecDeque<Result<PlanDocument, CommandError>>,
    writes: VecDeque<Result<Value, CommandError>>,
    review_calls: Vec<(Game, PathBuf)>,
    preview_calls: Vec<Vec<String>>,
    write_calls: Vec<Vec<String>>,
    fomod_files_exist: Vec<bool>,
    checks: usize,
    cancel_at: Option<usize>,
}

impl FakeRunner {
    fn queue_review(mut self, result: Result<Review, CommandError>) -> Self {
        self.reviews.push_back(result);
        self
    }

    fn queue_preview(mut self, result: Result<PlanDocument, CommandError>) -> Self {
        self.previews.push_back(result);
        self
    }

    fn queue_write(mut self, result: Result<Value, CommandError>) -> Self {
        self.writes.push_back(result);
        self
    }

    fn cancel_at(mut self, check: usize) -> Self {
        self.cancel_at = Some(check);
        self
    }

    fn record(&mut self, args: &[OsString]) -> Vec<String> {
        let recorded: Vec<String> = args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let fomod = recorded.iter().any(|arg| arg.starts_with("--fomod="));
        let executable = recorded.iter().any(|arg| arg == "--allow-executable");
        assert!(
            !(fomod && executable),
            "--fomod= conflicts with --allow-executable: {recorded:?}"
        );
        if let Some(path) = recorded.iter().find_map(|arg| arg.strip_prefix("--fomod=")) {
            self.fomod_files_exist.push(Path::new(path).exists());
        }
        recorded
    }
}

impl Runner for FakeRunner {
    fn review_archive(
        &mut self,
        game: &Game,
        source: &Path,
    ) -> impl Future<Output = Result<Review, CommandError>> + Send {
        self.review_calls.push((game.clone(), source.to_path_buf()));
        let result = self
            .reviews
            .pop_front()
            .unwrap_or_else(|| Err(CommandError::new("UNEXPECTED_REVIEW")));
        ready(result)
    }

    fn preview(
        &mut self,
        args: Vec<OsString>,
    ) -> impl Future<Output = Result<PlanDocument, CommandError>> + Send {
        let recorded = self.record(&args);
        self.preview_calls.push(recorded);
        let result = self
            .previews
            .pop_front()
            .unwrap_or_else(|| Err(CommandError::new("UNEXPECTED_PREVIEW")));
        ready(result)
    }

    fn check_cancelled(&mut self) -> Result<(), CommandError> {
        self.checks += 1;
        if self.cancel_at == Some(self.checks) {
            return Err(CommandError::cancelled());
        }
        Ok(())
    }

    fn write(
        &mut self,
        args: Vec<OsString>,
    ) -> impl Future<Output = Result<Value, CommandError>> + Send {
        let recorded = self.record(&args);
        self.write_calls.push(recorded);
        let result = self
            .writes
            .pop_front()
            .unwrap_or_else(|| Err(CommandError::new("UNEXPECTED_WRITE")));
        ready(result)
    }
}

fn run(
    runner: &mut FakeRunner,
    nxm: &NxmLinks,
    game: &Game,
    target: Target,
    approvals: Approvals,
) -> Result<Value, CommandError> {
    block_on(run_pipeline(runner, nxm, game, target, approvals))
}

#[test]
fn archive_happy_path_commits_the_canonical_review_after_a_fresh_recheck() {
    let game = game();
    let source = PathBuf::from(r"C:\mods\example.zip");
    let canonical = Path::new(r"C:\mods\canonical\example.zip");
    let mut runner = FakeRunner::default()
        .queue_review(Ok(review(&game, canonical, plan('a', '1'))))
        .queue_review(Ok(review(&game, canonical, plan('a', '1'))))
        .queue_write(Ok(json!({"operation_id": "txn-1"})));
    let nxm = NxmLinks::default();
    let target = Target::Archive {
        source: source.clone(),
    };
    let result = run(&mut runner, &nxm, &game, target, Approvals::default());
    assert_eq!(
        result.expect("install succeeds"),
        json!({"operation_id": "txn-1"})
    );
    assert_eq!(
        runner.review_calls,
        vec![(game.clone(), source.clone()), (game, source)]
    );
    assert!(runner.preview_calls.is_empty());
    assert_eq!(runner.write_calls.len(), 1);
    let review_id = id('1');
    assert_eq!(
        runner.write_calls[0],
        list(&[
            "--game",
            "balatro",
            "install",
            r"C:\mods\canonical\example.zip",
            "--yes",
            "--review",
            review_id.as_str(),
            "--path",
            r"C:\games\balatro",
        ])
    );
}

#[test]
fn archive_approvals_reach_preview_commit_and_fresh_recheck() {
    let game = game();
    let source = PathBuf::from(r"C:\mods\example.zip");
    let approvals = grants(true, &["tools/helper.exe"]);
    let mut runner = FakeRunner::default()
        .queue_review(Ok(archive_review(&game, plan('a', '1'))))
        .queue_preview(Ok(plan('a', '2')))
        .queue_review(Ok(archive_review(&game, plan('a', '1'))))
        .queue_preview(Ok(plan('a', '2')))
        .queue_write(Ok(json!({"operation_id": "txn-2"})));
    let nxm = NxmLinks::default();
    let target = Target::Archive { source };
    let result = run(&mut runner, &nxm, &game, target, approvals);
    assert_eq!(
        result.expect("approved install succeeds"),
        json!({"operation_id": "txn-2"})
    );
    assert_eq!(runner.preview_calls.len(), 2);
    for preview in &runner.preview_calls {
        assert!(preview.iter().any(|arg| arg == "--dry-run"));
        assert!(preview.iter().any(|arg| arg == "--allow-native-injector"));
        assert!(has_pair(preview, "--allow-executable", "tools/helper.exe"));
    }
    assert_eq!(runner.write_calls.len(), 1);
    assert!(
        runner.write_calls[0]
            .iter()
            .any(|arg| arg == "--allow-native-injector")
    );
    assert!(has_pair(
        &runner.write_calls[0],
        "--allow-executable",
        "tools/helper.exe"
    ));
    let approved_id = id('2');
    assert_eq!(
        after(&runner.write_calls[0], "--review"),
        Some(approved_id.as_str())
    );
}

#[test]
fn archive_vets_executable_blockers_and_blocks_permanent_or_unvetted_plans() {
    let game = game();
    let nxm = NxmLinks::default();
    let source = || Target::Archive {
        source: PathBuf::from(r"C:\m.zip"),
    };
    let mut runner = FakeRunner::default()
        .queue_review(Ok(archive_review(&game, blocked(Some("tools/helper.exe")))))
        .queue_preview(Ok(plan('a', '2')));
    let error = run(&mut runner, &nxm, &game, source(), Approvals::default())
        .expect_err("the executable needs approval");
    assert_eq!(error.code(), "APPROVAL_REQUIRED");
    let approval = error.approval().expect("approval request");
    assert!(!approval.native_injector);
    assert!(approval.complete);
    assert_eq!(approval.executables, ["tools/helper.exe"]);
    assert_eq!(runner.preview_calls.len(), 1);
    assert!(has_pair(
        &runner.preview_calls[0],
        "--allow-executable",
        "tools/helper.exe"
    ));
    assert!(runner.write_calls.is_empty());

    let mut runner = FakeRunner::default()
        .queue_review(Ok(archive_review(&game, blocked(Some("tools/helper.exe")))))
        .queue_preview(Ok(blocked(Some("tools/helper.exe"))));
    let error = run(&mut runner, &nxm, &game, source(), Approvals::default())
        .expect_err("the vetted plan is still blocked");
    assert_eq!(error, CommandError::PlanBlocked);
    assert!(runner.write_calls.is_empty());

    let mut runner = FakeRunner::default().queue_review(Ok(archive_review(&game, blocked(None))));
    let error = run(&mut runner, &nxm, &game, source(), Approvals::default())
        .expect_err("a conflict cannot be approved");
    assert_eq!(error, CommandError::PlanBlocked);
    assert!(runner.preview_calls.is_empty());

    let mut runner = FakeRunner::default()
        .queue_review(Ok(archive_review(&game, plan('a', '1'))))
        .queue_preview(Ok(blocked(Some("tools/helper.exe"))));
    let already = grants(false, &["tools/helper.exe"]);
    let error = run(&mut runner, &nxm, &game, source(), already)
        .expect_err("an approved path does not ask again");
    assert_eq!(error, CommandError::PlanBlocked);
    assert_eq!(runner.preview_calls.len(), 1);
    assert!(runner.write_calls.is_empty());
}

#[test]
fn archive_fresh_review_refuses_changed_identity_digest_or_approved_plan() {
    let game = game();
    let nxm = NxmLinks::default();
    let source = || Target::Archive {
        source: PathBuf::from(r"C:\m.zip"),
    };
    let mut runner = FakeRunner::default()
        .queue_review(Ok(archive_review(&game, plan('a', '1'))))
        .queue_review(Ok(archive_review(&game, plan('a', '2'))));
    let error =
        run(&mut runner, &nxm, &game, source(), Approvals::default()).expect_err("stale identity");
    assert_eq!(error, CommandError::PlanStale);
    assert!(runner.write_calls.is_empty());

    let mut runner = FakeRunner::default()
        .queue_review(Ok(archive_review(&game, plan('a', '1'))))
        .queue_review(Ok(archive_review(&game, plan('b', '1'))));
    let error =
        run(&mut runner, &nxm, &game, source(), Approvals::default()).expect_err("changed digest");
    assert_eq!(error, CommandError::DigestMismatch);
    assert!(runner.write_calls.is_empty());

    let empty = archive_review(&game, plan_with("", &id('1')));
    let mut runner = FakeRunner::default()
        .queue_review(Ok(empty.clone()))
        .queue_review(Ok(empty));
    let error =
        run(&mut runner, &nxm, &game, source(), Approvals::default()).expect_err("empty digest");
    assert_eq!(error, CommandError::DigestMismatch);

    let archive = Path::new(r"C:\m.zip");
    let approvals = grants(true, &[]);
    let mut runner = FakeRunner::default()
        .queue_review(Ok(review(&game, archive, plan('a', '1'))))
        .queue_preview(Ok(plan('a', '2')))
        .queue_review(Ok(review(&game, archive, plan('a', '1'))))
        .queue_preview(Ok(plan('a', '3')));
    let error =
        run(&mut runner, &nxm, &game, source(), approvals).expect_err("stale approved plan");
    assert_eq!(error, CommandError::PlanStale);
    assert_eq!(runner.preview_calls.len(), 2);
    assert!(runner.write_calls.is_empty());
}

#[test]
fn nxm_direct_happy_path_checks_displayed_identity_and_forgets_handle_only_on_ok() {
    let game = game();
    let link = LINK.to_string();
    let nxm = NxmLinks::default();
    let handle = nxm.receive(&link).expect("handle");
    nxm.note_review(&handle, &id('1'));
    let displayed = nxm.reviewed_identity(&handle);
    let mut runner = FakeRunner::default()
        .queue_preview(Ok(plan('a', '1')))
        .queue_preview(Ok(plan('a', '1')))
        .queue_write(Ok(json!({"operation_id": "txn-3"})));
    let target = Target::NxmDirect {
        handle: handle.clone(),
        link: link.clone(),
        displayed,
    };
    let result = run(&mut runner, &nxm, &game, target, Approvals::default());
    assert_eq!(
        result.expect("direct install succeeds"),
        json!({"operation_id": "txn-3"})
    );
    assert_eq!(nxm.link(&handle), None);
    assert_eq!(nxm.reviewed_identity(&handle), None);
    assert_eq!(runner.preview_calls.len(), 2);
    let base = list(&[
        "--game",
        "balatro",
        "install",
        link.as_str(),
        "--dry-run",
        "--download",
        "--path",
        r"C:\games\balatro",
    ]);
    assert_eq!(runner.preview_calls[0], base);
    assert_eq!(runner.preview_calls[1], base);
    assert_eq!(runner.write_calls.len(), 1);
    let review_id = id('1');
    assert_eq!(
        runner.write_calls[0],
        list(&[
            "--game",
            "balatro",
            "install",
            link.as_str(),
            "--yes",
            "--review",
            review_id.as_str(),
            "--path",
            r"C:\games\balatro",
        ])
    );
    assert!(
        !runner.write_calls[0]
            .iter()
            .any(|arg| arg == "--dry-run" || arg == "--download")
    );
}

#[test]
fn nxm_direct_refuses_a_missing_or_changed_displayed_identity() {
    let game = game();
    let link = LINK.to_string();
    for changed in [false, true] {
        let nxm = NxmLinks::default();
        let handle = nxm.receive(&link).expect("handle");
        if changed {
            nxm.note_review(&handle, &id('2'));
        }
        let displayed = nxm.reviewed_identity(&handle);
        let mut runner = FakeRunner::default().queue_preview(Ok(plan('a', '1')));
        let target = Target::NxmDirect {
            handle: handle.clone(),
            link: link.clone(),
            displayed,
        };
        let error = run(
            &mut runner,
            &nxm,
            &game,
            target,
            grants(true, &["tools/helper.exe"]),
        )
        .expect_err("a changed displayed plan is stale");
        assert_eq!(error, CommandError::PlanStale);
        assert_clean(&error);
        assert_eq!(runner.preview_calls.len(), 1);
        assert!(runner.write_calls.is_empty());
        assert!(nxm.link(&handle).is_some());
    }
}

#[test]
fn nxm_direct_approvals_reach_preview_commit_and_fresh_recheck() {
    let game = game();
    let link = LINK.to_string();
    let nxm = NxmLinks::default();
    let handle = nxm.receive(&link).expect("handle");
    nxm.note_review(&handle, &id('1'));
    let displayed = nxm.reviewed_identity(&handle);
    let approvals = grants(true, &["tools/helper.exe"]);
    let mut runner = FakeRunner::default()
        .queue_preview(Ok(plan('a', '1')))
        .queue_preview(Ok(plan('a', '2')))
        .queue_preview(Ok(plan('a', '2')))
        .queue_write(Ok(json!({"operation_id": "txn-4"})));
    let target = Target::NxmDirect {
        handle: handle.clone(),
        link: link.clone(),
        displayed,
    };
    let result = run(&mut runner, &nxm, &game, target, approvals);
    assert_eq!(
        result.expect("approved direct install succeeds"),
        json!({"operation_id": "txn-4"})
    );
    assert_eq!(nxm.link(&handle), None);
    assert_eq!(runner.preview_calls.len(), 3);
    assert!(
        !runner.preview_calls[0]
            .iter()
            .any(|arg| arg == "--allow-native-injector" || arg == "--allow-executable")
    );
    for preview in &runner.preview_calls[1..] {
        assert!(preview.iter().any(|arg| arg == "--allow-native-injector"));
        assert!(has_pair(preview, "--allow-executable", "tools/helper.exe"));
    }
    assert!(
        runner.write_calls[0]
            .iter()
            .any(|arg| arg == "--allow-native-injector")
    );
    let approved_id = id('2');
    assert_eq!(
        after(&runner.write_calls[0], "--review"),
        Some(approved_id.as_str())
    );
}

#[test]
fn nxm_direct_vets_executable_blockers_and_refuses_a_stale_or_blocked_plan() {
    let game = game();
    let link = LINK.to_string();
    let nxm = NxmLinks::default();
    let handle = nxm.receive(&link).expect("handle");
    nxm.note_review(&handle, &id('1'));
    let displayed = nxm.reviewed_identity(&handle);
    let target = || Target::NxmDirect {
        handle: handle.clone(),
        link: link.clone(),
        displayed: displayed.clone(),
    };
    let mut runner = FakeRunner::default()
        .queue_preview(Ok(blocked(Some("tools/helper.exe"))))
        .queue_preview(Ok(plan('a', '2')));
    let error = run(&mut runner, &nxm, &game, target(), Approvals::default())
        .expect_err("the executable needs approval");
    assert_eq!(error.code(), "APPROVAL_REQUIRED");
    assert_eq!(
        error.approval().expect("approval").executables,
        ["tools/helper.exe"]
    );
    assert_clean(&error);
    assert_eq!(runner.preview_calls.len(), 2);
    assert!(has_pair(
        &runner.preview_calls[1],
        "--allow-executable",
        "tools/helper.exe"
    ));
    assert!(runner.write_calls.is_empty());
    assert!(nxm.link(&handle).is_some());

    let mut runner = FakeRunner::default()
        .queue_preview(Ok(blocked(Some("tools/helper.exe"))))
        .queue_preview(Ok(blocked(Some("tools/helper.exe"))));
    let error = run(&mut runner, &nxm, &game, target(), Approvals::default())
        .expect_err("the vetted plan is still blocked");
    assert_eq!(error, CommandError::PlanBlocked);
    assert_clean(&error);
    assert!(runner.write_calls.is_empty());
    assert!(nxm.link(&handle).is_some());

    let mut runner = FakeRunner::default().queue_preview(Ok(blocked(None)));
    let error = run(&mut runner, &nxm, &game, target(), Approvals::default())
        .expect_err("a conflict blocks");
    assert_eq!(error, CommandError::PlanBlocked);
    assert!(runner.write_calls.is_empty());

    let mut runner = FakeRunner::default()
        .queue_preview(Ok(plan('a', '1')))
        .queue_preview(Ok(plan('a', '2')));
    let error = run(&mut runner, &nxm, &game, target(), Approvals::default())
        .expect_err("stale fresh preview");
    assert_eq!(error, CommandError::PlanStale);
    assert_eq!(runner.preview_calls.len(), 2);
    assert!(runner.write_calls.is_empty());
    assert!(nxm.link(&handle).is_some());
}

#[test]
fn nxm_fomod_tolerates_non_fomod_noted_identity_and_cleans_up_selections() {
    let game = game();
    let link = LINK.to_string();
    let nxm = NxmLinks::default();
    let handle = nxm.receive(&link).expect("handle");
    nxm.note_review(&handle, &id('f'));
    assert_eq!(nxm.reviewed_identity(&handle), Some(id('f')));
    let (file, path) = selections_file();
    let approvals = grants(true, &[]);
    let mut runner = FakeRunner::default()
        .queue_preview(Ok(plan('a', '2')))
        .queue_preview(Ok(plan('a', '2')))
        .queue_write(Ok(json!({"operation_id": "txn-5"})));
    let target = Target::NxmFomod {
        handle: handle.clone(),
        link: link.clone(),
        selections: file,
    };
    let result = run(&mut runner, &nxm, &game, target, approvals);
    assert_eq!(
        result.expect("fomod install succeeds"),
        json!({"operation_id": "txn-5"})
    );
    assert!(nxm.link(&handle).is_none());
    assert!(!path.exists());
    assert_eq!(runner.preview_calls.len(), 2);
    let fomod_flag = format!("--fomod={}", path.display());
    for preview in &runner.preview_calls {
        assert!(preview.iter().any(|arg| arg == "--dry-run"));
        assert!(preview.iter().any(|arg| arg == "--download"));
        assert!(preview.iter().any(|arg| arg == &fomod_flag));
        assert!(preview.iter().any(|arg| arg == "--allow-native-injector"));
        assert!(!preview.iter().any(|arg| arg == "--allow-executable"));
    }
    assert_eq!(runner.fomod_files_exist, vec![true, true, true]);
    assert_eq!(runner.write_calls.len(), 1);
    let commit = &runner.write_calls[0];
    assert!(commit.iter().any(|arg| arg == &fomod_flag));
    assert!(commit.iter().any(|arg| arg == "--allow-native-injector"));
    assert!(!commit.iter().any(|arg| arg == "--allow-executable"));
    assert!(
        !commit
            .iter()
            .any(|arg| arg == "--dry-run" || arg == "--download")
    );
    let approved_id = id('2');
    assert_eq!(after(commit, "--review"), Some(approved_id.as_str()));
}

#[test]
fn nxm_fomod_refuses_stale_or_blocked_plans() {
    let game = game();
    let link = LINK.to_string();
    let nxm = NxmLinks::default();
    let handle = nxm.receive(&link).expect("handle");

    let (file, path) = selections_file();
    let mut runner = FakeRunner::default().queue_preview(Ok(blocked(None)));
    let target = Target::NxmFomod {
        handle: handle.clone(),
        link: link.clone(),
        selections: file,
    };
    let error =
        run(&mut runner, &nxm, &game, target, Approvals::default()).expect_err("a conflict blocks");
    assert_eq!(error, CommandError::PlanBlocked);
    assert!(!path.exists());
    assert!(runner.write_calls.is_empty());
    assert_eq!(runner.preview_calls.len(), 1);
    assert!(nxm.link(&handle).is_some());

    let (file, path) = selections_file();
    let mut runner = FakeRunner::default()
        .queue_preview(Ok(plan('a', '2')))
        .queue_preview(Ok(plan('a', '3')));
    let target = Target::NxmFomod {
        handle: handle.clone(),
        link: link.clone(),
        selections: file,
    };
    let error = run(&mut runner, &nxm, &game, target, Approvals::default())
        .expect_err("stale fresh preview");
    assert_eq!(error, CommandError::PlanStale);
    assert_clean(&error);
    assert!(!path.exists());
    assert!(nxm.link(&handle).is_some());
    assert!(runner.write_calls.is_empty());
}

#[test]
fn local_fomod_happy_path_commits_and_removes_selections() {
    let game = game();
    let (file, path) = selections_file();
    let approvals = grants(true, &[]);
    let mut runner = FakeRunner::default()
        .queue_preview(Ok(plan('a', '1')))
        .queue_preview(Ok(plan('a', '1')))
        .queue_write(Ok(json!({"operation_id": "txn-6"})));
    let nxm = NxmLinks::default();
    let target = Target::LocalFomod {
        archive: PathBuf::from(r"C:\mods\example.zip"),
        selections: file,
    };
    let result = run(&mut runner, &nxm, &game, target, approvals);
    assert_eq!(
        result.expect("local fomod install succeeds"),
        json!({"operation_id": "txn-6"})
    );
    assert!(!path.exists());
    assert_eq!(runner.preview_calls.len(), 2);
    let fomod_flag = format!("--fomod={}", path.display());
    let preview = list(&[
        "--game",
        "balatro",
        "install",
        r"C:\mods\example.zip",
        fomod_flag.as_str(),
        "--dry-run",
        "--path",
        r"C:\games\balatro",
        "--allow-native-injector",
    ]);
    assert_eq!(runner.preview_calls[0], preview);
    assert_eq!(runner.preview_calls[1], preview);
    assert_eq!(runner.fomod_files_exist, vec![true, true, true]);
    let review_id = id('1');
    assert_eq!(
        runner.write_calls[0],
        list(&[
            "--game",
            "balatro",
            "install",
            r"C:\mods\example.zip",
            fomod_flag.as_str(),
            "--yes",
            "--review",
            review_id.as_str(),
            "--path",
            r"C:\games\balatro",
            "--allow-native-injector",
        ])
    );
}

#[test]
fn local_fomod_refuses_stale_identity_or_digest() {
    let game = game();
    let nxm = NxmLinks::default();
    let target = |file| Target::LocalFomod {
        archive: PathBuf::from(r"C:\m.zip"),
        selections: file,
    };
    let (file, path) = selections_file();
    let mut runner = FakeRunner::default().queue_preview(Ok(blocked(None)));
    let error = run(&mut runner, &nxm, &game, target(file), Approvals::default())
        .expect_err("a conflict blocks");
    assert_eq!(error, CommandError::PlanBlocked);
    assert!(!path.exists());
    assert!(runner.write_calls.is_empty());

    let (file, path) = selections_file();
    let mut runner = FakeRunner::default()
        .queue_preview(Ok(plan('a', '1')))
        .queue_preview(Ok(plan('a', '2')));
    let error = run(&mut runner, &nxm, &game, target(file), Approvals::default())
        .expect_err("stale identity");
    assert_eq!(error, CommandError::PlanStale);
    assert!(!path.exists());
    assert!(runner.write_calls.is_empty());

    let (file, path) = selections_file();
    let mut runner = FakeRunner::default()
        .queue_preview(Ok(plan('a', '1')))
        .queue_preview(Ok(plan('b', '1')));
    let error = run(&mut runner, &nxm, &game, target(file), Approvals::default())
        .expect_err("changed digest");
    assert_eq!(error, CommandError::DigestMismatch);
    assert!(!path.exists());
    assert!(runner.write_calls.is_empty());
}

#[test]
fn fomod_executable_blockers_return_plan_blocked_without_approval_vetting() {
    let game = game();
    let nxm = NxmLinks::default();
    let link = LINK.to_string();

    let (file, path) = selections_file();
    let mut runner = FakeRunner::default().queue_preview(Ok(blocked(Some("engine/tools/scc.exe"))));
    let target = Target::LocalFomod {
        archive: PathBuf::from(r"C:\m.zip"),
        selections: file,
    };
    let error = run(&mut runner, &nxm, &game, target, Approvals::default())
        .expect_err("a fomod executable blocker cannot be approved");
    assert_eq!(error, CommandError::PlanBlocked);
    assert_eq!(runner.preview_calls.len(), 1);
    assert!(
        !runner.preview_calls[0]
            .iter()
            .any(|arg| arg == "--allow-executable")
    );
    assert!(runner.write_calls.is_empty());
    assert!(!path.exists());

    let handle = nxm.receive(&link).expect("handle");
    let (file, path) = selections_file();
    let mut runner = FakeRunner::default().queue_preview(Ok(blocked(Some("engine/tools/scc.exe"))));
    let target = Target::NxmFomod {
        handle: handle.clone(),
        link,
        selections: file,
    };
    let error = run(&mut runner, &nxm, &game, target, Approvals::default())
        .expect_err("a fomod executable blocker cannot be approved");
    assert_eq!(error, CommandError::PlanBlocked);
    assert_eq!(runner.preview_calls.len(), 1);
    assert!(
        !runner.preview_calls[0]
            .iter()
            .any(|arg| arg == "--allow-executable")
    );
    assert!(runner.write_calls.is_empty());
    assert!(!path.exists());
    assert!(nxm.link(&handle).is_some());
}

#[test]
fn fomod_targets_refuse_executable_approvals_without_runner_calls() {
    let game = game();
    let nxm = NxmLinks::default();
    let link = LINK.to_string();

    let (file, path) = selections_file();
    let mut runner = FakeRunner::default();
    let target = Target::LocalFomod {
        archive: PathBuf::from(r"C:\m.zip"),
        selections: file,
    };
    let error = run(
        &mut runner,
        &nxm,
        &game,
        target,
        grants(false, &["tools/helper.exe"]),
    )
    .expect_err("fomod targets do not accept executable approvals");
    assert_eq!(error, CommandError::PlanBlocked);
    assert_eq!(runner.preview_calls.len(), 0);
    assert_eq!(runner.review_calls.len(), 0);
    assert!(runner.write_calls.is_empty());
    assert!(!path.exists());

    let handle = nxm.receive(&link).expect("handle");
    let (file, path) = selections_file();
    let mut runner = FakeRunner::default();
    let target = Target::NxmFomod {
        handle: handle.clone(),
        link,
        selections: file,
    };
    let error = run(
        &mut runner,
        &nxm,
        &game,
        target,
        grants(true, &["tools/helper.exe"]),
    )
    .expect_err("fomod targets do not accept executable approvals");
    assert_eq!(error, CommandError::PlanBlocked);
    assert_eq!(runner.preview_calls.len(), 0);
    assert_eq!(runner.review_calls.len(), 0);
    assert!(runner.write_calls.is_empty());
    assert!(!path.exists());
    assert!(nxm.link(&handle).is_some());
}

#[test]
fn fomod_native_injector_refusals_keep_handles_and_grants_forward_the_flag() {
    let game = game();
    let nxm = NxmLinks::default();
    let link = LINK.to_string();
    let refusal = || {
        CommandError::from(BackendError::refused_for_test(
            "NATIVE_INJECTOR_NOT_ALLOWED",
            None,
        ))
    };

    let (file, path) = selections_file();
    let mut runner = FakeRunner::default().queue_preview(Err(refusal()));
    let target = Target::LocalFomod {
        archive: PathBuf::from(r"C:\m.zip"),
        selections: file,
    };
    let error = run(&mut runner, &nxm, &game, target, Approvals::default())
        .expect_err("the native injector needs approval");
    assert_eq!(error.code(), "NATIVE_INJECTOR_NOT_ALLOWED");
    assert!(error.approval().expect("approval").native_injector);
    assert_eq!(runner.preview_calls.len(), 1);
    assert!(runner.write_calls.is_empty());
    assert!(!path.exists());

    let handle = nxm.receive(&link).expect("handle");
    let (file, path) = selections_file();
    let mut runner = FakeRunner::default().queue_preview(Err(refusal()));
    let target = Target::NxmFomod {
        handle: handle.clone(),
        link: link.clone(),
        selections: file,
    };
    let error = run(&mut runner, &nxm, &game, target, Approvals::default())
        .expect_err("the native injector needs approval");
    assert_eq!(error.code(), "NATIVE_INJECTOR_NOT_ALLOWED");
    assert!(error.approval().expect("approval").native_injector);
    assert_eq!(runner.preview_calls.len(), 1);
    assert!(runner.write_calls.is_empty());
    assert!(!path.exists());
    assert!(nxm.link(&handle).is_some());

    let (file, path) = selections_file();
    let mut runner = FakeRunner::default()
        .queue_preview(Ok(plan('a', '1')))
        .queue_preview(Ok(plan('a', '1')))
        .queue_write(Ok(json!({"operation_id": "txn-ni"})));
    let target = Target::LocalFomod {
        archive: PathBuf::from(r"C:\m.zip"),
        selections: file,
    };
    let result = run(&mut runner, &nxm, &game, target, grants(true, &[]));
    assert_eq!(
        result.expect("approved local fomod"),
        json!({"operation_id": "txn-ni"})
    );
    assert!(!path.exists());
    let fomod_flag = format!("--fomod={}", path.display());
    assert_eq!(runner.preview_calls.len(), 2);
    for preview in &runner.preview_calls {
        assert!(preview.iter().any(|arg| arg == &fomod_flag));
        assert!(preview.iter().any(|arg| arg == "--allow-native-injector"));
        assert!(!preview.iter().any(|arg| arg == "--allow-executable"));
    }
    assert_eq!(runner.write_calls.len(), 1);
    assert!(runner.write_calls[0].iter().any(|arg| arg == &fomod_flag));
    assert!(
        runner.write_calls[0]
            .iter()
            .any(|arg| arg == "--allow-native-injector")
    );
    assert!(
        !runner.write_calls[0]
            .iter()
            .any(|arg| arg == "--allow-executable")
    );
    let review_id = id('1');
    assert_eq!(
        after(&runner.write_calls[0], "--review"),
        Some(review_id.as_str())
    );

    let (file, path) = selections_file();
    let mut runner = FakeRunner::default()
        .queue_preview(Ok(plan('a', '1')))
        .queue_preview(Ok(plan('a', '1')))
        .queue_write(Ok(json!({"operation_id": "txn-ni2"})));
    let target = Target::NxmFomod {
        handle: handle.clone(),
        link,
        selections: file,
    };
    let result = run(&mut runner, &nxm, &game, target, grants(true, &[]));
    assert_eq!(
        result.expect("approved nxm fomod"),
        json!({"operation_id": "txn-ni2"})
    );
    assert!(nxm.link(&handle).is_none());
    assert!(!path.exists());
    let fomod_flag = format!("--fomod={}", path.display());
    assert_eq!(runner.preview_calls.len(), 2);
    for preview in &runner.preview_calls {
        assert!(preview.iter().any(|arg| arg == &fomod_flag));
        assert!(preview.iter().any(|arg| arg == "--allow-native-injector"));
        assert!(!preview.iter().any(|arg| arg == "--allow-executable"));
    }
    assert_eq!(runner.write_calls.len(), 1);
    assert!(runner.write_calls[0].iter().any(|arg| arg == &fomod_flag));
    assert!(
        runner.write_calls[0]
            .iter()
            .any(|arg| arg == "--allow-native-injector")
    );
    assert!(
        !runner.write_calls[0]
            .iter()
            .any(|arg| arg == "--allow-executable")
    );
    let review_id = id('1');
    assert_eq!(
        after(&runner.write_calls[0], "--review"),
        Some(review_id.as_str())
    );
}

#[test]
fn write_errors_clean_up_selections_and_keep_nxm_handles() {
    let game = game();
    let nxm = NxmLinks::default();
    let (file, path) = selections_file();
    let mut runner = FakeRunner::default()
        .queue_preview(Ok(plan('a', '1')))
        .queue_preview(Ok(plan('a', '1')))
        .queue_write(Err(CommandError::new("BACKEND_FAILED")));
    let target = Target::LocalFomod {
        archive: PathBuf::from(r"C:\m.zip"),
        selections: file,
    };
    let error =
        run(&mut runner, &nxm, &game, target, Approvals::default()).expect_err("write failed");
    assert_eq!(error.code(), "BACKEND_FAILED");
    assert!(!path.exists());
    assert_eq!(runner.fomod_files_exist, vec![true, true, true]);
    assert_eq!(runner.write_calls.len(), 1);

    let link = LINK.to_string();
    let handle = nxm.receive(&link).expect("handle");
    let (file, path) = selections_file();
    let mut runner = FakeRunner::default()
        .queue_preview(Ok(plan('a', '1')))
        .queue_preview(Ok(plan('a', '1')))
        .queue_write(Err(CommandError::new("BACKEND_FAILED")));
    let target = Target::NxmFomod {
        handle: handle.clone(),
        link: link.clone(),
        selections: file,
    };
    let error =
        run(&mut runner, &nxm, &game, target, Approvals::default()).expect_err("write failed");
    assert_eq!(error.code(), "BACKEND_FAILED");
    assert!(!path.exists());
    assert!(nxm.link(&handle).is_some());
    assert_eq!(runner.write_calls.len(), 1);
    assert_eq!(runner.fomod_files_exist, vec![true, true, true]);

    nxm.note_review(&handle, &id('1'));
    let displayed = nxm.reviewed_identity(&handle);
    let mut runner = FakeRunner::default()
        .queue_preview(Ok(plan('a', '1')))
        .queue_preview(Ok(plan('a', '1')))
        .queue_write(Err(CommandError::new("BACKEND_FAILED")));
    let target = Target::NxmDirect {
        handle: handle.clone(),
        link: link.clone(),
        displayed,
    };
    let error =
        run(&mut runner, &nxm, &game, target, Approvals::default()).expect_err("write failed");
    assert_eq!(error.code(), "BACKEND_FAILED");
    assert!(nxm.link(&handle).is_some());
    assert_eq!(runner.write_calls.len(), 1);

    let mut runner = FakeRunner::default()
        .queue_review(Ok(archive_review(&game, plan('a', '1'))))
        .queue_review(Ok(archive_review(&game, plan('a', '1'))))
        .queue_write(Err(CommandError::new("BACKEND_FAILED")));
    let target = Target::Archive {
        source: PathBuf::from(r"C:\m.zip"),
    };
    let error =
        run(&mut runner, &nxm, &game, target, Approvals::default()).expect_err("write failed");
    assert_eq!(error.code(), "BACKEND_FAILED");
    assert_eq!(runner.write_calls.len(), 1);
}

#[test]
fn nxm_fomod_write_error_keeps_the_link_secret_out_of_the_error() {
    let game = game();
    let link = LINK.to_string();
    let nxm = NxmLinks::default();
    let handle = nxm.receive(&link).expect("handle");
    let (file, path) = selections_file();
    let mut runner = FakeRunner::default()
        .queue_preview(Ok(plan('a', '1')))
        .queue_preview(Ok(plan('a', '1')))
        .queue_write(Err(CommandError::new("CONFLICT")));
    let target = Target::NxmFomod {
        handle: handle.clone(),
        link: link.clone(),
        selections: file,
    };
    let error =
        run(&mut runner, &nxm, &game, target, Approvals::default()).expect_err("write failed");
    assert_eq!(error.code(), "CONFLICT");
    assert_clean(&error);
    assert!(runner.write_calls[0].iter().any(|arg| arg == &link));
    assert!(nxm.link(&handle).is_some());
    assert!(!path.exists());
}

#[test]
fn cancellation_stops_nxm_direct_before_the_write_at_every_check() {
    let game = game();
    let link = LINK.to_string();
    let nxm = NxmLinks::default();
    let handle = nxm.receive(&link).expect("handle");
    nxm.note_review(&handle, &id('1'));
    let displayed = nxm.reviewed_identity(&handle);
    let mut baseline = FakeRunner::default()
        .queue_preview(Ok(plan('a', '1')))
        .queue_preview(Ok(plan('a', '1')))
        .queue_write(Ok(json!({"ok": true})));
    let target = Target::NxmDirect {
        handle,
        link: link.clone(),
        displayed: displayed.clone(),
    };
    run(&mut baseline, &nxm, &game, target, Approvals::default()).expect("baseline");
    assert!(baseline.checks >= 4);
    assert!(nxm.link("nxm-1").is_none());
    for check in 1..=baseline.checks {
        let handle = nxm.receive(&link).expect("handle");
        nxm.note_review(&handle, &id('1'));
        let displayed = nxm.reviewed_identity(&handle);
        let mut runner = FakeRunner::default()
            .queue_preview(Ok(plan('a', '1')))
            .queue_preview(Ok(plan('a', '1')))
            .queue_write(Ok(json!({"ok": true})))
            .cancel_at(check);
        let target = Target::NxmDirect {
            handle: handle.clone(),
            link: link.clone(),
            displayed,
        };
        let error = run(&mut runner, &nxm, &game, target, Approvals::default())
            .expect_err("cancelled run must not write");
        assert_eq!(error, CommandError::cancelled());
        assert!(runner.write_calls.is_empty());
        assert!(nxm.link(&handle).is_some(), "check {check}");
        nxm.remove(&handle);
    }
}

#[test]
fn cancellation_cleans_up_selections_and_keeps_nxm_handles() {
    let game = game();
    let link = LINK.to_string();
    let nxm = NxmLinks::default();
    for check in 1..=3 {
        let (file, path) = selections_file();
        let mut runner = FakeRunner::default()
            .queue_preview(Ok(plan('a', '1')))
            .queue_preview(Ok(plan('a', '1')))
            .queue_write(Ok(json!({"ok": true})))
            .cancel_at(check);
        let target = Target::LocalFomod {
            archive: PathBuf::from(r"C:\m.zip"),
            selections: file,
        };
        let error = run(&mut runner, &nxm, &game, target, Approvals::default())
            .expect_err("local fomod cancelled");
        assert_eq!(error, CommandError::cancelled());
        assert!(runner.write_calls.is_empty());
        assert!(!path.exists(), "check {check}");

        let handle = nxm.receive(&link).expect("handle");
        let (file, path) = selections_file();
        let mut runner = FakeRunner::default()
            .queue_preview(Ok(plan('a', '1')))
            .queue_preview(Ok(plan('a', '1')))
            .queue_write(Ok(json!({"ok": true})))
            .cancel_at(check);
        let target = Target::NxmFomod {
            handle: handle.clone(),
            link: link.clone(),
            selections: file,
        };
        let error = run(&mut runner, &nxm, &game, target, Approvals::default())
            .expect_err("nxm fomod cancelled");
        assert_eq!(error, CommandError::cancelled());
        assert!(runner.write_calls.is_empty());
        assert!(!path.exists(), "check {check}");
        assert!(nxm.link(&handle).is_some(), "check {check}");
        nxm.remove(&handle);
    }
}

#[test]
fn cancellation_stops_archive_before_the_write() {
    let game = game();
    let nxm = NxmLinks::default();
    let handle = nxm.receive(LINK).expect("handle");
    nxm.note_review(&handle, &id('1'));
    let displayed = nxm.reviewed_identity(&handle);
    let mut baseline = FakeRunner::default()
        .queue_preview(Ok(plan('a', '1')))
        .queue_preview(Ok(plan('a', '1')))
        .queue_write(Ok(json!({"ok": true})));
    let target = Target::NxmDirect {
        handle,
        link: LINK.into(),
        displayed,
    };
    run(&mut baseline, &nxm, &game, target, Approvals::default()).expect("baseline");
    for check in 1..=baseline.checks {
        let mut runner = FakeRunner::default()
            .queue_review(Ok(archive_review(&game, plan('a', '1'))))
            .queue_review(Ok(archive_review(&game, plan('a', '1'))))
            .queue_write(Ok(json!({"ok": true})))
            .cancel_at(check);
        let target = Target::Archive {
            source: PathBuf::from(r"C:\m.zip"),
        };
        let error = run(&mut runner, &nxm, &game, target, Approvals::default())
            .expect_err("cancelled archive must not write");
        assert_eq!(error, CommandError::cancelled());
        assert!(runner.write_calls.is_empty());
    }
}
