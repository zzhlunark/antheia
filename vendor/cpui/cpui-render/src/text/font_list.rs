//! Installed fonts: family listing and lenient lookup by name.
//!
//! macOS asks CoreText; other platforms read the name tables of font files.

use std::sync::{OnceLock, PoisonError, RwLock};

use skrifa::font::attribute::Style;
use skrifa::raw::types::NameId;
use skrifa::{Font, Tag};

use super::font::{glyph, load, select};
use super::font_path::{FontFile, normalize};

/// An installed font family.
///
/// # Examples
///
/// ```
/// let mono: Vec<&str> = cpui_render::installed_fonts()
///     .iter()
///     .filter(|family| family.monospaced)
///     .map(|family| family.name.as_str())
///     .collect();
/// println!("{mono:?}");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FontFamily {
    /// The family name, usable as [`FontSpec::Name`](crate::FontSpec::Name).
    pub name: String,
    /// The other names the family goes by, such as its localized family names and its PostScript
    /// name. A font resolves by any of them, as it does by `name`.
    pub aliases: Vec<String>,
    /// Whether the family is monospaced.
    pub monospaced: bool,
    /// The faces in the family, sorted by weight and style.
    pub faces: Vec<FontFace>,
    /// The range of a variable wght axis, if any face in the family has one.
    pub variable_weight: Option<FontWeightRange>,
    /// File of the regular face.
    pub(crate) file: FontFile,
}

/// antheia patch: a face in an installed font family, for weight selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFace {
    /// The face's typographic subfamily name, such as Regular or SemiBold.
    pub name: String,
    /// The face's weight, rounded to the nearest whole CSS weight unit.
    pub weight: u16,
    /// Whether the face is italic or oblique.
    pub italic: bool,
}

/// The minimum, default and maximum values of a variable wght axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontWeightRange {
    /// The minimum weight.
    pub min: u16,
    /// The default weight.
    pub default: u16,
    /// The maximum weight.
    pub max: u16,
}

impl FontFamily {
    fn add_face(&mut self, font: &Font) {
        let face = face_info(font);
        if !self.faces.contains(&face) {
            self.faces.push(face);
            self.faces
                .sort_by_key(|face| (face.weight, face.italic, face.name.clone()));
        }
        if let Some(range) = variable_weight(font) {
            match &mut self.variable_weight {
                Some(current) => {
                    current.min = current.min.min(range.min);
                    current.max = current.max.max(range.max);
                    current.default = current.default.clamp(current.min, current.max);
                }
                None => self.variable_weight = Some(range),
            }
        }
    }
}

fn face_info(font: &Font) -> FontFace {
    let attributes = font.default_attributes();
    let name = super::font::name(font, NameId::TYPOGRAPHIC_SUBFAMILY_NAME)
        .or_else(|| super::font::name(font, NameId::SUBFAMILY_NAME))
        .unwrap_or_else(|| "Regular".to_owned());
    FontFace {
        name,
        weight: attributes.weight.value().round().clamp(0.0, 1000.0) as u16,
        italic: attributes.style != Style::Normal,
    }
}

fn variable_weight(font: &Font) -> Option<FontWeightRange> {
    let axis = font.axes().get_by_tag(Tag::new(b"wght"))?;
    Some(FontWeightRange {
        min: axis.min_value().round().clamp(0.0, 1000.0) as u16,
        default: axis.default_value().round().clamp(0.0, 1000.0) as u16,
        max: axis.max_value().round().clamp(0.0, 1000.0) as u16,
    })
}

impl FontFamily {
    /// Whether `normalized` is this family's name or one of its aliases.
    fn matches(&self, normalized: &str) -> bool {
        normalize(&self.name) == normalized
            || self
                .aliases
                .iter()
                .any(|alias| normalize(alias) == normalized)
    }
}

/// Returns the installed font families, sorted by name ignoring case.
///
/// The first call reads font files and can be slow, so make it on a background thread. The result
/// is cached; [`refresh_installed_fonts`] reads them again, for fonts installed while the app
/// runs. On Linux with fontconfig, only the fonts it lists appear.
///
/// # Examples
///
/// ```
/// // Fill a font menu in the background.
/// std::thread::spawn(|| {
///     let names: Vec<String> =
///         cpui_render::installed_fonts().iter().map(|family| family.name.clone()).collect();
///     names.len()
/// });
/// ```
pub fn installed_fonts() -> &'static [FontFamily] {
    let cached = *cache().read().unwrap_or_else(PoisonError::into_inner);
    cached.unwrap_or_else(refresh_installed_fonts)
}

/// Reads the installed fonts again and returns the new list, which [`installed_fonts`] then
/// returns: for fonts installed while the app runs, such as by a font manager.
///
/// Reading them is slow, so call it when fonts may have changed, not every frame. A list a
/// previous call returned stays valid, as callers may still hold it, so each refresh keeps its
/// own.
///
/// # Examples
///
/// ```
/// // After the user installs a font, its family shows up.
/// let families = cpui_render::refresh_installed_fonts();
/// println!("{} families", families.len());
/// ```
pub fn refresh_installed_fonts() -> &'static [FontFamily] {
    let families: &'static [FontFamily] = Box::leak(sorted(list()).into_boxed_slice());
    *cache().write().unwrap_or_else(PoisonError::into_inner) = Some(families);
    families
}

/// The list [`installed_fonts`] returns, once it has been read.
fn cache() -> &'static RwLock<Option<&'static [FontFamily]>> {
    static FONTS: OnceLock<RwLock<Option<&'static [FontFamily]>>> = OnceLock::new();
    FONTS.get_or_init(|| RwLock::new(None))
}

/// Returns the family whose [`normalize`]d name, or that of one of its aliases, equals that of
/// `name`.
pub(crate) fn find_family(name: &str) -> Option<&'static FontFamily> {
    let target = normalize(name);
    if target.is_empty() {
        return None;
    }
    let families = installed_fonts();
    // A family goes by its own name before one that only answers to it in another language.
    families
        .iter()
        .find(|family| normalize(&family.name) == target)
        .or_else(|| families.iter().find(|family| family.matches(&target)))
}

/// Sorts by name, keeping one of each normalized name.
fn sorted(mut families: Vec<FontFamily>) -> Vec<FontFamily> {
    families.sort_by_cached_key(|family| (family.name.to_lowercase(), family.name.clone()));
    families.dedup_by_key(|family| normalize(&family.name));
    families
}

/// Returns CoreText's families plus system fonts it omits but accepts by name, excluding
/// reserved names starting with `.`.
#[cfg(target_vendor = "apple")]
fn list() -> Vec<FontFamily> {
    use super::font_path::{apple_families, exact_font};
    let scanned = list_installed_files();

    apple_families()
        .into_iter()
        .chain(
            [
                "SF Mono",
                "SF Pro",
                "SF Pro Rounded",
                "SF Compact",
                "New York",
            ]
            .map(str::to_owned),
        )
        .filter(|name| !name.starts_with('.'))
        .filter_map(|name| {
            if let Some(found) = scanned
                .iter()
                .find(|family| family.matches(&normalize(&name)))
            {
                return Some(found.clone());
            }
            let file = exact_font(&name)?;
            let monospaced = file_is_monospace(&file);
            let mut family = FontFamily {
                name,
                aliases: Vec::new(),
                monospaced,
                faces: Vec::new(),
                variable_weight: None,
                file,
            };
            if let Some(data) = load(&family.file.path)
                && let Some(selected) =
                    select(&data, family.file.postscript.as_deref(), family.file.index)
            {
                family.add_face(&selected.font);
            }
            Some(family)
        })
        .collect()
}

/// Returns whether `file` is monospaced; `false` if unreadable.
#[cfg(target_vendor = "apple")]
fn file_is_monospace(file: &FontFile) -> bool {
    let Some(data) = load(&file.path) else {
        return false;
    };
    select(&data, file.postscript.as_deref(), file.index)
        .is_some_and(|selected| is_monospace(&selected.font))
}

/// Returns families from font files: CoreText URLs on Apple, fontconfig paths elsewhere.
#[cfg(any(not(target_vendor = "apple"), all(test, target_os = "macos")))]
pub(super) fn list() -> Vec<FontFamily> {
    #[cfg(target_vendor = "apple")]
    {
        return list_installed_files();
    }
    #[cfg(not(target_vendor = "apple"))]
    match super::fontconfig::files() {
        Some(paths) => scan(paths.iter()),
        None => scan(super::font_path::font_index().iter().map(|(_, path)| path)),
    }
}

#[cfg(target_vendor = "apple")]
fn list_installed_files() -> Vec<FontFamily> {
    use super::font_path::apple_font_paths;
    let mut paths = apple_font_paths();
    paths.sort();
    paths.dedup();
    scan(paths.iter())
}

/// Returns the families in `paths`, each with its face nearest regular. Skips non-fonts and fonts
/// without drawable glyphs.
fn scan<'a>(paths: impl Iterator<Item = &'a std::path::PathBuf>) -> Vec<FontFamily> {
    use std::collections::HashMap;

    let mut found: HashMap<String, (RegularRank, FontFamily)> = HashMap::new();
    for path in paths {
        if !super::font_path::is_font_file(path) {
            continue;
        }
        let Some(data) = load(path) else {
            continue;
        };
        let count = super::font::font_count(&data);
        for (index, font) in super::font::fonts(&data) {
            let Some(name) = family_name(&font).filter(|n| !n.starts_with('.')) else {
                continue;
            };
            let postscript = super::font::postscript_name(&font);
            let index = (count > 1).then_some(index);
            let usable = select(&data, postscript.as_deref(), index).is_some();
            if !usable {
                continue;
            }
            let rank = regular_rank(&font);
            let key = normalize(&name);
            let family = found.entry(key).or_insert_with(|| {
                (
                    rank,
                    FontFamily {
                        aliases: aliases(&font, &name),
                        name: name.clone(),
                        monospaced: is_monospace(&font),
                        faces: Vec::new(),
                        variable_weight: None,
                        file: FontFile {
                            path: path.clone(),
                            postscript: postscript.clone(),
                            index,
                        },
                    },
                )
            });
            family.1.add_face(&font);
            if rank < family.0 {
                family.0 = rank;
                family.1.aliases = aliases(&font, &name);
                family.1.monospaced = is_monospace(&font);
                family.1.file = FontFile {
                    path: path.clone(),
                    postscript,
                    index,
                };
            }
        }
    }
    found.into_values().map(|(_, family)| family).collect()
}

/// Returns the family name, preferring the typographic one that groups all weights.
pub(super) fn family_name(font: &Font) -> Option<String> {
    let name = super::font::family(font)?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// The names `font` gives its family besides `family`: the family names in every language, such
/// as `微软雅黑` for `Microsoft YaHei`, and the face's PostScript name.
fn aliases(font: &Font, family: &str) -> Vec<String> {
    use super::font::names;

    let family = normalize(family);
    let mut aliases: Vec<String> = Vec::new();
    let ids = [
        NameId::TYPOGRAPHIC_FAMILY_NAME,
        NameId::FAMILY_NAME,
        NameId::POSTSCRIPT_NAME,
    ];
    for name in ids.into_iter().flat_map(|id| names(font, id)) {
        let normalized = normalize(&name);
        if normalized != family && !aliases.iter().any(|known| normalize(known) == normalized) {
            aliases.push(name);
        }
    }
    aliases
}

/// How far a face is from its family's regular face, the least first: (italic, style name,
/// distance of the weight from 400).
pub(super) type RegularRank = (bool, u8, u16);

/// Ranks a face of a family: upright before italic, then by its style name (see
/// [`style_rank`]), then by weight nearest 400. The name comes first because some families
/// number their weights unusually: a Regular at 330 and a Medium at 380.
pub(super) fn regular_rank(font: &Font) -> RegularRank {
    let attributes = font.default_attributes();
    let italic = attributes.style != Style::Normal;
    let weight = attributes.weight.value().round() as i32;
    (italic, style_rank(font), weight.abs_diff(400) as u16)
}

/// 0 for a face named Regular, 1 for Normal, Book, Roman or Standard, 2 otherwise.
///
/// The typographic subfamily names the style within the whole family. Without it, the legacy
/// subfamily counts only when the legacy family is the whole family: a Medium face is often the
/// "Regular" of a legacy family of its own, such as `MiSans Medium`.
fn style_rank(font: &Font) -> u8 {
    let text = |id| Some(normalize(&super::font::name(font, id)?));
    let style = text(NameId::TYPOGRAPHIC_SUBFAMILY_NAME).or_else(|| {
        let whole = text(NameId::TYPOGRAPHIC_FAMILY_NAME)
            .is_none_or(|family| Some(family) == text(NameId::FAMILY_NAME));
        whole.then(|| text(NameId::SUBFAMILY_NAME)).flatten()
    });
    match style.as_deref() {
        Some("regular") => 0,
        Some("normal" | "book" | "roman" | "standard") => 1,
        _ => 2,
    }
}

/// Returns whether the font is monospaced.
///
/// Monospaced CJK fonts often lack the flag, so narrow and wide letter advances are compared too.
fn is_monospace(font: &Font) -> bool {
    if font.style_metrics().is_fixed_pitch == Some(true) {
        return true;
    }
    let [narrow, wide] = ['i', 'W'].map(|c| glyph(font, c));
    let advance = |glyph: u16| font.glyph_metrics().h_advance(glyph.into());
    narrow != 0 && wide != 0 && advance(narrow) > 0.0 && advance(narrow) == advance(wide)
}

#[cfg(test)]
mod tests;
