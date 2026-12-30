/// Stable `.modn-*` class names, without the leading `.`.
pub const STABLE_CLASSES: &[&str] = &[
    "modn-actions",
    "modn-app",
    "modn-approval",
    "modn-approval__actions",
    "modn-approval__button",
    "modn-approval__button--quiet",
    "modn-approval__list",
    "modn-approval__path",
    "modn-approval__question",
    "modn-button",
    "modn-button--danger",
    "modn-button--quiet",
    "modn-button--secondary",
    "modn-card",
    "modn-card--empty",
    "modn-collection",
    "modn-collection__art",
    "modn-collection__header",
    "modn-collection__media",
    "modn-collections",
    "modn-collections__item",
    "modn-collections__list",
    "modn-collections__text",
    "modn-details",
    "modn-details__about",
    "modn-details__actions",
    "modn-details__back",
    "modn-details__bar",
    "modn-details__description",
    "modn-details__fact",
    "modn-details__facts",
    "modn-details__footer",
    "modn-details__gallery",
    "modn-details__header",
    "modn-details__heading",
    "modn-details__homepage",
    "modn-details__image",
    "modn-details__layout",
    "modn-details__main",
    "modn-details__media",
    "modn-details__meta",
    "modn-details__panel",
    "modn-details__related",
    "modn-details__related-item",
    "modn-details__related-list",
    "modn-details__requirements",
    "modn-details__sections",
    "modn-details__side",
    "modn-details__stage",
    "modn-details__stage--empty",
    "modn-details__state",
    "modn-details__summary",
    "modn-details__tab",
    "modn-details__tabs",
    "modn-details__thumb",
    "modn-details__thumb--current",
    "modn-details__title",
    "modn-details__titles",
    "modn-empty",
    "modn-files",
    "modn-files__blocker",
    "modn-files__path",
    "modn-files__row",
    "modn-fomod",
    "modn-fomod__group",
    "modn-fomod__option",
    "modn-fomod__problems",
    "modn-fomod__steps",
    "modn-game-card",
    "modn-game-card__badge",
    "modn-game-card__body",
    "modn-game-card__error",
    "modn-game-card__hint",
    "modn-game-card__initials",
    "modn-game-card__media",
    "modn-game-card__meta",
    "modn-game-card__path",
    "modn-game-card__remove",
    "modn-game-card__surface",
    "modn-game-card__title",
    "modn-grid",
    "modn-history",
    "modn-history__entry",
    "modn-history__label",
    "modn-home__actions",
    "modn-home__empty",
    "modn-home__grid",
    "modn-home__setting",
    "modn-home__toggle",
    "modn-input",
    "modn-library",
    "modn-library__actions",
    "modn-library__count",
    "modn-library__empty",
    "modn-library__grid",
    "modn-library__hero",
    "modn-library__installation",
    "modn-library__label",
    "modn-library__listing",
    "modn-library__nav",
    "modn-library__nav-link",
    "modn-library__nav-link--current",
    "modn-library__nav-list",
    "modn-library__page",
    "modn-library__page-title",
    "modn-library__pager",
    "modn-library__pager-step",
    "modn-library__picker",
    "modn-library__results",
    "modn-library__row",
    "modn-library__row-arrow",
    "modn-library__row-head",
    "modn-library__row-title",
    "modn-library__row-track",
    "modn-library__rows",
    "modn-library__search",
    "modn-library__sidebar",
    "modn-library__stat",
    "modn-library__stat-count",
    "modn-library__stat-label",
    "modn-library__summary",
    "modn-library__tag",
    "modn-library__tag-count",
    "modn-library__tag-list",
    "modn-library__tags",
    "modn-library__title",
    "modn-library__toolbar",
    "modn-link",
    "modn-list",
    "modn-main",
    "modn-menu",
    "modn-menu__item",
    "modn-muted",
    "modn-op",
    "modn-op__bar",
    "modn-op__button",
    "modn-op__progress",
    "modn-prompt",
    "modn-rail",
    "modn-rail__link",
    "modn-recent",
    "modn-recent__entry",
    "modn-recent__menu",
    "modn-recent__text",
    "modn-review",
    "modn-review__approval",
    "modn-review__blocker",
    "modn-review__body",
    "modn-review__close",
    "modn-review__list",
    "modn-review__muted",
    "modn-review__path",
    "modn-review__row",
    "modn-review__status",
    "modn-review__status--error",
    "modn-review__summary",
    "modn-review__tag",
    "modn-row",
    "modn-row-card",
    "modn-row-card__art",
    "modn-row-card__link",
    "modn-row-card__name",
    "modn-row-card__note",
    "modn-row__text",
    "modn-select",
    "modn-status",
    "modn-status--error",
    "modn-suggestion",
    "modn-suggestion__item",
    "modn-suggestion__list",
    "modn-tab",
    "modn-tab--active",
    "modn-tabs",
    "modn-tag",
    "modn-theme-actions",
    "modn-theme-appearance",
    "modn-theme-button",
    "modn-theme-control",
    "modn-theme-current",
    "modn-theme-diagnostic",
    "modn-theme-diagnostics",
    "modn-theme-item",
    "modn-theme-list",
    "modn-theme-mark",
    "modn-theme-name",
    "modn-theme-panel",
    "modn-theme-pick",
    "modn-theme-pick--chosen",
    "modn-theme-select",
    "modn-theme-shell",
    "modn-theme-source",
    "modn-theme-status",
    "modn-theme-variant",
    "modn-tile",
    "modn-tile__actions",
    "modn-tile__art",
    "modn-tile__body",
    "modn-tile__image",
    "modn-tile__initials",
    "modn-tile__name",
    "modn-tile__state",
    "modn-tile__tags",
    "modn-tile__warning",
    "modn-toast",
    "modn-toast__action",
    "modn-toast__message",
    "modn-toasts",
    "modn-view",
    "modn-view__header",
];

/// Stable `data-*` attribute names, without the brackets.
pub const STABLE_DATA_ATTRIBUTES: &[&str] = &[
    "data-busy",
    "data-code",
    "data-game-id",
    "data-installed",
    "data-mod-id",
    "data-modn-protected",
    "data-operation",
    "data-operation-id",
    "data-path",
    "data-state",
    "data-testid",
    "data-theme",
];

/// Stable `--modn-*` custom property names.
pub const STABLE_CUSTOM_PROPERTIES: &[&str] = &[
    "--modn-color-border",
    "--modn-color-danger",
    "--modn-color-on-primary",
    "--modn-color-primary",
    "--modn-color-primary-hover",
    "--modn-color-success",
    "--modn-color-surface",
    "--modn-color-surface-raised",
    "--modn-color-text",
    "--modn-color-text-muted",
    "--modn-font-body",
    "--modn-font-heading",
    "--modn-font-line-body-l",
    "--modn-font-line-body-m",
    "--modn-font-line-body-s",
    "--modn-font-line-display",
    "--modn-font-line-heading-l",
    "--modn-font-line-heading-m",
    "--modn-font-line-heading-s",
    "--modn-font-line-label-m",
    "--modn-font-line-label-s",
    "--modn-font-size-body-l",
    "--modn-font-size-body-m",
    "--modn-font-size-body-s",
    "--modn-font-size-display",
    "--modn-font-size-heading-l",
    "--modn-font-size-heading-m",
    "--modn-font-size-heading-s",
    "--modn-font-size-label-m",
    "--modn-font-size-label-s",
    "--modn-opacity-disabled",
    "--modn-radius-l",
    "--modn-radius-m",
    "--modn-radius-s",
    "--modn-space-2xl",
    "--modn-space-2xs",
    "--modn-space-3xl",
    "--modn-space-4xl",
    "--modn-space-l",
    "--modn-space-m",
    "--modn-space-s",
    "--modn-space-xl",
    "--modn-space-xs",
];

/// Protected region class prefixes, without the leading `.`.
pub const PROTECTED_CLASS_PREFIXES: &[&str] = &["modn-review", "modn-approval"];

/// The attribute that marks a protected region.
pub const PROTECTED_REGION_ATTRIBUTE: &str = "data-modn-protected";

/// Stable data attributes that appear on an element inside a protected region.
///
/// `apps/modn-desktop/ui/js/details/plan.js` sets `data-operation`,
/// `data-testid` and `data-code` inside the install review.
/// `apps/modn-desktop/ui/js/library/ask.js` sets `data-testid` inside the
/// approval ask. A selector that names one of these attributes can reach a
/// protected element, so it is limited like a protected hook.
pub const PROTECTED_REACHABLE_ATTRIBUTES: &[&str] = &["data-code", "data-operation", "data-testid"];

/// Stable classes that hold a protected region.
///
/// `apps/modn-desktop/ui/js/prompt.js` builds the `.modn-prompt` modal layer
/// outside `.modn-app`. It holds the install review and every approval ask.
/// An effect such as `opacity: 0` on it reaches the regions, so it may change
/// colours and fonts only. No other stable class holds a protected region.
pub const PROTECTED_CONTEXT_CLASSES: &[&str] = &["modn-prompt"];

/// Return whether `name` is a stable class, without the leading `.`.
#[must_use]
pub fn is_stable_class(name: &str) -> bool {
    STABLE_CLASSES.contains(&name)
}

/// Return whether `name` is a stable data attribute, without brackets.
#[must_use]
pub fn is_stable_data_attribute(name: &str) -> bool {
    STABLE_DATA_ATTRIBUTES.contains(&name)
}

/// Return whether `name` is a protected class, without the leading `.`.
#[must_use]
pub fn is_protected_class(name: &str) -> bool {
    PROTECTED_CLASS_PREFIXES
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

#[must_use]
pub fn is_protected_reachable_attribute(name: &str) -> bool {
    PROTECTED_REACHABLE_ATTRIBUTES.contains(&name)
}

#[must_use]
pub fn is_protected_context_class(name: &str) -> bool {
    PROTECTED_CONTEXT_CLASSES.contains(&name)
}

#[cfg(test)]
#[path = "hooks_tests.rs"]
mod tests;
