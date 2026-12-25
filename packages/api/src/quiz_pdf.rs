//! Markdown-to-PDF conversion for study notes via `mdxport`.
//!
//! We use mdxport's frontmatter/conversion/template stages and compile the
//! resulting Typst document to PDF in memory. This mirrors
//! `mdxport::markdown_to_pdf` without its temp-file round-trip, which does
//! not work on wasm or mobile sandboxes.

use std::sync::OnceLock;

use mdxport::{
    compose_document, convert_markdown_to_typst, split_frontmatter, ConvertOptions, Options,
};
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime};
use typst::layout::PagedDocument;
use typst::syntax::{FileId, Source, VirtualPath};
use typst::text::{Font, FontBook, FontInfo};
use typst::utils::LazyHash;
use typst::{Library, World};
use typst_pdf::PdfOptions;

pub(crate) fn markdown_to_pdf(markdown: &str, options: &Options) -> Result<Vec<u8>, String> {
    let parsed = split_frontmatter(markdown).map_err(|e| format!("frontmatter: {e}"))?;
    let converted = convert_markdown_to_typst(
        &parsed.body,
        &parsed.frontmatter,
        &ConvertOptions {
            title_override: options.title.clone(),
            author_override: options.author.clone(),
            lang_override: options.lang.clone(),
            force_toc: options.toc,
        },
    )
    .map_err(|e| format!("convert: {e}"))?;

    let typst_source = if let Some(ref custom) = options.custom_template {
        mdxport::template::compose_document_with_custom(
            custom,
            converted.title.as_deref(),
            &converted.authors,
            &converted.lang,
            converted.toc,
            &converted.body,
        )
    } else {
        compose_document(
            options.style,
            converted.title.as_deref(),
            &converted.authors,
            &converted.lang,
            converted.toc,
            &converted.body,
        )
    };

    compile_typst_to_pdf(&typst_source)
}

fn compile_typst_to_pdf(source: &str) -> Result<Vec<u8>, String> {
    let world = MdxportWorld::new(source);
    let warned = typst::compile::<PagedDocument>(&world);
    let document = warned.output.map_err(|diagnostics| {
        diagnostics
            .iter()
            .map(|d| d.message.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    let options = PdfOptions::default();
    typst_pdf::pdf(&document, &options).map_err(|diagnostics| {
        diagnostics
            .iter()
            .map(|d| d.message.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    })
}

struct MdxportWorld {
    library: LazyHash<Library>,
    main_id: FileId,
    main_source: Source,
    font_storage: &'static FontStorage,
}

impl MdxportWorld {
    fn new(source: &str) -> Self {
        let main_id = FileId::new(None, VirtualPath::new("/main.typ"));
        let main_source = Source::new(main_id, source.to_string());
        Self {
            library: LazyHash::new(Library::default()),
            main_id,
            main_source,
            font_storage: FontStorage::global(),
        }
    }
}

impl World for MdxportWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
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
            Err(FileError::NotFound(id.vpath().as_rootless_path().into()))
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        Err(FileError::NotFound(id.vpath().as_rootless_path().into()))
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.font_storage.fonts.get(index)?.get()
    }

    fn today(&self, _offset: Option<i64>) -> Option<Datetime> {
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
