use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

const HEADER_SIZE: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Image(ImageFormat),
    Video(VideoFormat),
    Audio(AudioFormat),
    Document(DocumentFormat),
    Archive(ArchiveFormat),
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
            Self::Unknown => "type inconnu",
        }
    }
}

pub fn detect_file(path: impl AsRef<Path>) -> io::Result<FileKind> {
    let mut header = Vec::with_capacity(HEADER_SIZE);
    File::open(path)?
        .take(HEADER_SIZE as u64)
        .read_to_end(&mut header)?;

    Ok(detect_header(&header))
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
    } else {
        FileKind::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::{ArchiveFormat, AudioFormat, FileKind, ImageFormat, VideoFormat, detect_header};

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
        assert_eq!(detect_header(b"plain text"), FileKind::Unknown);
    }

    #[test]
    fn distinguishes_aac_headers_from_mp3_frames() {
        assert_eq!(
            detect_header(b"\xff\xf1\x50\x80"),
            FileKind::Audio(AudioFormat::Aac)
        );
    }
}
