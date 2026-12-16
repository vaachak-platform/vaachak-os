use fontdue::{Font, FontSettings, Metrics};
use rustybuzz::{script, Direction, Face, UnicodeBuffer};
use std::collections::BTreeSet;

const VFNT_MAGIC: &[u8; 4] = b"VFNT";
const VFNT_VERSION: u16 = 1;
const VFNT_HEADER_LEN: usize = 44;
const VFNT_METRICS_LEN: usize = 16;
const VFNT_BITMAP_LEN: usize = 16;
const VFNT_ONE_BPP: u16 = 1;
#[cfg(test)]
const SCRIPT_LATIN: u16 = 1;

const VRUN_MAGIC: &[u8; 4] = b"VRUN";
const VRUN_VERSION: u16 = 1;
const VRUN_HEADER_LEN: usize = 20;
const VRUN_RECORD_LEN: usize = 20;

#[cfg(test)]
const FONT_LATIN: u32 = 1;
#[cfg(test)]
const FONT_DEVANAGARI: u32 = 2;
#[cfg(test)]
const FONT_GUJARATI: u32 = 3;

const CACHE_FORMAT_PAGE_LOCAL: usize = 2;
const PAGE_LOCAL_DIGITS: usize = 5;
const PAGE_LOCAL_CAPACITY: usize = 60_466_176; // 36^5
const MAX_PAGE_GLYPHS: usize = 1024;
const MAX_PAGE_BYTES: usize = 24 * 1024;
const MAX_FONT_BYTES: usize = 24 * 1024;
/// The X4 Reader keeps at most this many page-local fonts in memory for one page.
pub const MAX_PAGE_FONTS: usize = 3;

/// Scripts the cache can carry. The font id written to VRUN records is `index + 1`,
/// and each script's page-local font file starts with its own letter (`L00000.VFN`, ...).
/// Ids 1 to 3 are the original Latin, Devanagari and Gujarati slots.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Script {
    Latin,
    Devanagari,
    Gujarati,
    Bengali,
    Gurmukhi,
    Odia,
    Tamil,
    Telugu,
    Kannada,
    Malayalam,
    OlChiki,
    MeeteiMayek,
}

pub const SCRIPT_COUNT: usize = 12;

pub const SCRIPTS: [Script; SCRIPT_COUNT] = [
    Script::Latin,
    Script::Devanagari,
    Script::Gujarati,
    Script::Bengali,
    Script::Gurmukhi,
    Script::Odia,
    Script::Tamil,
    Script::Telugu,
    Script::Kannada,
    Script::Malayalam,
    Script::OlChiki,
    Script::MeeteiMayek,
];

impl Script {
    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn font_id(self) -> u32 {
        self as u32 + 1
    }

    pub fn from_font_id(font_id: u32) -> Option<Self> {
        SCRIPTS.get((font_id as usize).checked_sub(1)?).copied()
    }

    /// First letter of this script's page-local font files. `P` is taken by page files.
    pub const fn file_prefix(self) -> char {
        match self {
            Self::Latin => 'L',
            Self::Devanagari => 'D',
            Self::Gujarati => 'G',
            Self::Bengali => 'B',
            Self::Gurmukhi => 'U',
            Self::Odia => 'O',
            Self::Tamil => 'T',
            Self::Telugu => 'E',
            Self::Kannada => 'K',
            Self::Malayalam => 'M',
            Self::OlChiki => 'S',
            Self::MeeteiMayek => 'N',
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Latin => "Latin",
            Self::Devanagari => "Devanagari",
            Self::Gujarati => "Gujarati",
            Self::Bengali => "Bengali",
            Self::Gurmukhi => "Gurmukhi",
            Self::Odia => "Odia",
            Self::Tamil => "Tamil",
            Self::Telugu => "Telugu",
            Self::Kannada => "Kannada",
            Self::Malayalam => "Malayalam",
            Self::OlChiki => "Ol Chiki",
            Self::MeeteiMayek => "Meetei Mayek",
        }
    }

    /// Option stem: `--<key>-font` and `--<key>-size`.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Latin => "latin",
            Self::Devanagari => "devanagari",
            Self::Gujarati => "gujarati",
            Self::Bengali => "bengali",
            Self::Gurmukhi => "gurmukhi",
            Self::Odia => "odia",
            Self::Tamil => "tamil",
            Self::Telugu => "telugu",
            Self::Kannada => "kannada",
            Self::Malayalam => "malayalam",
            Self::OlChiki => "olchiki",
            Self::MeeteiMayek => "meeteimayek",
        }
    }

    /// Languages commonly written in this script, for messages and documentation.
    pub const fn languages(self) -> &'static str {
        match self {
            Self::Latin => "English and other Latin-script languages",
            Self::Devanagari => "Hindi, Marathi, Sanskrit, Nepali, Konkani, Maithili, Bodo, Dogri",
            Self::Gujarati => "Gujarati",
            Self::Bengali => "Bengali, Assamese, Manipuri",
            Self::Gurmukhi => "Punjabi",
            Self::Odia => "Odia",
            Self::Tamil => "Tamil",
            Self::Telugu => "Telugu",
            Self::Kannada => "Kannada",
            Self::Malayalam => "Malayalam",
            Self::OlChiki => "Santali",
            Self::MeeteiMayek => "Manipuri",
        }
    }

    pub const fn default_size(self) -> f32 {
        match self {
            Self::Latin => 18.0,
            _ => 22.0,
        }
    }

    fn shaping_script(self) -> rustybuzz::Script {
        match self {
            Self::Latin => script::LATIN,
            Self::Devanagari => script::DEVANAGARI,
            Self::Gujarati => script::GUJARATI,
            Self::Bengali => script::BENGALI,
            Self::Gurmukhi => script::GURMUKHI,
            Self::Odia => script::ORIYA,
            Self::Tamil => script::TAMIL,
            Self::Telugu => script::TELUGU,
            Self::Kannada => script::KANNADA,
            Self::Malayalam => script::MALAYALAM,
            Self::OlChiki => script::OL_CHIKI,
            Self::MeeteiMayek => script::MEETEI_MAYEK,
        }
    }

    /// Script of a character by Unicode block. Everything else (spaces, digits,
    /// punctuation, symbols) is laid out with the Latin font.
    pub fn of_char(ch: char) -> Self {
        match ch {
            '\u{0900}'..='\u{097F}'
            | '\u{1CD0}'..='\u{1CFF}'
            | '\u{A8E0}'..='\u{A8FF}'
            | '\u{11B00}'..='\u{11B5F}' => Self::Devanagari,
            '\u{0980}'..='\u{09FF}' => Self::Bengali,
            '\u{0A00}'..='\u{0A7F}' => Self::Gurmukhi,
            '\u{0A80}'..='\u{0AFF}' => Self::Gujarati,
            '\u{0B00}'..='\u{0B7F}' => Self::Odia,
            '\u{0B80}'..='\u{0BFF}' | '\u{11FC0}'..='\u{11FFF}' => Self::Tamil,
            '\u{0C00}'..='\u{0C7F}' => Self::Telugu,
            '\u{0C80}'..='\u{0CFF}' => Self::Kannada,
            '\u{0D00}'..='\u{0D7F}' => Self::Malayalam,
            '\u{1C50}'..='\u{1C7F}' => Self::OlChiki,
            '\u{ABC0}'..='\u{ABFF}' | '\u{AAE0}'..='\u{AAFF}' => Self::MeeteiMayek,
            _ => Self::Latin,
        }
    }

    /// Scripts that write the shared Devanagari danda (U+0964, U+0965) with their own font.
    const fn borrows_danda(self) -> bool {
        matches!(
            self,
            Self::Bengali | Self::Gurmukhi | Self::Odia | Self::OlChiki | Self::MeeteiMayek
        )
    }
}

/// Layout and naming options shared by the CLI and the WebAssembly build.
#[derive(Clone, Debug)]
pub struct Options {
    pub device_path: String,
    pub title: String,
    /// Pixel size per script, indexed by `Script::index()`.
    pub sizes: [f32; SCRIPT_COUNT],
    pub line_height: Option<i16>,
    pub page_width: i16,
    pub page_height: i16,
    pub margin_x: i16,
    pub margin_y: i16,
    /// Break lines between words instead of between any two clusters. Off by
    /// default so X4 caches keep their bytes; the Sticky XTC output turns it on.
    pub word_wrap: bool,
}

impl Options {
    pub fn new(device_path: impl Into<String>) -> Self {
        Self {
            device_path: device_path.into(),
            title: "Prepared TXT Smoke".to_string(),
            sizes: SCRIPTS.map(Script::default_size),
            line_height: None,
            page_width: 464,
            page_height: 730,
            margin_x: 0,
            margin_y: 4,
            word_wrap: false,
        }
    }

    pub fn size(&self, script: Script) -> f32 {
        self.sizes[script.index()]
    }
}

#[derive(Clone, Debug)]
struct TextRun<'a> {
    script: Script,
    text: &'a str,
}

#[derive(Clone, Copy, Debug)]
struct ShapedGlyph {
    font_id: u32,
    glyph_id: u32,
    x_offset: i16,
    y_offset: i16,
    advance_x: i16,
    advance_y: i16,
    cluster: u32,
}

#[derive(Clone, Copy, Debug)]
struct PositionedGlyph {
    font_id: u32,
    glyph_id: u32,
    x: i16,
    y: i16,
    advance_x: i16,
    advance_y: i16,
    cluster: u32,
}

#[derive(Clone, Debug)]
struct PreparedPage {
    glyphs: Vec<PositionedGlyph>,
}

#[derive(Clone, Copy, Debug)]
struct GlyphResource {
    font_id: u32,
    glyph_id: u32,
    bitmap_bytes: usize,
}

struct MeasuredGlyph {
    shaped: ShapedGlyph,
    metrics: Metrics,
    resource: GlyphResource,
}

#[derive(Clone, Debug, Default)]
struct PageBudget {
    glyph_count: usize,
    font_bytes: [usize; SCRIPT_COUNT],
    glyph_ids: BTreeSet<(u32, u32)>,
}

impl PageBudget {
    fn font_count(&self) -> usize {
        self.font_bytes.iter().filter(|bytes| **bytes > 0).count()
    }

    fn projected(&self, resources: &[GlyphResource]) -> Result<Option<Self>, String> {
        let glyph_count = self
            .glyph_count
            .checked_add(resources.len())
            .ok_or_else(|| "prepared page glyph count overflows".to_string())?;
        let page_bytes = VRUN_HEADER_LEN
            .checked_add(
                glyph_count
                    .checked_mul(VRUN_RECORD_LEN)
                    .ok_or_else(|| "prepared page byte count overflows".to_string())?,
            )
            .ok_or_else(|| "prepared page byte count overflows".to_string())?;
        if glyph_count > MAX_PAGE_GLYPHS || page_bytes > MAX_PAGE_BYTES {
            return Ok(None);
        }

        let mut projected = self.clone();
        projected.glyph_count = glyph_count;
        for resource in resources {
            let slot = font_budget_slot(resource.font_id)?;
            if projected
                .glyph_ids
                .insert((resource.font_id, resource.glyph_id))
            {
                if projected.font_bytes[slot] == 0 {
                    projected.font_bytes[slot] = VFNT_HEADER_LEN;
                }
                projected.font_bytes[slot] = projected.font_bytes[slot]
                    .checked_add(VFNT_METRICS_LEN + VFNT_BITMAP_LEN)
                    .and_then(|size| size.checked_add(resource.bitmap_bytes))
                    .ok_or_else(|| "page-local font byte count overflows".to_string())?;
                if projected.font_bytes[slot] > MAX_FONT_BYTES {
                    return Ok(None);
                }
            }
        }
        if projected.font_count() > MAX_PAGE_FONTS {
            return Ok(None);
        }
        Ok(Some(projected))
    }

    fn add(&mut self, resources: &[GlyphResource]) -> Result<bool, String> {
        let Some(projected) = self.projected(resources)? else {
            return Ok(false);
        };
        *self = projected;
        Ok(true)
    }
}

#[derive(Clone, Debug)]
struct GlyphAsset {
    glyph_id: u32,
    advance_x: i16,
    bearing_x: i16,
    bearing_y: i16,
    width: u16,
    height: u16,
    row_stride: u16,
    bitmap: Vec<u8>,
}

/// Font file bytes per script. Latin is always required; a script's font is
/// required only when the text uses that script.
#[derive(Clone, Copy, Default)]
pub struct FontData<'a> {
    pub fonts: [Option<&'a [u8]>; SCRIPT_COUNT],
}

impl<'a> FontData<'a> {
    pub fn set(&mut self, script: Script, data: &'a [u8]) {
        self.fonts[script.index()] = Some(data);
    }
}

/// A complete `/FCACHE/<BOOKID>/` cache held in memory, files in write order.
#[derive(Clone, Debug)]
pub struct PreparedCache {
    pub book_id: String,
    pub files: Vec<(String, Vec<u8>)>,
    pub pages: usize,
    /// Pages that use each script, indexed by `Script::index()`.
    pub script_pages: [usize; SCRIPT_COUNT],
    pub resource_split_pages: usize,
    pub max_page_bytes: usize,
    pub max_font_bytes: usize,
}

impl PreparedCache {
    /// The `key=value` lines printed after a successful build.
    pub fn summary_lines(&self) -> String {
        let mut out = format!(
            "cache_format={CACHE_FORMAT_PAGE_LOCAL}\npages={}\n",
            self.pages
        );
        for script in SCRIPTS {
            let pages = self.script_pages[script.index()];
            // The first three are always printed, as before; the rest only when used.
            if script.font_id() <= 3 || pages > 0 {
                out.push_str(&format!("{}_pages={pages}\n", script.key()));
            }
        }
        out.push_str(&format!(
            "resource_split_pages={}\nmax_page_bytes={}\nmax_font_bytes={}\n",
            self.resource_split_pages, self.max_page_bytes, self.max_font_bytes
        ));
        out
    }
}

/// Scripts used by the text, in `SCRIPTS` order (Latin is always included).
pub fn scripts_in_text(text: &str) -> Vec<Script> {
    let mut used = [false; SCRIPT_COUNT];
    used[Script::Latin.index()] = true;
    for ch in text.chars() {
        used[Script::of_char(ch).index()] = true;
    }
    SCRIPTS.into_iter().filter(|s| used[s.index()]).collect()
}

struct ScriptFonts<'a> {
    faces: Vec<Option<Face<'a>>>,
    rasters: Vec<Option<Font>>,
}

impl ScriptFonts<'_> {
    fn face(&self, script: Script) -> Result<&Face<'_>, String> {
        self.faces[script.index()]
            .as_ref()
            .ok_or_else(|| missing_font(script))
    }

    fn raster(&self, font_id: u32) -> Result<&Font, String> {
        let script =
            Script::from_font_id(font_id).ok_or_else(|| format!("unknown font slot: {font_id}"))?;
        self.rasters[script.index()]
            .as_ref()
            .ok_or_else(|| missing_font(script))
    }
}

fn missing_font(script: Script) -> String {
    format!(
        "book contains {} text; pass --{}-font <TTF>",
        script.name(),
        script.key()
    )
}

/// Shape, paginate and rasterize `text` into page-local VRUN/VFNT assets plus META.TXT.
pub fn prepare_cache(
    text: &str,
    fonts: &FontData<'_>,
    args: &Options,
) -> Result<PreparedCache, String> {
    let used = scripts_in_text(text);
    let mut faces: Vec<Option<Face<'_>>> = (0..SCRIPT_COUNT).map(|_| None).collect();
    let mut rasters: Vec<Option<Font>> = (0..SCRIPT_COUNT).map(|_| None).collect();
    for script in SCRIPTS {
        let Some(data) = fonts.fonts[script.index()] else {
            if used.contains(&script) {
                return Err(missing_font(script));
            }
            continue;
        };
        let mut face = Face::from_slice(data, 0)
            .ok_or_else(|| format!("parse {} font with rustybuzz", script.name()))?;
        face.set_points_per_em(Some(args.size(script)));
        faces[script.index()] = Some(face);
        rasters[script.index()] = Some(
            Font::from_bytes(data, FontSettings::default())
                .map_err(|err| format!("parse {} font for rasterization: {err}", script.name()))?,
        );
    }
    let fonts = ScriptFonts { faces, rasters };

    let mut layout = layout_text(args, text, &used, &fonts)?;
    while layout.pages.len() > 1
        && layout
            .pages
            .last()
            .map_or(false, |page| page.glyphs.is_empty())
    {
        layout.pages.pop();
    }
    if layout.pages.iter().all(|page| page.glyphs.is_empty()) {
        return Err("prepared page has no glyphs".to_string());
    }
    if layout.pages.len() > PAGE_LOCAL_CAPACITY {
        return Err(format!(
            "prepared cache has too many pages: {} > {PAGE_LOCAL_CAPACITY}",
            layout.pages.len()
        ));
    }

    let book_id = book_folder_for_path(&args.device_path);
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut max_page_bytes = 0usize;
    let mut max_font_bytes = 0usize;
    let mut script_pages = [0usize; SCRIPT_COUNT];

    for (index, page) in layout.pages.iter().enumerate() {
        if page.glyphs.len() > MAX_PAGE_GLYPHS {
            return Err(format!(
                "page {index} has {} glyphs; firmware limit is {MAX_PAGE_GLYPHS}",
                page.glyphs.len()
            ));
        }
        let page_name = page_local_file_name('P', index, "VRN")?;
        let page_data = build_vrun(page, args.page_width as u16, args.page_height as u16)?;
        if page_data.len() > MAX_PAGE_BYTES {
            return Err(format!(
                "page {page_name} is {} bytes; firmware limit is {MAX_PAGE_BYTES}",
                page_data.len()
            ));
        }
        max_page_bytes = max_page_bytes.max(page_data.len());
        files.push((page_name, page_data));

        let mut page_fonts = 0usize;
        let mut ids_by_script: Vec<BTreeSet<u32>> = Vec::with_capacity(SCRIPT_COUNT);
        for script in SCRIPTS {
            let ids = glyph_ids_for_font(page, script.font_id());
            if !ids.is_empty() {
                write_page_font_ids(
                    &mut files,
                    index,
                    script.file_prefix(),
                    script.font_id() as u16,
                    fonts.raster(script.font_id())?,
                    args.size(script),
                    &ids,
                    &mut max_font_bytes,
                )?;
                script_pages[script.index()] += 1;
                page_fonts += 1;
            }
            ids_by_script.push(ids);
        }
        if page_fonts > MAX_PAGE_FONTS {
            return Err(format!(
                "page {index} needs {page_fonts} fonts; the X4 Reader loads at most {MAX_PAGE_FONTS}"
            ));
        }
        validate_page_references(page, &ids_by_script)?;
    }

    files.push((
        "META.TXT".to_string(),
        format!(
            "book_id={book_id}\nsource=/{}\ntitle={}\ncache_format={CACHE_FORMAT_PAGE_LOCAL}\npage_count={}\npage_name_scheme=base36-local-v1\n",
            meta_value(args.device_path.trim_start_matches('/')),
            meta_value(&args.title),
            layout.pages.len()
        )
        .into_bytes(),
    ));

    Ok(PreparedCache {
        book_id,
        files,
        pages: layout.pages.len(),
        script_pages,
        resource_split_pages: layout.resource_split_pages,
        max_page_bytes,
        max_font_bytes,
    })
}

struct LayoutResult {
    pages: Vec<PreparedPage>,
    resource_split_pages: usize,
}

fn layout_text(
    args: &Options,
    text: &str,
    used: &[Script],
    fonts: &ScriptFonts<'_>,
) -> Result<LayoutResult, String> {
    let line_height = args.line_height.unwrap_or_else(|| {
        // Latin, Devanagari and Gujarati sizes always count (the original rule);
        // other scripts count when the book uses them.
        let mut size = args
            .size(Script::Latin)
            .max(args.size(Script::Devanagari))
            .max(args.size(Script::Gujarati));
        for script in used {
            size = size.max(args.size(*script));
        }
        (size.ceil() as i16).saturating_add(8)
    });
    let baseline_start = args.margin_y + line_height;
    let mut pages = vec![PreparedPage { glyphs: Vec::new() }];
    let mut page_index = 0usize;
    let mut page_budget = PageBudget::default();
    let mut resource_split_pages = 0usize;
    let mut x = args.margin_x;
    let mut baseline = baseline_start;
    let has_glyph = |script: Script, ch: char| {
        fonts.faces[script.index()]
            .as_ref()
            .and_then(|face| face.glyph_index(ch))
            .is_some()
    };

    for line in text.split('\n') {
        for run in split_script_runs(line, &has_glyph) {
            let shaped = shape_run(
                run.text,
                run.script,
                fonts.face(run.script)?,
                args.size(run.script),
                run.script.font_id(),
            )?;
            let mut cluster_start = 0usize;
            while cluster_start < shaped.len() {
                let cluster_id = shaped[cluster_start].cluster;
                let mut cluster_end = cluster_start + 1;
                while cluster_end < shaped.len() && shaped[cluster_end].cluster == cluster_id {
                    cluster_end += 1;
                }
                if args.word_wrap {
                    let space = is_space_at(run.text, cluster_id);
                    let word_start = !space
                        && (cluster_start == 0
                            || is_space_at(run.text, shaped[cluster_start - 1].cluster));
                    if space {
                        let advance = shaped[cluster_start..cluster_end]
                            .iter()
                            .fold(0i16, |a, g| a.saturating_add(g.advance_x));
                        if x.saturating_add(advance) > args.page_width && x > args.margin_x {
                            // The space that ends a full line is not drawn, so
                            // the next line starts flush with the margin.
                            if next_line(
                                &mut pages,
                                &mut page_index,
                                &mut x,
                                &mut baseline,
                                args,
                                line_height,
                                baseline_start,
                            ) {
                                page_budget = PageBudget::default();
                            }
                            cluster_start = cluster_end;
                            continue;
                        }
                    } else if word_start {
                        let word = word_advance(run.text, &shaped[cluster_start..]);
                        let room = args.page_width.saturating_sub(args.margin_x);
                        if x.saturating_add(word) > args.page_width
                            && x > args.margin_x
                            && word <= room
                            && next_line(
                                &mut pages,
                                &mut page_index,
                                &mut x,
                                &mut baseline,
                                args,
                                line_height,
                                baseline_start,
                            )
                        {
                            page_budget = PageBudget::default();
                        }
                    }
                }
                let measured = measure_cluster(&shaped[cluster_start..cluster_end], args, fonts)?;
                let cluster_advance = measured.iter().fold(0i16, |advance, glyph| {
                    advance.saturating_add(glyph.shaped.advance_x)
                });
                if x.saturating_add(cluster_advance) > args.page_width && x > args.margin_x {
                    if next_line(
                        &mut pages,
                        &mut page_index,
                        &mut x,
                        &mut baseline,
                        args,
                        line_height,
                        baseline_start,
                    ) {
                        page_budget = PageBudget::default();
                    }
                }

                let resources: Vec<_> = measured.iter().map(|glyph| glyph.resource).collect();
                if !page_budget.add(&resources)? {
                    if pages[page_index].glyphs.is_empty() {
                        return Err(format!(
                            "single shaped cluster at byte {} cannot fit the firmware page budget",
                            cluster_id
                        ));
                    }
                    next_page(
                        &mut pages,
                        &mut page_index,
                        &mut x,
                        &mut baseline,
                        args,
                        baseline_start,
                    );
                    resource_split_pages += 1;
                    page_budget = PageBudget::default();
                    if !page_budget.add(&resources)? {
                        return Err(format!(
                            "single shaped cluster at byte {} cannot fit the firmware page budget",
                            cluster_id
                        ));
                    }
                }

                for glyph in measured {
                    let draw_x = x
                        .saturating_add(glyph.shaped.x_offset)
                        .saturating_add(glyph.metrics.xmin as i16);
                    let draw_y = baseline
                        .saturating_sub(glyph.metrics.height as i16)
                        .saturating_sub(glyph.metrics.ymin as i16)
                        .saturating_add(glyph.shaped.y_offset);
                    pages[page_index].glyphs.push(PositionedGlyph {
                        font_id: glyph.shaped.font_id,
                        glyph_id: glyph.shaped.glyph_id,
                        x: draw_x,
                        y: draw_y,
                        advance_x: glyph.shaped.advance_x,
                        advance_y: glyph.shaped.advance_y,
                        cluster: glyph.shaped.cluster,
                    });
                    x = x.saturating_add(glyph.shaped.advance_x);
                }
                cluster_start = cluster_end;
            }
        }
        if next_line(
            &mut pages,
            &mut page_index,
            &mut x,
            &mut baseline,
            args,
            line_height,
            baseline_start,
        ) {
            page_budget = PageBudget::default();
        }
    }

    Ok(LayoutResult {
        pages,
        resource_split_pages,
    })
}

fn measure_cluster(
    shaped: &[ShapedGlyph],
    args: &Options,
    fonts: &ScriptFonts<'_>,
) -> Result<Vec<MeasuredGlyph>, String> {
    let mut out = Vec::with_capacity(shaped.len());
    for glyph in shaped {
        let script = Script::from_font_id(glyph.font_id)
            .ok_or_else(|| format!("unknown font slot: {}", glyph.font_id))?;
        let (metrics, _) = rasterize_one(
            fonts.raster(glyph.font_id)?,
            args.size(script),
            glyph.glyph_id,
        )?;
        out.push(MeasuredGlyph {
            shaped: *glyph,
            resource: GlyphResource {
                font_id: glyph.font_id,
                glyph_id: glyph.glyph_id,
                bitmap_bytes: one_bpp_bitmap_len(&metrics),
            },
            metrics,
        });
    }
    Ok(out)
}

fn one_bpp_bitmap_len(metrics: &Metrics) -> usize {
    metrics.width.div_ceil(8).saturating_mul(metrics.height)
}

fn font_budget_slot(font_id: u32) -> Result<usize, String> {
    Script::from_font_id(font_id)
        .map(Script::index)
        .ok_or_else(|| format!("unknown font slot: {font_id}"))
}

/// True when the run's text at a cluster's byte offset is whitespace.
fn is_space_at(text: &str, cluster: u32) -> bool {
    text.get(cluster as usize..)
        .and_then(|rest| rest.chars().next())
        .is_some_and(char::is_whitespace)
}

/// Width of the word starting at `shaped[0]`: every glyph up to the next
/// whitespace cluster in the run.
fn word_advance(text: &str, shaped: &[ShapedGlyph]) -> i16 {
    shaped
        .iter()
        .take_while(|g| !is_space_at(text, g.cluster))
        .fold(0i16, |a, g| a.saturating_add(g.advance_x))
}

fn next_line(
    pages: &mut Vec<PreparedPage>,
    page_index: &mut usize,
    x: &mut i16,
    baseline: &mut i16,
    args: &Options,
    line_height: i16,
    baseline_start: i16,
) -> bool {
    *x = args.margin_x;
    *baseline = baseline.saturating_add(line_height);
    if *baseline + line_height > args.page_height {
        next_page(pages, page_index, x, baseline, args, baseline_start);
        true
    } else {
        false
    }
}

fn next_page(
    pages: &mut Vec<PreparedPage>,
    page_index: &mut usize,
    x: &mut i16,
    baseline: &mut i16,
    args: &Options,
    baseline_start: i16,
) {
    pages.push(PreparedPage { glyphs: Vec::new() });
    *page_index += 1;
    *x = args.margin_x;
    *baseline = baseline_start;
}

fn shape_run(
    text: &str,
    script_kind: Script,
    face: &Face<'_>,
    px: f32,
    font_id: u32,
) -> Result<Vec<ShapedGlyph>, String> {
    let mut buffer = UnicodeBuffer::new();
    buffer.push_str(text);
    buffer.set_direction(Direction::LeftToRight);
    buffer.set_script(script_kind.shaping_script());
    let shaped = rustybuzz::shape(face, &[], buffer);
    let scale = px / face.units_per_em() as f32;
    let infos = shaped.glyph_infos();
    let positions = shaped.glyph_positions();
    let mut out = Vec::with_capacity(infos.len());
    for (info, pos) in infos.iter().zip(positions.iter()) {
        out.push(ShapedGlyph {
            font_id,
            glyph_id: info.glyph_id,
            x_offset: scale_i32(pos.x_offset, scale),
            y_offset: -scale_i32(pos.y_offset, scale),
            advance_x: scale_i32(pos.x_advance, scale).max(0),
            advance_y: scale_i32(pos.y_advance, scale),
            cluster: info.cluster,
        });
    }
    Ok(out)
}

/// Split a line into same-script runs. Joiners (ZWJ, ZWNJ) stay in the run they
/// join, and Bengali, Gurmukhi, Odia, Ol Chiki and Meetei Mayek runs keep the
/// shared danda when their font has it.
fn split_script_runs<'a>(
    input: &'a str,
    has_glyph: &dyn Fn(Script, char) -> bool,
) -> Vec<TextRun<'a>> {
    let mut runs = Vec::new();
    let mut start = 0usize;
    let mut current: Option<Script> = None;
    for (index, ch) in input.char_indices() {
        let mut script = Script::of_char(ch);
        if let Some(active) = current {
            let joiner = matches!(ch, '\u{200C}' | '\u{200D}');
            let danda = matches!(ch, '\u{0964}' | '\u{0965}');
            if (joiner && active != Script::Latin)
                || (danda && active.borrows_danda() && has_glyph(active, ch))
            {
                script = active;
            }
            if active != script {
                runs.push(TextRun {
                    script: active,
                    text: &input[start..index],
                });
                start = index;
                current = Some(script);
            }
        } else {
            current = Some(script);
            start = index;
        }
    }
    if let Some(script) = current {
        runs.push(TextRun {
            script,
            text: &input[start..],
        });
    }
    runs
}

#[cfg(test)]
fn script_for_char(ch: char) -> Script {
    Script::of_char(ch)
}

fn rasterize_used_glyphs<I>(font: &Font, px: f32, glyph_ids: I) -> Result<Vec<GlyphAsset>, String>
where
    I: Iterator<Item = u32>,
{
    let mut assets = Vec::new();
    for glyph_id in glyph_ids {
        let (metrics, grayscale) = rasterize_one(font, px, glyph_id)?;
        let (bitmap, row_stride) = coverage_to_one_bpp(&grayscale, metrics.width, metrics.height);
        assets.push(GlyphAsset {
            glyph_id,
            advance_x: metrics.advance_width.round() as i16,
            bearing_x: metrics.xmin as i16,
            bearing_y: metrics.ymin as i16,
            width: metrics.width as u16,
            height: metrics.height as u16,
            row_stride,
            bitmap,
        });
    }
    Ok(assets)
}

fn rasterize_one(font: &Font, px: f32, glyph_id: u32) -> Result<(Metrics, Vec<u8>), String> {
    let glyph_index =
        u16::try_from(glyph_id).map_err(|_| format!("glyph id too large: {glyph_id}"))?;
    Ok(font.rasterize_indexed(glyph_index, px))
}

fn coverage_to_one_bpp(grayscale: &[u8], width: usize, height: usize) -> (Vec<u8>, u16) {
    let row_stride = width.div_ceil(8);
    let mut out = vec![0u8; row_stride * height];
    for y in 0..height {
        for x in 0..width {
            if grayscale[y * width + x] >= 96 {
                out[y * row_stride + x / 8] |= 1 << (7 - (x & 7));
            }
        }
    }
    (out, row_stride as u16)
}

fn glyph_ids_for_font(page: &PreparedPage, font_id: u32) -> BTreeSet<u32> {
    page.glyphs
        .iter()
        .filter(|glyph| glyph.font_id == font_id)
        .map(|glyph| glyph.glyph_id)
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn write_page_font_ids(
    files: &mut Vec<(String, Vec<u8>)>,
    page_index: usize,
    prefix: char,
    script_code: u16,
    font: &Font,
    size: f32,
    ids: &BTreeSet<u32>,
    max_font_bytes: &mut usize,
) -> Result<(), String> {
    if ids.is_empty() {
        return Ok(());
    }
    let assets = rasterize_used_glyphs(font, size, ids.iter().copied())?;
    let vfnt = build_vfnt(script_code, size, &assets)?;
    validate_vfnt(&vfnt)?;
    if vfnt.len() > MAX_FONT_BYTES {
        return Err(format!(
            "page-local font for page {page_index} is {} bytes; firmware limit is {MAX_FONT_BYTES}",
            vfnt.len()
        ));
    }
    *max_font_bytes = (*max_font_bytes).max(vfnt.len());
    let file_name = page_local_file_name(prefix, page_index, "VFN")?;
    files.push((file_name, vfnt));
    Ok(())
}

fn validate_page_references(
    page: &PreparedPage,
    ids_by_script: &[BTreeSet<u32>],
) -> Result<(), String> {
    for glyph in &page.glyphs {
        let script = Script::from_font_id(glyph.font_id)
            .ok_or_else(|| format!("VRN references unknown font slot {}", glyph.font_id))?;
        if !ids_by_script[script.index()].contains(&glyph.glyph_id) {
            return Err(format!("VRN references missing glyph {}", glyph.glyph_id));
        }
    }
    Ok(())
}

fn page_local_file_name(prefix: char, page: usize, extension: &str) -> Result<String, String> {
    if !prefix.is_ascii_alphanumeric()
        || extension.len() != 3
        || !extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
        || page >= PAGE_LOCAL_CAPACITY
    {
        return Err("invalid page-local cache file name".to_string());
    }
    let mut value = page;
    let mut digits = [b'0'; PAGE_LOCAL_DIGITS];
    for slot in digits.iter_mut().rev() {
        let digit = (value % 36) as u8;
        *slot = if digit < 10 {
            b'0' + digit
        } else {
            b'A' + (digit - 10)
        };
        value /= 36;
    }
    let stem =
        String::from_utf8(digits.to_vec()).map_err(|_| "base36 encode failed".to_string())?;
    Ok(format!("{prefix}{stem}.{extension}"))
}

fn meta_value(value: &str) -> String {
    value.replace('\r', " ").replace('\n', " ")
}

fn build_vfnt(script_code: u16, pixel_size: f32, glyphs: &[GlyphAsset]) -> Result<Vec<u8>, String> {
    if glyphs.is_empty() {
        return Err("font has no used glyphs".to_string());
    }
    let mut sorted = glyphs.to_vec();
    sorted.sort_by_key(|glyph| glyph.glyph_id);

    let metrics_offset = VFNT_HEADER_LEN;
    let bitmap_index_offset = metrics_offset + sorted.len() * VFNT_METRICS_LEN;
    let bitmap_data_offset = bitmap_index_offset + sorted.len() * VFNT_BITMAP_LEN;
    let mut metrics = Vec::new();
    let mut bitmap_index = Vec::new();
    let mut bitmap_data = Vec::new();
    for glyph in &sorted {
        let offset = bitmap_data.len() as u32;
        bitmap_data.extend_from_slice(&glyph.bitmap);
        put_u32(&mut metrics, glyph.glyph_id);
        put_i16(&mut metrics, glyph.advance_x);
        put_i16(&mut metrics, 0);
        put_i16(&mut metrics, glyph.bearing_x);
        put_i16(&mut metrics, glyph.bearing_y);
        put_u16(&mut metrics, glyph.width);
        put_u16(&mut metrics, glyph.height);

        put_u32(&mut bitmap_index, glyph.glyph_id);
        put_u32(&mut bitmap_index, offset);
        put_u32(&mut bitmap_index, glyph.bitmap.len() as u32);
        put_u16(&mut bitmap_index, glyph.row_stride);
        put_u16(&mut bitmap_index, 0);
    }

    let line_height = (pixel_size.ceil() as u16).saturating_add(8);
    let ascent = pixel_size.ceil() as i16;
    let descent = -((line_height as i16).saturating_sub(ascent));
    let mut out = Vec::new();
    out.extend_from_slice(VFNT_MAGIC);
    put_u16(&mut out, VFNT_VERSION);
    put_u16(&mut out, VFNT_HEADER_LEN as u16);
    put_u32(&mut out, 0);
    put_u16(&mut out, pixel_size.round() as u16);
    put_u16(&mut out, line_height);
    put_i16(&mut out, ascent);
    put_i16(&mut out, descent);
    put_u32(&mut out, sorted.len() as u32);
    put_u32(&mut out, metrics_offset as u32);
    put_u32(&mut out, bitmap_index_offset as u32);
    put_u32(&mut out, bitmap_data_offset as u32);
    put_u32(&mut out, bitmap_data.len() as u32);
    put_u16(&mut out, script_code);
    put_u16(&mut out, VFNT_ONE_BPP);
    out.extend(metrics);
    out.extend(bitmap_index);
    out.extend(bitmap_data);
    Ok(out)
}

fn build_vrun(page: &PreparedPage, width: u16, height: u16) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(VRUN_HEADER_LEN + page.glyphs.len() * VRUN_RECORD_LEN);
    out.extend_from_slice(VRUN_MAGIC);
    put_u16(&mut out, VRUN_VERSION);
    put_u16(&mut out, VRUN_HEADER_LEN as u16);
    put_u32(&mut out, page.glyphs.len() as u32);
    put_u16(&mut out, width);
    put_u16(&mut out, height);
    put_u32(&mut out, 0);
    for glyph in &page.glyphs {
        put_u32(&mut out, glyph.font_id);
        put_u32(&mut out, glyph.glyph_id);
        put_i16(&mut out, glyph.x);
        put_i16(&mut out, glyph.y);
        put_i16(&mut out, glyph.advance_x);
        put_i16(&mut out, glyph.advance_y);
        put_u32(&mut out, glyph.cluster);
    }
    Ok(out)
}

fn validate_vfnt(data: &[u8]) -> Result<(), String> {
    if data.len() < VFNT_HEADER_LEN {
        return Err("VFNT header is truncated".to_string());
    }
    if &data[0..4] != VFNT_MAGIC {
        return Err("VFNT magic is invalid".to_string());
    }
    if read_u16(data, 4)? != VFNT_VERSION {
        return Err("VFNT version is unsupported".to_string());
    }
    if read_u16(data, 42)? != VFNT_ONE_BPP {
        return Err("VFNT bitmap format is unsupported".to_string());
    }
    let count = read_u32(data, 20)? as usize;
    let metrics_offset = read_u32(data, 24)? as usize;
    let bitmap_index_offset = read_u32(data, 28)? as usize;
    let bitmap_data_offset = read_u32(data, 32)? as usize;
    let bitmap_data_len = read_u32(data, 36)? as usize;
    checked_range(data.len(), metrics_offset, count * VFNT_METRICS_LEN)?;
    checked_range(data.len(), bitmap_index_offset, count * VFNT_BITMAP_LEN)?;
    checked_range(data.len(), bitmap_data_offset, bitmap_data_len)?;
    for index in 0..count {
        let off = bitmap_index_offset + index * VFNT_BITMAP_LEN;
        let bitmap_offset = read_u32(data, off + 4)? as usize;
        let bitmap_len = read_u32(data, off + 8)? as usize;
        checked_range(bitmap_data_len, bitmap_offset, bitmap_len)?;
    }
    Ok(())
}

#[cfg(test)]
fn vfnt_glyph_ids(data: &[u8]) -> Result<BTreeSet<u32>, String> {
    validate_vfnt(data)?;
    let count = read_u32(data, 20)? as usize;
    let metrics_offset = read_u32(data, 24)? as usize;
    let mut ids = BTreeSet::new();
    for index in 0..count {
        ids.insert(read_u32(data, metrics_offset + index * VFNT_METRICS_LEN)?);
    }
    Ok(ids)
}

fn checked_range(total: usize, start: usize, len: usize) -> Result<(), String> {
    let end = start
        .checked_add(len)
        .ok_or_else(|| "range overflows".to_string())?;
    if start <= total && end <= total {
        Ok(())
    } else {
        Err("range is outside buffer".to_string())
    }
}

/// FNV-1a folder name the X4 Reader uses for `/FCACHE/<BOOKID>/`.
pub fn book_folder_for_path(path: &str) -> String {
    let mut value: u32 = 0x811C9DC5;
    for byte in normalized_path_key(path).bytes() {
        value ^= u32::from(byte);
        value = value.wrapping_mul(0x01000193);
    }
    format!("{value:08X}")
}

fn normalized_path_key(path: &str) -> String {
    path.chars()
        .map(|ch| if ch == '\\' { '/' } else { ch })
        .flat_map(char::to_lowercase)
        .collect()
}

fn scale_i32(value: i32, scale: f32) -> i16 {
    (value as f32 * scale)
        .round()
        .clamp(i16::MIN as f32, i16::MAX as f32) as i16
}

fn put_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_i16(out: &mut Vec<u8>, value: i16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn read_u16(data: &[u8], offset: usize) -> Result<u16, String> {
    let bytes = data
        .get(offset..offset + 2)
        .ok_or_else(|| "read past end".to_string())?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32, String> {
    let bytes = data
        .get(offset..offset + 4)
        .ok_or_else(|| "read past end".to_string())?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_existing_reader_book_id_policy() {
        assert_eq!(book_folder_for_path("MIXED.TXT"), "5E3BBD2E");
        assert_eq!(
            book_folder_for_path("Books\\MIXED.TXT"),
            book_folder_for_path("books/mixed.txt")
        );
    }

    #[test]
    fn splits_latin_and_devanagari_runs() {
        let runs = split_script_runs("Om ॐ नमः", &|_, _| false);
        assert_eq!(runs[0].script, Script::Latin);
        assert_eq!(runs[1].script, Script::Devanagari);
    }

    #[test]
    fn splits_devanagari_and_gujarati_runs() {
        let runs = split_script_runs("नमः ગુજરાતી", &|_, _| false);
        assert!(runs.iter().any(|run| run.script == Script::Devanagari));
        assert!(runs.iter().any(|run| run.script == Script::Gujarati));
    }

    #[test]
    fn classifies_vedic_marks_as_devanagari() {
        assert_eq!(script_for_char('\u{1CD0}'), Script::Devanagari);
        assert_eq!(script_for_char('\u{A8E0}'), Script::Devanagari);
    }

    #[test]
    fn generates_page_local_fat_83_names() {
        assert_eq!(page_local_file_name('P', 0, "VRN").unwrap(), "P00000.VRN");
        assert_eq!(page_local_file_name('D', 35, "VFN").unwrap(), "D0000Z.VFN");
        assert_eq!(page_local_file_name('G', 36, "VFN").unwrap(), "G00010.VFN");
    }

    #[test]
    fn generated_vfnt_contains_non_empty_bitmap() {
        let glyph = GlyphAsset {
            glyph_id: 42,
            advance_x: 5,
            bearing_x: 0,
            bearing_y: 0,
            width: 3,
            height: 2,
            row_stride: 1,
            bitmap: vec![0b1110_0000, 0b1010_0000],
        };
        let data = build_vfnt(SCRIPT_LATIN, 18.0, &[glyph]).unwrap();
        validate_vfnt(&data).unwrap();
        assert!(vfnt_glyph_ids(&data).unwrap().contains(&42));
        assert!(data.ends_with(&[0b1110_0000, 0b1010_0000]));
    }

    #[test]
    fn page_budget_splits_before_firmware_glyph_limit() {
        let resource = GlyphResource {
            font_id: FONT_LATIN,
            glyph_id: 1,
            bitmap_bytes: 1,
        };
        let mut budget = PageBudget::default();
        for _ in 0..MAX_PAGE_GLYPHS {
            assert!(budget.add(&[resource]).unwrap());
        }
        assert!(!budget.add(&[resource]).unwrap());
        assert_eq!(budget.glyph_count, MAX_PAGE_GLYPHS);
    }

    #[test]
    fn page_budget_counts_repeated_bitmap_once() {
        let resource = GlyphResource {
            font_id: FONT_DEVANAGARI,
            glyph_id: 42,
            bitmap_bytes: 9,
        };
        let mut budget = PageBudget::default();
        assert!(budget.add(&[resource]).unwrap());
        let font_bytes = budget.font_bytes[1];
        assert!(budget.add(&[resource]).unwrap());
        assert_eq!(budget.font_bytes[1], font_bytes);
        assert_eq!(budget.glyph_count, 2);
    }

    #[test]
    fn page_budget_rejects_page_local_font_overflow() {
        let resource = GlyphResource {
            font_id: FONT_GUJARATI,
            glyph_id: 7,
            bitmap_bytes: MAX_FONT_BYTES,
        };
        let mut budget = PageBudget::default();
        assert!(!budget.add(&[resource]).unwrap());
        assert_eq!(budget.glyph_count, 0);
    }

    #[test]
    fn generated_vrun_references_multiple_positioned_glyphs() {
        let page = PreparedPage {
            glyphs: vec![
                PositionedGlyph {
                    font_id: FONT_LATIN,
                    glyph_id: 1,
                    x: 0,
                    y: 0,
                    advance_x: 6,
                    advance_y: 0,
                    cluster: 0,
                },
                PositionedGlyph {
                    font_id: FONT_DEVANAGARI,
                    glyph_id: 2,
                    x: 8,
                    y: 1,
                    advance_x: 10,
                    advance_y: 0,
                    cluster: 1,
                },
            ],
        };
        let data = build_vrun(&page, 464, 730).unwrap();
        assert_eq!(&data[0..4], VRUN_MAGIC);
        assert_eq!(read_u32(&data, 8).unwrap(), 2);
        assert_eq!(data.len(), VRUN_HEADER_LEN + 2 * VRUN_RECORD_LEN);
    }

    #[test]
    fn classifies_every_supported_indic_script() {
        for (ch, script) in [
            ('অ', Script::Bengali),
            ('ਪ', Script::Gurmukhi),
            ('ଓ', Script::Odia),
            ('த', Script::Tamil),
            ('త', Script::Telugu),
            ('ಕ', Script::Kannada),
            ('മ', Script::Malayalam),
            ('ᱚ', Script::OlChiki),
            ('ꯃ', Script::MeeteiMayek),
            ('A', Script::Latin),
            ('1', Script::Latin),
        ] {
            assert_eq!(script_for_char(ch), script, "{ch}");
        }
    }

    #[test]
    fn font_ids_and_prefixes_are_stable_and_unique() {
        assert_eq!(Script::Latin.font_id(), FONT_LATIN);
        assert_eq!(Script::Devanagari.font_id(), FONT_DEVANAGARI);
        assert_eq!(Script::Gujarati.font_id(), FONT_GUJARATI);
        let mut prefixes = SCRIPTS.map(Script::file_prefix).to_vec();
        prefixes.sort_unstable();
        prefixes.dedup();
        assert_eq!(prefixes.len(), SCRIPT_COUNT);
        assert!(!prefixes.contains(&'P'));
        for script in SCRIPTS {
            assert_eq!(Script::from_font_id(script.font_id()), Some(script));
        }
        assert_eq!(Script::from_font_id(0), None);
        assert_eq!(Script::from_font_id(SCRIPT_COUNT as u32 + 1), None);
    }

    #[test]
    fn bengali_keeps_danda_when_its_font_has_it() {
        let runs = split_script_runs("আমি। ok", &|_, _| true);
        assert_eq!(runs[0].script, Script::Bengali);
        assert_eq!(runs[0].text, "আমি।");
        let runs = split_script_runs("আমি।", &|_, _| false);
        assert_eq!(runs[1].script, Script::Devanagari);
        // Gujarati keeps the original behaviour: the danda uses the Devanagari font.
        let runs = split_script_runs("હું।", &|_, _| true);
        assert_eq!(runs[1].script, Script::Devanagari);
    }

    #[test]
    fn joiners_stay_inside_the_indic_run() {
        let runs = split_script_runs("क्\u{200D}ष", &|_, _| false);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].script, Script::Devanagari);
    }

    #[test]
    fn page_budget_starts_new_page_before_a_fourth_font() {
        let mut budget = PageBudget::default();
        for script in [Script::Latin, Script::Tamil, Script::Telugu] {
            let resource = GlyphResource {
                font_id: script.font_id(),
                glyph_id: 5,
                bitmap_bytes: 4,
            };
            assert!(budget.add(&[resource]).unwrap());
        }
        let fourth = GlyphResource {
            font_id: Script::Kannada.font_id(),
            glyph_id: 5,
            bitmap_bytes: 4,
        };
        assert!(!budget.add(&[fourth]).unwrap());
        assert_eq!(budget.font_count(), MAX_PAGE_FONTS);
    }

    #[test]
    fn lists_scripts_used_by_text() {
        assert_eq!(
            scripts_in_text("Hi नमस्ते வணக்கம்"),
            vec![Script::Latin, Script::Devanagari, Script::Tamil]
        );
    }
}
