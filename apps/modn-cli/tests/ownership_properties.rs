#[path = "support/main_bucket.rs"]
mod main_bucket;
#[path = "ownership/model.rs"]
mod model;

use model::{case, ownership_case, Case, Observed};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed, TestCaseError, TestError, TestRunner};

const FIXED_SEED: u64 = 0x6f77_6e65;

type ChunkOutcome = (usize, usize, Option<(usize, String, Case)>);

fn config(default_cases: u32) -> Config {
    let mut config = Config::default();
    if std::env::var_os("PROPTEST_CASES").is_none() {
        config.cases = default_cases;
    }
    if std::env::var_os("PROPTEST_RNG_SEED").is_none() {
        config.rng_seed = RngSeed::Fixed(FIXED_SEED);
    }
    config.failure_persistence = None;
    config.max_shrink_iters = 64;
    config
}

fn run_cases(
    default_cases: u32,
    check: impl Fn(&Observed) -> Result<(), TestCaseError> + Sync,
) -> (usize, usize) {
    let collected = std::cell::RefCell::new(Vec::new());
    let mut runner = TestRunner::new(config(default_cases));
    match runner.run(&case(), |case| {
        collected.borrow_mut().push(case.clone());
        Ok(())
    }) {
        Ok(()) => {}
        Err(TestError::Fail(reason, case)) => {
            panic!("{reason}\ncounterexample: {case:#?}")
        }
        Err(TestError::Abort(reason)) => panic!("aborted: {reason}"),
    }
    let generated = collected.into_inner();
    let threads = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .min(4)
        .min(generated.len().max(1));
    let chunk_size = generated.len().div_ceil(threads.max(1)).max(1);
    let results: Vec<ChunkOutcome> = std::thread::scope(|scope| {
        let handles: Vec<_> = generated
            .chunks(chunk_size)
            .enumerate()
            .map(|(chunk_index, chunk)| {
                let check = &check;
                scope.spawn(move || {
                    let (mut installs, mut switches) = (0usize, 0usize);
                    let mut failure = None;
                    for (offset, case) in chunk.iter().enumerate() {
                        let index = chunk_index * chunk_size + offset;
                        let mut observed = Observed::default();
                        let outcome =
                            ownership_case(case, &mut observed).and_then(|()| check(&observed));
                        match outcome {
                            Ok(()) => {
                                installs += observed.installs;
                                switches += observed.switches;
                            }
                            Err(error) => {
                                failure = Some((index, error.to_string(), case.clone()));
                                break;
                            }
                        }
                    }
                    (installs, switches, failure)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| match handle.join() {
                Ok(result) => result,
                Err(payload) => std::panic::resume_unwind(payload),
            })
            .collect()
    });
    let (mut installs, mut switches) = (0usize, 0usize);
    let mut first_failure: Option<(usize, String, Case)> = None;
    for (chunk_installs, chunk_switches, failure) in results {
        installs += chunk_installs;
        switches += chunk_switches;
        if let Some(failure) = failure {
            let earlier = first_failure
                .as_ref()
                .is_none_or(|current| failure.0 < current.0);
            if earlier {
                first_failure = Some(failure);
            }
        }
    }
    if let Some((_, reason, case)) = first_failure {
        panic!("{reason}\ncounterexample: {case:#?}");
    }
    (installs, switches)
}

#[test]
fn dry_run_install_and_uninstall_keep_ownership_promises() {
    let (installs, switches) = run_cases(64, |observed| {
        prop_assert!(
            observed.reviewable_install_failed.is_empty(),
            "reviewable dry run, failed install: {:?}",
            observed.reviewable_install_failed
        );
        Ok(())
    });
    println!(
        "ownership: {installs} approved installs, {switches} profile switch round trips checked"
    );
    assert!(installs >= 5, "too few approved installs: {installs}");
    assert!(
        switches >= 3,
        "too few profile switch round trips: {switches}"
    );
}

#[test]
fn single_component_destination_plans_installs_and_uninstalls() {
    let case = Case {
        user_files: Vec::new(),
        first: vec!["single.lua".into(), "Mods/inner.lua".into()],
        second: Vec::new(),
    };
    let mut observed = Observed::default();
    let result = ownership_case(&case, &mut observed);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(observed.installs, 1);
}

#[cfg(target_os = "linux")]
#[test]
fn a_claim_under_another_spelling_blocks_the_dry_run() {
    let case = Case {
        user_files: Vec::new(),
        first: vec!["single.lua".into()],
        second: vec!["Single.LUA".into()],
    };
    let mut observed = Observed::default();
    let result = ownership_case(&case, &mut observed);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(observed.installs, 1);
}

#[test]
#[ignore = "full 256-case run belongs to verify-ownership (--include-ignored)"]
fn reviewable_dry_run_predicts_the_install() {
    let (installs, _) = run_cases(256, |observed| {
        prop_assert!(
            observed.reviewable_install_failed.is_empty(),
            "reviewable dry run, failed install: {:?}",
            observed.reviewable_install_failed
        );
        Ok(())
    });
    println!("preview agreement: {installs} approved installs checked");
    assert!(installs >= 5, "too few approved installs: {installs}");
}
