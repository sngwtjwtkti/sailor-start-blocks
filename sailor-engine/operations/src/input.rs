//! UTF-8-safe editing and platform-supplied composition; no synthetic IME candidates.
use crate::{Error, Result};
use std::collections::BTreeMap;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Default, Clone)]
pub struct TextInput {
    pub text: String,
    pub preedit: String,
    /// Platform cursor is a UTF-8 byte range within preedit, not a character index.
    pub composition_cursor: Option<(usize, usize)>,
    cursor: usize,
    focused: bool,
    composing: bool,
    max_graphemes: usize,
}
impl TextInput {
    pub fn new(max_graphemes: usize) -> Self { Self { max_graphemes, ..Self::default() } }
    pub fn focus(&mut self, focused: bool) {
        self.focused = focused;
        if !focused { self.cancel(); }
    }
    pub fn captures_gameplay(&self) -> bool { self.focused }
    pub fn composing(&self) -> bool { self.composing }
    pub fn cancel(&mut self) { self.preedit.clear(); self.composition_cursor = None; self.composing = false; }
    pub fn preedit(&mut self, text: &str, cursor: Option<(usize, usize)>) -> Result<()> {
        if !self.focused { return Err(Error::Denied); }
        if text.len() > 65536 || cursor.is_some_and(|(a,b)| a > b || b > text.len() || !text.is_char_boundary(a) || !text.is_char_boundary(b)) {
            return Err(Error::Invalid("composition cursor or length".into()));
        }
        self.preedit = text.to_owned(); self.composition_cursor = cursor; self.composing = !text.is_empty(); Ok(())
    }
    pub fn commit(&mut self, text: &str) -> Result<()> {
        if !self.focused { return Err(Error::Denied); }
        if text.len() > 65536 || text.chars().any(|c| c.is_control()) { return Err(Error::Invalid("text input".into())); }
        let mut next = self.text.clone(); next.insert_str(self.cursor, text);
        if next.graphemes(true).count() > self.max_graphemes { return Err(Error::Invalid("text length".into())); }
        self.text = next; self.cursor += text.len(); self.cancel(); Ok(())
    }
    /// Keyboard text must not duplicate an IME commit.
    pub fn keyboard_text(&mut self, text: &str) -> Result<()> {
        if self.composing { return Ok(()); } self.commit(text)
    }
    pub fn backspace(&mut self) {
        if !self.focused || self.composing { return; }
        if let Some((start,_)) = self.text[..self.cursor].grapheme_indices(true).next_back() {
            self.text.replace_range(start..self.cursor, ""); self.cursor = start;
        }
    }
    pub fn move_cursor(&mut self, right: bool) {
        if self.composing { return; }
        self.cursor = if right {
            self.text[self.cursor..].graphemes(true).next().map_or(self.cursor, |g| self.cursor + g.len())
        } else { self.text[..self.cursor].grapheme_indices(true).next_back().map_or(0, |(i,_)| i) };
    }
}

#[derive(Debug, Default)]
pub struct KeyLabels { observed: BTreeMap<String, String> }
impl KeyLabels {
    /// Physical action binding stays stable; the OS logical key supplies its label.
    pub fn observe(&mut self, physical: &str, logical: &str) {
        if !logical.is_empty() && logical.len() <= 64 && !logical.chars().any(|c| c.is_control()) {
            self.observed.insert(physical.to_owned(), logical.to_owned());
        }
    }
    pub fn label(&self, physical: &str) -> Option<&str> { self.observed.get(physical).map(String::as_str) }
    /// Call when the host reports a keyboard-layout change.
    pub fn invalidate(&mut self) { self.observed.clear(); }
}