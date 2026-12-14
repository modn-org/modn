pub(super) struct SheetFacts {
    pub(super) rules: Vec<RuleFacts>,
}

impl SheetFacts {
    #[must_use]
    pub(super) fn new(rules: Vec<RuleFacts>) -> Self {
        Self { rules }
    }
}

pub(super) enum RuleFacts {
    Style(StyleFacts),
    Media(MediaFacts),
    FontFace(FontFaceFacts),
    Unsupported(UnsupportedFacts),
}

pub(super) struct StyleFacts {
    pub(super) selectors: Vec<String>,
    pub(super) declarations: Vec<DeclFacts>,
    pub(super) line: u32,
}

impl StyleFacts {
    #[must_use]
    pub(super) fn new(selectors: Vec<String>, declarations: Vec<DeclFacts>, line: u32) -> Self {
        Self {
            selectors,
            declarations,
            line,
        }
    }
}

pub(super) struct MediaFacts {
    pub(super) query: String,
    pub(super) rules: Vec<RuleFacts>,
    pub(super) line: u32,
}

impl MediaFacts {
    #[must_use]
    pub(super) fn new(query: impl Into<String>, rules: Vec<RuleFacts>, line: u32) -> Self {
        Self {
            query: query.into(),
            rules,
            line,
        }
    }
}

pub(super) struct FontFaceFacts {
    pub(super) declarations: Vec<DeclFacts>,
    pub(super) line: u32,
}

impl FontFaceFacts {
    #[must_use]
    pub(super) fn new(declarations: Vec<DeclFacts>, line: u32) -> Self {
        Self { declarations, line }
    }
}

pub(super) struct UnsupportedFacts {
    pub(super) at_rule: String,
    pub(super) line: u32,
}

impl UnsupportedFacts {
    #[must_use]
    pub(super) fn new(at_rule: impl Into<String>, line: u32) -> Self {
        Self {
            at_rule: at_rule.into(),
            line,
        }
    }
}

pub(super) struct DeclFacts {
    pub(super) property: String,
    pub(super) value: String,
    pub(super) important: bool,
    pub(super) line: u32,
}

impl DeclFacts {
    #[must_use]
    pub(super) fn new(
        property: impl Into<String>,
        value: impl Into<String>,
        important: bool,
        line: u32,
    ) -> Self {
        Self {
            property: property.into(),
            value: value.into(),
            important,
            line,
        }
    }
}
