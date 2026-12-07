use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(tag = "phase", rename_all = "snake_case")]
enum Event {
    Resolve,
    Download {
        #[serde(default)]
        package: Option<String>,
        bytes: u64,
        total: Option<u64>,
    },
    Extract {
        #[serde(default)]
        package: Option<String>,
    },
    Stage {
        #[serde(default)]
        package: Option<String>,
    },
    Commit {
        #[serde(default)]
        package: Option<String>,
    },
    Result {
        outcome: Outcome,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    Progress,
    Commit,
    Result,
}

pub struct Observation {
    pub kind: EventKind,
    pub notification: Option<Value>,
}

pub struct Reporter {
    token: Option<Value>,
    base: u64,
    last: u64,
    committed: bool,
    cancelled: bool,
    finished: bool,
}

impl Reporter {
    pub fn new(token: Option<Value>) -> Self {
        Self {
            token,
            base: 0,
            last: 0,
            committed: false,
            cancelled: false,
            finished: false,
        }
    }

    pub fn is_committed(&self) -> bool {
        self.committed
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled
    }

    pub fn observe(&mut self, line: &str) -> Option<Observation> {
        let event: Event = serde_json::from_str(line).ok()?;
        let kind = match &event {
            Event::Commit { .. } if !self.committed => {
                self.committed = true;
                EventKind::Commit
            }
            Event::Result { outcome } if !self.finished => {
                self.finished = true;
                if matches!(outcome, Outcome::Cancelled) {
                    self.cancelled = true;
                }
                EventKind::Result
            }
            _ => EventKind::Progress,
        };
        let (progress, total) = self.advance(&event);
        let message = message(&event);
        let notification = self.token.clone().map(|token| {
            let mut params = json!({
                "progressToken": token,
                "progress": progress,
                "message": message,
            });
            if let Some(total) = total {
                params["total"] = json!(total);
            }
            json!({
                "jsonrpc": "2.0",
                "method": "notifications/progress",
                "params": params,
            })
        });
        Some(Observation { kind, notification })
    }

    #[cfg(test)]
    pub fn event(&mut self, line: &str) -> Option<Value> {
        self.observe(line)
            .and_then(|observation| observation.notification)
    }

    fn advance(&mut self, event: &Event) -> (u64, Option<u64>) {
        match event {
            Event::Download { bytes, total, .. } => {
                let progress = (self.base + bytes).max(self.last + 1);
                let total = total
                    .and_then(|value| self.base.checked_add(value))
                    .filter(|value| *value >= progress);
                self.last = progress;
                (progress, total)
            }
            _ => {
                self.base = self.last;
                self.last += 1;
                (self.last, None)
            }
        }
    }
}

fn message(event: &Event) -> String {
    let named = |verb: &str, package: &Option<String>| match package {
        Some(package) => format!("{verb} {package}"),
        None => verb.to_owned(),
    };
    match event {
        Event::Resolve => "resolving".to_owned(),
        Event::Download { package, .. } => named("downloading", package),
        Event::Extract { package } => named("extracting", package),
        Event::Stage { package } => named("staging", package),
        Event::Commit { package } => named("committing", package),
        Event::Result { outcome } => match outcome {
            Outcome::Succeeded => "succeeded".to_owned(),
            Outcome::Failed => "failed".to_owned(),
            Outcome::Cancelled => "cancelled".to_owned(),
        },
    }
}
