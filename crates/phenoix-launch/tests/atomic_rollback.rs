use phenoix_launch::run_transaction;
use std::sync::{Arc, Mutex};

#[test]
fn third_feature_failure_restores_first_two_byte_for_byte() {
    let first = Arc::new(Mutex::new(b"first-original".to_vec()));
    let second = Arc::new(Mutex::new(b"second-original".to_vec()));
    let first_before = first.lock().expect("first lock").clone();
    let second_before = second.lock().expect("second lock").clone();

    let result: Result<(), &'static str> = run_transaction(|journal| {
        let first_target = Arc::clone(&first);
        let first_backup = first_before.clone();
        journal.register(move || {
            *first_target.lock().expect("first rollback lock") = first_backup;
        });
        *first.lock().expect("first mutation lock") = b"feature-one".to_vec();

        let second_target = Arc::clone(&second);
        let second_backup = second_before.clone();
        journal.register(move || {
            *second_target.lock().expect("second rollback lock") = second_backup;
        });
        *second.lock().expect("second mutation lock") = b"feature-two".to_vec();

        // Built-in feature #3 fails after features #1 and #2 have changed state.
        Err("injected feature 3 failure")
    });

    assert_eq!(result, Err("injected feature 3 failure"));
    assert_eq!(*first.lock().expect("first final lock"), first_before);
    assert_eq!(*second.lock().expect("second final lock"), second_before);
}
