use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

const HEADER_SIZE: usize = 8192;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Image(ImageFormat),
    Video(VideoFormat),
    Audio(AudioFormat),
    Document(DocumentFormat),
    Archive(ArchiveFormat),
    Text(TextFormat),
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Gif,
    WebP,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoFormat {
    Mp4,
    Matroska,
    Avi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioFormat {
    Mp3,
    Flac,
    Wav,
    Ogg,
    Aac,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentFormat {
    Pdf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    Zip,
    Gzip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextFormat {
    Plain,
    SourceCode,
    Markup,
    Configuration,
}

impl FileKind {
    pub fn description(self) -> &'static str {
        match self {
            Self::Image(ImageFormat::Png) => "image PNG",
            Self::Image(ImageFormat::Jpeg) => "image JPEG",
            Self::Image(ImageFormat::Gif) => "image GIF",
            Self::Image(ImageFormat::WebP) => "image WebP",
            Self::Video(VideoFormat::Mp4) => "vidéo MP4",
            Self::Video(VideoFormat::Matroska) => "vidéo Matroska/WebM",
            Self::Video(VideoFormat::Avi) => "vidéo AVI",
            Self::Audio(AudioFormat::Mp3) => "audio MP3",
            Self::Audio(AudioFormat::Flac) => "audio FLAC",
            Self::Audio(AudioFormat::Wav) => "audio WAV",
            Self::Audio(AudioFormat::Ogg) => "audio Ogg",
            Self::Audio(AudioFormat::Aac) => "audio AAC",
            Self::Document(DocumentFormat::Pdf) => "document PDF",
            Self::Archive(ArchiveFormat::Zip) => "archive ZIP",
            Self::Archive(ArchiveFormat::Gzip) => "archive GZIP",
            Self::Text(TextFormat::Plain) => "texte brut",
            Self::Text(TextFormat::SourceCode) => "code source",
            Self::Text(TextFormat::Markup) => "texte balisé",
            Self::Text(TextFormat::Configuration) => "fichier de configuration",
            Self::Unknown => "type inconnu",
        }
    }
}

pub fn detect_file(path: impl AsRef<Path>) -> io::Result<FileKind> {
    let path = path.as_ref();
    let mut header = Vec::with_capacity(HEADER_SIZE);
    File::open(path)?
        .take(HEADER_SIZE as u64)
        .read_to_end(&mut header)?;

    let kind = detect_header(&header);
    let extension_format = text_format_for_path(path);
    Ok(match kind {
        FileKind::Text(TextFormat::Plain) => {
            FileKind::Text(extension_format.unwrap_or(TextFormat::Plain))
        }
        FileKind::Unknown => match extension_format {
            Some(format) if looks_like_legacy_text(&header) => FileKind::Text(format),
            _ => FileKind::Unknown,
        },
        kind => kind,
    })
}

pub fn detect_header(header: &[u8]) -> FileKind {
    if header.starts_with(b"\x89PNG\r\n\x1a\n") {
        FileKind::Image(ImageFormat::Png)
    } else if header.starts_with(b"\xff\xd8\xff") {
        FileKind::Image(ImageFormat::Jpeg)
    } else if header.starts_with(b"GIF87a") || header.starts_with(b"GIF89a") {
        FileKind::Image(ImageFormat::Gif)
    } else if header.starts_with(b"RIFF") && header.get(8..12) == Some(b"WEBP") {
        FileKind::Image(ImageFormat::WebP)
    } else if header.get(4..8) == Some(b"ftyp") {
        FileKind::Video(VideoFormat::Mp4)
    } else if header.starts_with(b"\x1a\x45\xdf\xa3") {
        FileKind::Video(VideoFormat::Matroska)
    } else if header.starts_with(b"RIFF") && header.get(8..12) == Some(b"AVI ") {
        FileKind::Video(VideoFormat::Avi)
    } else if header.starts_with(b"fLaC") {
        FileKind::Audio(AudioFormat::Flac)
    } else if header.starts_with(b"RIFF") && header.get(8..12) == Some(b"WAVE") {
        FileKind::Audio(AudioFormat::Wav)
    } else if header.starts_with(b"OggS") {
        FileKind::Audio(AudioFormat::Ogg)
    } else if header.starts_with(b"ID3")
        || header.get(..2).is_some_and(|bytes| {
            bytes[0] == 0xff && bytes[1] & 0xe0 == 0xe0 && bytes[1] & 0x06 != 0
        })
    {
        FileKind::Audio(AudioFormat::Mp3)
    } else if header
        .get(..2)
        .is_some_and(|bytes| bytes[0] == 0xff && bytes[1] & 0xf6 == 0xf0)
    {
        FileKind::Audio(AudioFormat::Aac)
    } else if header.starts_with(b"%PDF-") {
        FileKind::Document(DocumentFormat::Pdf)
    } else if header.starts_with(b"PK\x03\x04") {
        FileKind::Archive(ArchiveFormat::Zip)
    } else if header.starts_with(b"\x1f\x8b") {
        FileKind::Archive(ArchiveFormat::Gzip)
    } else if looks_like_text(header) {
        FileKind::Text(TextFormat::Plain)
    } else {
        FileKind::Unknown
    }
}

fn looks_like_text(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }

    let valid_text = match std::str::from_utf8(bytes) {
        Ok(_) => bytes,
        Err(error) if error.error_len().is_none() => &bytes[..error.valid_up_to()],
        Err(_) => return false,
    };
    if valid_text.is_empty() {
        return false;
    }

    let controls = valid_text
        .iter()
        .filter(|byte| matches!(**byte, 0x00..=0x08 | 0x0b..=0x0c | 0x0e..=0x1f | 0x7f))
        .count();

    controls * 100 < valid_text.len() * 5
}

fn looks_like_legacy_text(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }

    let controls = bytes
        .iter()
        .filter(|byte| matches!(**byte, 0x00..=0x08 | 0x0b..=0x0c | 0x0e..=0x1f | 0x7f))
        .count();

    controls * 100 < bytes.len() * 5
}

fn text_format_for_path(path: &Path) -> Option<TextFormat> {
    let file_name = path.file_name()?.to_string_lossy().to_ascii_lowercase();

    if matches!(
        file_name.as_str(),
        "makefile" | "dockerfile" | "justfile" | "cmakelists.txt"
    ) {
        return Some(TextFormat::SourceCode);
    }
    if matches!(
        file_name.as_str(),
        ".bashrc"
            | ".zshrc"
            | ".profile"
            | ".gitignore"
            | ".gitattributes"
            | ".gitmodules"
            | ".editorconfig"
    ) {
        return Some(TextFormat::Configuration);
    }
    if matches!(
        file_name.as_str(),
        "readme" | "license" | "licence" | "changelog" | "copying" | "authors" | "news"
    ) {
        return Some(TextFormat::Plain);
    }

    let extension = path.extension()?.to_string_lossy().to_ascii_lowercase();
    let format = match extension.as_str() {
        "rs" | "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "hxx" | "go" | "py" | "pyw" | "js"
        | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "java" | "kt" | "kts" | "scala" | "cs" | "fs"
        | "fsx" | "php" | "rb" | "swift" | "lua" | "pl" | "pm" | "r" | "jl" | "ex" | "exs"
        | "erl" | "hrl" | "hs" | "lhs" | "ml" | "mli" | "clj" | "cljs" | "cljc" | "dart"
        | "sql" | "sh" | "bash" | "zsh" | "fish" | "ps1" | "bat" | "cmd" | "vue" | "svelte" => {
            TextFormat::SourceCode
        }
        "md" | "markdown" | "rst" | "adoc" | "asciidoc" | "html" | "htm" | "xml" | "xhtml"
        | "css" | "scss" | "sass" | "less" | "tex" | "org" => TextFormat::Markup,
        "json" | "jsonc" | "json5" | "yaml" | "yml" | "toml" | "ini" | "cfg" | "conf"
        | "properties" | "env" | "lock" | "desktop" | "service" => TextFormat::Configuration,
        "txt" | "text" | "diz" | "nfo" | "log" | "readme" | "license" | "licence" | "changes"
        | "authors" | "csv" | "tsv" => TextFormat::Plain,
        _ => return None,
    };

    Some(format)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{
        ArchiveFormat, AudioFormat, FileKind, ImageFormat, TextFormat, VideoFormat, detect_file,
        detect_header, text_format_for_path,
    };

    #[test]
    fn identifies_common_media_signatures_without_using_extensions() {
        assert_eq!(
            detect_header(b"\x89PNG\r\n\x1a\nrest"),
            FileKind::Image(ImageFormat::Png)
        );
        assert_eq!(
            detect_header(b"\xff\xd8\xffrest"),
            FileKind::Image(ImageFormat::Jpeg)
        );
        assert_eq!(
            detect_header(b"\x00\x00\x00\x18ftypisom"),
            FileKind::Video(VideoFormat::Mp4)
        );
        assert_eq!(
            detect_header(b"fLaC\x00\x00\x00\x22"),
            FileKind::Audio(AudioFormat::Flac)
        );
    }

    #[test]
    fn identifies_archives_and_unknown_files() {
        assert_eq!(
            detect_header(b"PK\x03\x04archive"),
            FileKind::Archive(ArchiveFormat::Zip)
        );
        assert_eq!(
            detect_header(b"plain text"),
            FileKind::Text(TextFormat::Plain)
        );
        assert_eq!(detect_header(&[0, 1, 2, 0, 0]), FileKind::Unknown);
    }

    #[test]
    fn distinguishes_aac_headers_from_mp3_frames() {
        assert_eq!(
            detect_header(b"\xff\xf1\x50\x80"),
            FileKind::Audio(AudioFormat::Aac)
        );
    }

    #[test]
    fn recognizes_common_source_and_text_extensions() {
        assert_eq!(
            text_format_for_path(Path::new("src/main.rs")),
            Some(TextFormat::SourceCode)
        );
        assert_eq!(
            text_format_for_path(Path::new("README.NFO")),
            Some(TextFormat::Plain)
        );
        assert_eq!(
            text_format_for_path(Path::new("settings.toml")),
            Some(TextFormat::Configuration)
        );
        assert_eq!(
            text_format_for_path(Path::new("manual.md")),
            Some(TextFormat::Markup)
        );
    }

    #[test]
    fn detects_text_file_type_from_content_and_extension() {
        let path = std::env::temp_dir().join(format!("chaos-fm-source-{}.rs", std::process::id()));
        std::fs::write(&path, "fn main() {}\n").unwrap();

        assert_eq!(
            detect_file(&path).unwrap(),
            FileKind::Text(TextFormat::SourceCode)
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn recognizes_legacy_nfo_text_but_not_binary_data_with_a_text_extension() {
        let nfo_path =
            std::env::temp_dir().join(format!("chaos-fm-test-{}.nfo", std::process::id()));
        std::fs::write(&nfo_path, b"NFO art: \xb0\xb1\xb2\n").unwrap();
        assert_eq!(
            detect_file(&nfo_path).unwrap(),
            FileKind::Text(TextFormat::Plain)
        );
        std::fs::remove_file(nfo_path).unwrap();

        let binary_path =
            std::env::temp_dir().join(format!("chaos-fm-test-{}.txt", std::process::id()));
        std::fs::write(&binary_path, [0, 1, 2, 0, 4, 5]).unwrap();
        assert_eq!(detect_file(&binary_path).unwrap(), FileKind::Unknown);
        std::fs::remove_file(binary_path).unwrap();
    }
}
