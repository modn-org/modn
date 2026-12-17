use super::{
    is_protected_class, is_protected_context_class, is_protected_reachable_attribute,
    is_stable_class, is_stable_data_attribute, PROTECTED_CLASS_PREFIXES, PROTECTED_CONTEXT_CLASSES,
    PROTECTED_REACHABLE_ATTRIBUTES, PROTECTED_REGION_ATTRIBUTE, STABLE_CLASSES,
    STABLE_CUSTOM_PROPERTIES, STABLE_DATA_ATTRIBUTES,
};

#[test]
fn hook_lists_are_not_empty() {
    for (name, list) in [
        ("STABLE_CLASSES", STABLE_CLASSES),
        ("STABLE_DATA_ATTRIBUTES", STABLE_DATA_ATTRIBUTES),
        ("STABLE_CUSTOM_PROPERTIES", STABLE_CUSTOM_PROPERTIES),
        ("PROTECTED_CLASS_PREFIXES", PROTECTED_CLASS_PREFIXES),
        ("PROTECTED_CONTEXT_CLASSES", PROTECTED_CONTEXT_CLASSES),
        (
            "PROTECTED_REACHABLE_ATTRIBUTES",
            PROTECTED_REACHABLE_ATTRIBUTES,
        ),
    ] {
        assert!(!list.is_empty(), "{name} must not be empty");
    }
}

#[test]
fn protected_context_classes_are_stable_classes() {
    for name in PROTECTED_CONTEXT_CLASSES {
        assert!(
            is_stable_class(name),
            "context class \"{name}\" must be a stable class"
        );
    }
}

#[test]
fn protected_reachable_attributes_are_stable_data_attributes() {
    for name in PROTECTED_REACHABLE_ATTRIBUTES {
        assert!(
            is_stable_data_attribute(name),
            "reachable attribute \"{name}\" must be a stable data attribute"
        );
    }
}

#[test]
fn the_generated_lists_are_sorted_and_unique() {
    for (name, list) in [
        ("STABLE_CLASSES", STABLE_CLASSES),
        ("STABLE_DATA_ATTRIBUTES", STABLE_DATA_ATTRIBUTES),
        ("STABLE_CUSTOM_PROPERTIES", STABLE_CUSTOM_PROPERTIES),
        ("PROTECTED_CONTEXT_CLASSES", PROTECTED_CONTEXT_CLASSES),
        (
            "PROTECTED_REACHABLE_ATTRIBUTES",
            PROTECTED_REACHABLE_ATTRIBUTES,
        ),
    ] {
        let mut sorted = list.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(list, sorted.as_slice(), "{name} must be sorted and unique");
    }
}

#[test]
fn helpers_recognise_only_listed_hooks() {
    assert!(is_stable_class("modn-card"));
    assert!(!is_stable_class("modn-missing"));
    assert!(!is_stable_class(".modn-card"));
    assert!(is_stable_data_attribute("data-theme"));
    assert!(!is_stable_data_attribute("[data-theme]"));
    assert!(!is_stable_data_attribute("data-missing"));
    assert!(is_protected_class("modn-review__status"));
    assert!(is_protected_class("modn-approval__button"));
    assert!(!is_protected_class("modn-card"));
    assert_eq!(PROTECTED_CLASS_PREFIXES, &["modn-review", "modn-approval"]);
    assert_eq!(PROTECTED_REGION_ATTRIBUTE, "data-modn-protected");
    assert!(is_protected_reachable_attribute("data-testid"));
    assert!(!is_protected_reachable_attribute("data-theme"));
    assert!(is_protected_context_class("modn-prompt"));
    assert!(!is_protected_context_class("modn-main"));
    assert!(!is_protected_context_class("modn-card"));
}
