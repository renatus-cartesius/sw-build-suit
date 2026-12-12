//! zip and tar.gz archives of (path, content) pairs. Entries are validated like any file path.

use std::io::{Cursor, Read, Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Zip,
    TarGz,
}

impl Format {
    pub fn parse(s: &str) -> Option<Format> {
        match s.to_ascii_lowercase().as_str() {
            "zip" => Some(Format::Zip),
            "tar.gz" | "tgz" | "targz" => Some(Format::TarGz),
            _ => None,
        }
    }

    /// Guess from a file name or the first bytes.
    pub fn detect(name: Option<&str>, bytes: &[u8]) -> Option<Format> {
        if let Some(n) = name {
            let n = n.to_ascii_lowercase();
            if n.ends_with(".zip") {
                return Some(Format::Zip);
            }
            if n.ends_with(".tar.gz") || n.ends_with(".tgz") {
                return Some(Format::TarGz);
            }
        }
        if bytes.starts_with(b"PK\x03\x04") {
            Some(Format::Zip)
        } else if bytes.starts_with(&[0x1f, 0x8b]) {
            Some(Format::TarGz)
        } else {
            None
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            Format::Zip => "zip",
            Format::TarGz => "tar.gz",
        }
    }

    pub fn mime(&self) -> &'static str {
        match self {
            Format::Zip => "application/zip",
            Format::TarGz => "application/gzip",
        }
    }
}

pub fn write(format: Format, files: &[(String, Vec<u8>)]) -> std::io::Result<Vec<u8>> {
    match format {
        Format::Zip => {
            let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
            let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for (p, d) in files {
                z.start_file(p.as_str(), opt).map_err(std::io::Error::other)?;
                z.write_all(d)?;
            }
            Ok(z.finish().map_err(std::io::Error::other)?.into_inner())
        }
        Format::TarGz => {
            let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            let mut t = tar::Builder::new(gz);
            for (p, d) in files {
                let mut h = tar::Header::new_gnu();
                h.set_size(d.len() as u64);
                h.set_mode(0o644);
                h.set_mtime(0);
                h.set_cksum();
                t.append_data(&mut h, p, d.as_slice())?;
            }
            t.into_inner()?.finish()
        }
    }
}

/// Reads regular files; directories are skipped, anything else (links, devices) is refused.
pub fn read(format: Format, bytes: &[u8], max_file: usize, max_files: usize) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut out = vec![];
    let add = |path: String, data: Vec<u8>, out: &mut Vec<(String, Vec<u8>)>| -> Result<(), String> {
        let path = path.trim_start_matches("./").to_string();
        crate::validate_path(&path).map_err(|e| e.to_string())?;
        if data.len() > max_file {
            return Err(format!("{path} is larger than {max_file} bytes"));
        }
        out.push((path, data));
        if out.len() > max_files {
            return Err(format!("more than {max_files} files"));
        }
        Ok(())
    };
    match format {
        Format::Zip => {
            let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
            for i in 0..z.len() {
                let mut f = z.by_index(i).map_err(|e| e.to_string())?;
                if f.is_dir() {
                    continue;
                }
                let name = f.name().map_err(|e| e.to_string())?.to_string();
                if !f.is_file() {
                    return Err(format!("{name} is not a regular file"));
                }
                let mut d = Vec::new();
                (&mut f).take(max_file as u64 + 1).read_to_end(&mut d).map_err(|e| e.to_string())?;
                add(name, d, &mut out)?;
            }
        }
        Format::TarGz => {
            let mut t = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
            for e in t.entries().map_err(|e| e.to_string())? {
                let mut e = e.map_err(|e| e.to_string())?;
                match e.header().entry_type() {
                    tar::EntryType::Directory => continue,
                    tar::EntryType::Regular | tar::EntryType::Continuous => {}
                    // pax/GNU long-name records are handled by the tar crate.
                    t if t.is_pax_global_extensions() || t.is_pax_local_extensions() || t.is_gnu_longname() => continue,
                    t => return Err(format!("unsupported entry type {t:?}")),
                }
                let name = e.path().map_err(|e| e.to_string())?.to_string_lossy().to_string();
                let mut d = Vec::new();
                (&mut e).take(max_file as u64 + 1).read_to_end(&mut d).map_err(|e| e.to_string())?;
                add(name, d, &mut out)?;
            }
        }
    }
    Ok(out)
}
