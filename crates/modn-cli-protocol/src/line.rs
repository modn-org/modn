//! Splitting a stderr byte stream into lines and decoding each line as a
//! progress event or an error envelope.

use super::envelope::ErrorEnvelope;
use super::event::{parse_progress_line, ProgressEvent};
use serde_json::Value;

/// One decoded stderr line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecodedLine {
    /// A `--progress json` event.
    Progress(ProgressEvent),
    /// A structured CLI refusal.
    Error(ErrorEnvelope),
}

/// Decodes one stderr line.
///
/// A progress event wins over an error envelope, so a `result` event that
/// carries an error code stays a progress event. Returns `None` for empty,
/// malformed, or unrecognized lines.
#[must_use]
pub fn decode_line(line: &[u8]) -> Option<DecodedLine> {
    let text = String::from_utf8_lossy(line);
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(event) = parse_progress_line(text) {
        return Some(DecodedLine::Progress(event));
    }
    let value: Value = serde_json::from_str(text).ok()?;
    ErrorEnvelope::parse(&value).map(DecodedLine::Error)
}

/// One line (or one oversized line) cut from a byte stream by a
/// [`LineSplitter`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SplitLine {
    /// A complete line, without its newline or a trailing carriage return.
    Line(Vec<u8>),
    /// A line longer than the splitter limit. The line is dropped and
    /// splitting resumes at the next newline.
    Oversized,
}

/// Splits a byte stream into lines of at most `limit` bytes, across
/// arbitrarily chunked feeds.
///
/// A line longer than the limit yields one [`SplitLine::Oversized`] and is
/// discarded up to and including its newline; later lines are unaffected.
pub struct LineSplitter {
    limit: usize,
    buffer: Vec<u8>,
    discarding: bool,
}

impl LineSplitter {
    /// Creates a splitter that keeps lines of at most `limit` bytes,
    /// excluding the newline.
    #[must_use]
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            buffer: Vec::new(),
            discarding: false,
        }
    }

    /// Feeds one chunk and returns every line the chunk completes.
    #[must_use]
    pub fn feed(&mut self, chunk: &[u8]) -> Vec<SplitLine> {
        let mut lines = Vec::new();
        let mut rest = chunk;
        loop {
            if self.discarding {
                match rest.iter().position(|byte| *byte == b'\n') {
                    Some(index) => {
                        self.discarding = false;
                        rest = &rest[index + 1..];
                    }
                    None => break,
                }
                continue;
            }
            match rest.iter().position(|byte| *byte == b'\n') {
                Some(index) => {
                    let segment = &rest[..index];
                    if self.buffer.len() + segment.len() > self.limit {
                        self.buffer.clear();
                        lines.push(SplitLine::Oversized);
                    } else {
                        self.buffer.extend_from_slice(segment);
                        lines.push(SplitLine::Line(take_line(&mut self.buffer)));
                    }
                    rest = &rest[index + 1..];
                }
                None => {
                    if self.buffer.len() + rest.len() > self.limit {
                        self.buffer.clear();
                        self.discarding = true;
                        lines.push(SplitLine::Oversized);
                    } else {
                        self.buffer.extend_from_slice(rest);
                    }
                    break;
                }
            }
        }
        lines
    }

    /// Flushes a final unterminated line at end of stream.
    ///
    /// Returns `None` when nothing is buffered or when the buffered text is
    /// the remainder of an oversized line.
    pub fn finish(&mut self) -> Option<Vec<u8>> {
        if self.discarding {
            self.discarding = false;
            return None;
        }
        if self.buffer.is_empty() {
            return None;
        }
        Some(take_line(&mut self.buffer))
    }
}

fn take_line(buffer: &mut Vec<u8>) -> Vec<u8> {
    let mut line = std::mem::take(buffer);
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Outcome;

    #[test]
    fn lines_split_across_chunks_without_newlines() {
        let mut splitter = LineSplitter::new(1024);
        assert!(splitter.feed(b"{\"phase\":\"re").is_empty());
        assert_eq!(
            splitter.feed(b"solve\"}\n{\"phase\":\"commit\"}\n"),
            vec![
                SplitLine::Line(br#"{"phase":"resolve"}"#.to_vec()),
                SplitLine::Line(br#"{"phase":"commit"}"#.to_vec()),
            ]
        );
        assert_eq!(splitter.finish(), None, "nothing is left buffered");
    }

    #[test]
    fn carriage_returns_and_empty_lines_are_handled() {
        let mut splitter = LineSplitter::new(1024);
        assert_eq!(
            splitter.feed(b"\r\nfirst\r\n\nlast\r"),
            vec![
                SplitLine::Line(Vec::new()),
                SplitLine::Line(b"first".to_vec()),
                SplitLine::Line(Vec::new()),
            ]
        );
        assert_eq!(splitter.finish(), Some(b"last".to_vec()));
    }

    #[test]
    fn a_line_at_the_limit_passes_and_one_over_is_oversized() {
        let mut splitter = LineSplitter::new(4);
        assert_eq!(
            splitter.feed(b"1234\n12345\nok\n"),
            vec![
                SplitLine::Line(b"1234".to_vec()),
                SplitLine::Oversized,
                SplitLine::Line(b"ok".to_vec()),
            ],
            "an oversized line must not swallow the lines after it"
        );
    }

    #[test]
    fn an_oversized_line_spanning_chunks_resumes_at_its_newline() {
        let mut splitter = LineSplitter::new(4);
        assert_eq!(splitter.feed(b"12345"), vec![SplitLine::Oversized]);
        assert!(splitter.feed(b"678").is_empty(), "the rest is discarded");
        assert_eq!(
            splitter.feed(b"9\nok\n"),
            vec![SplitLine::Line(b"ok".to_vec())]
        );
    }

    #[test]
    fn finish_drops_an_unterminated_oversized_remainder() {
        let mut splitter = LineSplitter::new(4);
        assert_eq!(splitter.feed(b"123456"), vec![SplitLine::Oversized]);
        assert_eq!(
            splitter.finish(),
            None,
            "a discarded remainder is not a line"
        );

        let mut splitter = LineSplitter::new(4);
        assert!(splitter.feed(b"abc").is_empty());
        assert_eq!(splitter.finish(), Some(b"abc".to_vec()));
    }

    #[test]
    fn decode_line_prefers_progress_over_envelope() {
        assert_eq!(
            decode_line(br#"{"phase":"commit","package":"main/game/mod"}"#),
            Some(DecodedLine::Progress(ProgressEvent::Commit {
                package: Some("main/game/mod".to_owned()),
            }))
        );
        assert_eq!(
            decode_line(br#"{"phase":"result","outcome":"failed","error":"PLAN_BLOCKED"}"#),
            Some(DecodedLine::Progress(ProgressEvent::Result {
                outcome: Outcome::Failed,
                error: Some("PLAN_BLOCKED".to_owned()),
            })),
            "a result event carrying a code stays a progress event"
        );
        assert_eq!(
            decode_line(br#"{"error":"PLAN_BLOCKED","message":"blocked"}"#),
            Some(DecodedLine::Error(ErrorEnvelope {
                code: "PLAN_BLOCKED".to_owned(),
                approval: None,
                diagnostics: Vec::new(),
            }))
        );
    }

    #[test]
    fn decode_line_rejects_malformed_and_empty_lines() {
        for line in [
            &b""[..],
            b"  \r",
            b"not JSON",
            br#"{"phase":"unknown"}"#,
            br#"{"phase":"download"}"#,
            br#"{"error":"lowercase"}"#,
            b"\xff\xfe garbage",
        ] {
            assert!(
                decode_line(line).is_none(),
                "line must not decode: {}",
                String::from_utf8_lossy(line)
            );
        }
    }
}
