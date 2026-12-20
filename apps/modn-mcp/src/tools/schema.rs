use serde_json::{json, Map, Value};

#[derive(Clone, Copy)]
pub(crate) enum Field {
    String,
    Approved,
    ArchiveList,
}

impl Field {
    fn schema(self) -> Value {
        match self {
            Self::String => json!({
                "type": "string",
                "minLength": 1,
                "maxLength": 4096
            }),
            Self::Approved => json!({
                "type": "boolean",
                "const": true
            }),
            Self::ArchiveList => {
                let string = Self::String.schema();
                json!({
                    "type": "array",
                    "items": string,
                    "maxItems": 8
                })
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct InputSchema {
    game: bool,
    properties: &'static [(&'static str, Field)],
    required: &'static [&'static str],
}

impl InputSchema {
    pub(crate) const fn object(
        properties: &'static [(&'static str, Field)],
        required: &'static [&'static str],
    ) -> Self {
        Self {
            game: false,
            properties,
            required,
        }
    }

    pub(crate) const fn game(
        properties: &'static [(&'static str, Field)],
        required: &'static [&'static str],
    ) -> Self {
        Self {
            game: true,
            properties,
            required,
        }
    }

    pub(crate) fn schema(self) -> Value {
        let mut properties = Map::new();
        if self.game {
            properties.insert("game_path".into(), Field::String.schema());
            properties.insert("game_id".into(), Field::String.schema());
        }
        for (name, field) in self.properties {
            properties.insert((*name).into(), field.schema());
        }
        let mut required: Vec<&str> = Vec::new();
        if self.game {
            required.extend(["game_path", "game_id"]);
        }
        required.extend(self.required);
        json!({
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false
        })
    }
}
