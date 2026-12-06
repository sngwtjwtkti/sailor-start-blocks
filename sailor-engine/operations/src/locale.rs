//! CLDR-backed numbers/plurals and localized Chrono calendars. Unsupported locales fail explicitly.
use crate::{Error, Result};
use chrono::{DateTime, Locale as DateLocale, Utc};
use chrono_tz::Tz;
use intl_pluralrules::{PluralCategory, PluralRuleType, PluralRules};
use num_format::{Locale, ToFormattedString};
use unicode_bidi::BidiInfo;
use unicode_segmentation::UnicodeSegmentation;

pub struct LocaleRules { tag: String, numbers: Locale, plurals: PluralRules }
#[derive(Debug, Clone, Copy)]
pub enum UnitSystem { Metric, Us, Uk }
impl LocaleRules {
    pub fn new(tag: &str) -> Result<Self> {
        let id: unic_langid::LanguageIdentifier = tag.parse().map_err(|_| Error::Invalid("locale".into()))?;
        let numbers = Locale::from_name(&id.to_string()).or_else(|_| Locale::from_name(id.language.as_str()))
            .map_err(|_| Error::Unavailable(format!("number locale {tag}")))?;
        let plurals = PluralRules::create(id.clone(), PluralRuleType::CARDINAL)
            .or_else(|_| PluralRules::create(id.language.as_str().parse::<unic_langid::LanguageIdentifier>().unwrap(), PluralRuleType::CARDINAL))
            .map_err(|_| Error::Unavailable(format!("plural locale {tag}")))?;
        Ok(Self { tag: id.to_string(), numbers, plurals })
    }
    pub fn plural(&self, value: &str) -> Result<PluralCategory> {
        self.plurals.select(value).map_err(|_| Error::Invalid("plural operand".into()))
    }
    /// Exact scaled integer formatting avoids currency precision loss from floats.
    pub fn number(&self, scaled: i64, decimals: u8) -> Result<String> {
        if decimals > 9 { return Err(Error::Invalid("decimal precision".into())); }
        let scale = 10u64.pow(decimals as u32); let v = scaled.unsigned_abs();
        let mut s = (v/scale).to_formatted_string(&self.numbers);
        if decimals > 0 { s += self.numbers.decimal(); s += &format!("{:0width$}", v%scale, width=decimals as usize); }
        if scaled < 0 { s.insert_str(0,self.numbers.minus_sign()); }
        // CLDR's default Arabic/Persian numbering systems.
        if self.tag.starts_with("ar") || self.tag.starts_with("fa") {
            let zero = if self.tag.starts_with("fa") { '۰' } else { '٠' } as u32;
            s = s.chars().map(|c| c.to_digit(10).and_then(|d| char::from_u32(zero+d)).unwrap_or(c)).collect();
        }
        Ok(s)
    }
    pub fn date_time(&self, utc: DateTime<Utc>, zone: Tz) -> Result<String> {
        let name = self.tag.replace('-', "_");
        let locale: DateLocale = name.parse().map_err(|_| Error::Unavailable(format!("date locale {}", self.tag)))?;
        Ok(utc.with_timezone(&zone).format_localized("%x %X", locale).to_string())
    }
    pub fn units(&self) -> UnitSystem {
        // Region defaults; creators/players can explicitly override the returned system.
        if self.tag.ends_with("-US") || self.tag.ends_with("-LR") || self.tag.ends_with("-MM") { UnitSystem::Us }
        else if self.tag.ends_with("-GB") { UnitSystem::Uk } else { UnitSystem::Metric }
    }
    pub fn distance(&self, metres: f64, override_system: Option<UnitSystem>) -> Result<String> {
        if !metres.is_finite() || metres.abs() > 1e12 { return Err(Error::Invalid("distance".into())); }
        let (v,u) = match override_system.unwrap_or_else(|| self.units()) {
            UnitSystem::Metric if metres.abs() >= 1000.0 => (metres/1000.0,"km"),
            UnitSystem::Metric => (metres,"m"),
            _ if metres.abs() >= 1609.344 => (metres/1609.344,"mi"),
            _ => (metres/0.3048,"ft"),
        }; Ok(format!("{} {u}",self.number((v*10.0).round() as i64,1)?))
    }
    pub fn weight(&self, kg: f64, override_system: Option<UnitSystem>) -> Result<String> {
        if !kg.is_finite() || kg.abs() > 1e12 { return Err(Error::Invalid("weight".into())); }
        let (v,u) = match override_system.unwrap_or_else(|| self.units()) { UnitSystem::Metric => (kg,"kg"), _ => (kg/0.45359237,"lb") };
        Ok(format!("{} {u}",self.number((v*10.0).round() as i64,1)?))
    }
}
/// Keeps replacement tokens intact; layout engines still perform actual glyph shaping.
pub fn pseudo(text: &str, rtl: bool) -> String {
    let mut out = String::from("["); let mut token = false;
    for c in text.chars() {
        if c == '{' { token = true; }
        out.push(if token {c} else {match c {'a'=>'á','e'=>'ë','i'=>'ï','o'=>'ö','u'=>'ü','A'=>'Á','E'=>'Ë',_=>c}});
        if c == '}' { token = false; }
    }
    out += &"~".repeat((text.graphemes(true).count()*4).div_ceil(10)); out.push(']');
    if rtl { format!("\u{2067}{out}\u{2069}") } else { out }
}
pub fn is_rtl(text: &str) -> bool { BidiInfo::new(text,None).paragraphs.first().is_some_and(|p| p.level.is_rtl()) }
#[derive(Debug, Clone, Copy)]
pub struct Rect { pub x: f32, pub y: f32, pub width: f32, pub height: f32 }
pub fn mirror(rect: Rect, viewport_width: f32) -> Rect { Rect { x: viewport_width-rect.x-rect.width, ..rect } }
/// Pass actual shaped glyph bounds from the host. Character counts cannot prove fit.
pub fn fits(container: Rect, shaped: Rect) -> bool {
    [container.x,container.y,container.width,container.height,shaped.x,shaped.y,shaped.width,shaped.height].into_iter().all(f32::is_finite)
        && container.width >= 0.0 && container.height >= 0.0 && shaped.width >= 0.0 && shaped.height >= 0.0
        && shaped.x >= container.x && shaped.y >= container.y && shaped.x+shaped.width <= container.x+container.width
        && shaped.y+shaped.height <= container.y+container.height
}