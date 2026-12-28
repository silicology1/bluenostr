//! Shared Typst compiler world for rendering Typst markup.
//!
//! Used by the Typst quiz module (HTML rendering with `typst-html` 0.15.1)
//! and by the study-notes PDF export (`typst-pdf`).

use std::sync::OnceLock;

use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook, FontInfo};
use typst::utils::LazyHash;
use typst::{Feature, Features, Library, LibraryExt, World};
use typst_html::{HtmlDocument, HtmlOptions};

/// Compiles Typst markup to a full HTML document string.
pub fn compile_typst_to_html(source: &str) -> Result<String, String> {
    let world = TypstWorld::new(source, Target::Html);
    let warned = typst::compile::<HtmlDocument>(&world);
    let document = warned.output.map_err(|d| format_diagnostics(&d))?;
    typst_html::html(&document, &HtmlOptions::default()).map_err(|d| format_diagnostics(&d))
}

#[cfg(not(target_arch = "wasm32"))]
/// Compiles Typst markup to PDF bytes.
pub fn compile_typst_to_pdf(source: &str) -> Result<Vec<u8>, String> {
    use typst_layout::PagedDocument;
    use typst_pdf::PdfOptions;

    let world = TypstWorld::new(source, Target::Paged);
    let warned = typst::compile::<PagedDocument>(&world);
    let document = warned.output.map_err(|d| format_diagnostics(&d))?;
    typst_pdf::pdf(&document, &PdfOptions::default()).map_err(|d| format_diagnostics(&d))
}

fn format_diagnostics(diagnostics: &[typst::diag::SourceDiagnostic]) -> String {
    diagnostics
        .iter()
        .map(|d| d.message.to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Clone, Copy)]
enum Target {
    Html,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Paged,
}

impl Target {
    fn library(self) -> &'static LazyHash<Library> {
        match self {
            Target::Html => HTML_LIBRARY.get_or_init(|| {
                let features: Features = std::iter::once(Feature::Html).collect();
                LazyHash::new(Library::builder().with_features(features).build())
            }),
            Target::Paged => PAGED_LIBRARY.get_or_init(|| LazyHash::new(Library::default())),
        }
    }
}

static HTML_LIBRARY: OnceLock<LazyHash<Library>> = OnceLock::new();
static PAGED_LIBRARY: OnceLock<LazyHash<Library>> = OnceLock::new();

struct TypstWorld {
    main_id: FileId,
    main_source: Source,
    library: &'static LazyHash<Library>,
    font_storage: &'static FontStorage,
}

impl TypstWorld {
    fn new(source: &str, target: Target) -> Self {
        let main_id = FileId::new(RootedPath::new(
            VirtualRoot::Project,
            VirtualPath::new("/main.typ").expect("valid main typst path"),
        ));
        let main_source = Source::new(main_id, source.to_string());
        Self {
            main_id,
            main_source,
            library: target.library(),
            font_storage: FontStorage::global(),
        }
    }
}

impl World for TypstWorld {
    fn library(&self) -> &LazyHash<Library> {
        self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.font_storage.book
    }

    fn main(&self) -> FileId {
        self.main_id
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main_id {
            Ok(self.main_source.clone())
        } else {
            Err(FileError::NotFound(id.vpath().get_without_slash().into()))
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        Err(FileError::NotFound(id.vpath().get_without_slash().into()))
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.font_storage.fonts.get(index)?.get()
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

struct FontSlot {
    data: Bytes,
    index: u32,
    font: OnceLock<Option<Font>>,
}

impl FontSlot {
    fn new(data: Bytes, index: u32) -> Self {
        Self {
            data,
            index,
            font: OnceLock::new(),
        }
    }

    fn get(&self) -> Option<Font> {
        self.font
            .get_or_init(|| Font::new(self.data.clone(), self.index))
            .clone()
    }
}

struct FontStorage {
    book: LazyHash<FontBook>,
    fonts: Vec<FontSlot>,
}

static FONT_STORAGE: OnceLock<FontStorage> = OnceLock::new();

impl FontStorage {
    fn global() -> &'static Self {
        FONT_STORAGE.get_or_init(|| {
            let mut book = FontBook::new();
            let mut fonts = Vec::new();
            for data in typst_assets::fonts() {
                let bytes = Bytes::new(data);
                add_font_data(&mut book, &mut fonts, bytes);
            }
            FontStorage {
                book: LazyHash::new(book),
                fonts,
            }
        })
    }
}

fn add_font_data(book: &mut FontBook, fonts: &mut Vec<FontSlot>, data: Bytes) {
    for index in 0_u32.. {
        match FontInfo::new(data.as_slice(), index) {
            Some(info) => {
                book.push(info);
                fonts.push(FontSlot::new(data.clone(), index));
            }
            None => break,
        }
    }
}
